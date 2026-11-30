use super::{Error, Frame, MAX_PLANE_BYTES, Metadata, Reader, Result};
use jni::{
    JNIEnv,
    objects::{JByteBuffer, JObject, JObjectArray},
};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
#[path = "jni/fence.rs"]
mod fence;

fn java<T>(value: jni::errors::Result<T>) -> Result<T> {
    value.map_err(|_| Error::Native)
}
fn clear(env: &mut JNIEnv<'_>) -> Result<()> {
    if java(env.exception_check())? {
        java(env.exception_clear())?;
    }
    Ok(())
}
fn int(env: &mut JNIEnv<'_>, object: &JObject<'_>, name: &str) -> Result<i32> {
    java(java(env.call_method(object, name, "()I", &[]))?.i())
}
fn size(env: &mut JNIEnv<'_>, object: &JObject<'_>, name: &str) -> Result<usize> {
    usize::try_from(int(env, object, name)?).map_err(|_| Error::Bounds)
}
fn rect(env: &mut JNIEnv<'_>, object: &JObject<'_>, name: &str) -> Result<usize> {
    usize::try_from(java(java(env.get_field(object, name, "I"))?.i())?).map_err(|_| Error::Geometry)
}

impl Reader {
    /// Consumes the caller's one acquired Image lease. Call only while its
    /// ImageReader owner is retained and no other thread can close that Image.
    /// The returned frame has no Java/native buffer references. close is tried
    /// once on success, error and unwind; an uncertain close is terminal and
    /// requires the producer to retain/close its exact ImageReader owner.
    /// This method does not acquire an Image or establish source-clock origin.
    pub(crate) fn read_and_close(
        &mut self,
        env: &mut JNIEnv<'_>,
        image: &JObject<'_>,
    ) -> Result<Frame> {
        self.read_inner(env, image, None)
    }
    pub(crate) fn read_qualified_and_close(
        &mut self,
        env: &mut JNIEnv<'_>,
        image: &JObject<'_>,
        clock: &mut super::clock::Clock,
    ) -> Result<Frame> {
        self.read_inner(env, image, Some(clock))
    }
    fn read_inner(
        &mut self,
        env: &mut JNIEnv<'_>,
        image: &JObject<'_>,
        clock: Option<&mut super::clock::Clock>,
    ) -> Result<Frame> {
        if image.is_null() {
            return self.fail(Error::Native);
        }
        self.with_image(
            env,
            |reader, env| {
                if let Some(error) = reader.failed {
                    return Err(error);
                }
                if java(env.exception_check())? {
                    return Err(Error::Native);
                }
                let mut output = None;
                // Bounded local refs on every frame, including Rust unwind.
                // The outer with_image still closes if PushLocalFrame fails.
                let local = env.with_local_frame(16, |env| -> jni::errors::Result<()> {
                    output = Some(catch_unwind(AssertUnwindSafe(|| {
                        let api = u32::try_from(java(
                            java(env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I"))?
                                .i(),
                        )?)
                        .map_err(|_| Error::Native)?;
                        if api < 33 {
                            return Err(Error::Color);
                        }
                        let format = int(env, image, "getFormat")?;
                        let data_space = int(env, image, "getDataSpace")?;
                        let timestamp_ns =
                            java(java(env.call_method(image, "getTimestamp", "()J", &[]))?.j())?;
                        // Read/close the duplicated fence before borrowing planes.
                        // Failure never falls back to Image PTS or arrival time.
                        let ready = match clock {
                            Some(clock) => {
                                let (signal, reading) = fence::read(env, image)?;
                                Some(clock.project(timestamp_ns, signal, reading)?)
                            }
                            None => None,
                        };
                        let storage = (
                            size(env, image, "getWidth")?,
                            size(env, image, "getHeight")?,
                        );
                        let crop = java(
                            java(env.call_method(
                                image,
                                "getCropRect",
                                "()Landroid/graphics/Rect;",
                                &[],
                            ))?
                            .l(),
                        )?;
                        if crop.is_null() {
                            return Err(Error::Geometry);
                        }
                        let crop = (
                            rect(env, &crop, "left")?,
                            rect(env, &crop, "top")?,
                            rect(env, &crop, "right")?,
                            rect(env, &crop, "bottom")?,
                        );
                        let array = JObjectArray::from(java(
                            java(env.call_method(
                                image,
                                "getPlanes",
                                "()[Landroid/media/Image$Plane;",
                                &[],
                            ))?
                            .l(),
                        )?);
                        if array.is_null() || java(env.get_array_length(&array))? != 1 {
                            return Err(Error::Format);
                        }
                        let plane = java(env.get_object_array_element(&array, 0))?;
                        let buffer = JByteBuffer::from(java(
                            java(env.call_method(
                                &plane,
                                "getBuffer",
                                "()Ljava/nio/ByteBuffer;",
                                &[],
                            ))?
                            .l(),
                        )?);
                        let capacity = java(env.get_direct_buffer_capacity(&buffer))?;
                        let pointer = java(env.get_direct_buffer_address(&buffer))?;
                        let position = size(env, &buffer, "position")?;
                        let limit = size(env, &buffer, "limit")?;
                        if pointer.is_null()
                            || position > limit
                            || limit > capacity
                            || capacity > MAX_PLANE_BYTES
                        {
                            return Err(Error::Bounds);
                        }
                        let meta = Metadata {
                            api,
                            format,
                            data_space,
                            timestamp_ns,
                            storage,
                            crop,
                            row: size(env, &plane, "getRowStride")?,
                            pixel: size(env, &plane, "getPixelStride")?,
                        };
                        // Only immutable reads while the exact Image is still open;
                        // capacity/position/limit have been checked before this slice.
                        let bytes = unsafe {
                            std::slice::from_raw_parts(pointer.add(position), limit - position)
                        };
                        let mut frame = reader.read(meta, bytes)?;
                        frame.ready = ready;
                        Ok(frame)
                    })));
                    Ok(())
                });
                java(local)?;
                match output {
                    Some(Ok(result)) => result,
                    Some(Err(panic)) => resume_unwind(panic),
                    None => Err(Error::Native),
                }
            },
            |env| {
                clear(env)?;
                let closed = java(env.call_method(image, "close", "()V", &[]));
                // Clear even a close exception before returning to the owner.
                // Never retry the individual Image after an uncertain result.
                let cleaned = clear(env);
                closed?;
                cleaned
            },
        )
    }
}
