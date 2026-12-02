use super::super::super::{android_camera_contract::with_release, android_platform};
use super::{Codec, Event, Format, Result, Session, planes};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteBuffer, JObject, JObjectArray, JValue},
};
use slint::android::AndroidApp;
use std::{
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    thread::{self, ThreadId},
    time::Duration,
};
pub(crate) type Decoder = Codec<Native>;
fn java<T>(value: jni::errors::Result<T>) -> Result<T> {
    value.map_err(|_| "Android-Video-JNI fehlgeschlagen.")
}
fn clear(env: &mut JNIEnv<'_>) -> Result<bool> {
    let pending = java(env.exception_check())?;
    if pending {
        java(env.exception_clear())?;
    }
    Ok(pending)
}
fn call<T>(vm: &JavaVM, f: impl FnOnce(&mut JNIEnv<'_>) -> Result<T>) -> Result<T> {
    let mut env = java(vm.attach_current_thread_permanently())?;
    if clear(&mut env)? {
        return Err("Unerwartete Android-Video-Ausnahme.");
    }
    let mut outcome = None;
    let local = env.with_local_frame(64, |env| -> jni::errors::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| f(env)));
        let pending = clear(env);
        outcome = Some(match result {
            Ok(Ok(_)) if pending != Ok(false) => Ok(Err("Android-Video-Ausnahme.")),
            r => r,
        });
        Ok(())
    });
    let pending = clear(&mut env);
    match outcome {
        Some(Err(panic)) => resume_unwind(panic),
        Some(Ok(result)) => {
            java(local)?;
            if pending != Ok(false) {
                return Err("Android-Video-Ausnahme.");
            }
            result
        }
        None => {
            java(local)?;
            Err("Android-Videoaufruf fehlt.")
        }
    }
}
struct Registration {
    object: GlobalRef,
    app: AndroidApp,
    vm: JavaVM,
    owner: ThreadId,
    closed: bool,
    width: u32,
    height: u32,
    /// Explicit VUI color of this decoder's SPS (see planes::color).
    sps_color: super::super::super::video_source::Color,
}
impl Registration {
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
        if self.owner != thread::current().id() {
            return Err("Android-Dekoder außerhalb seines Workers.");
        }
        call(&self.vm, |env| f(env, self.object.as_obj()))
    }
    fn close(&mut self) {
        let _ = self.call(|env, o| {
            java(env.call_method(o, "close", "()V", &[]))?;
            Ok(())
        });
        self.closed = self
            .call(|env, o| java(java(env.call_method(o, "closed", "()Z", &[]))?.z()))
            .unwrap_or(false);
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        while !self.closed {
            self.close();
            if !self.closed {
                thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = &self.app;
    }
}
pub(crate) struct Native {
    registration: Option<Registration>,
    _owner: PhantomData<Rc<()>>,
}
impl Codec<Native> {
    pub(crate) fn new() -> Self {
        Self::with_session(Native {
            registration: None,
            _owner: PhantomData,
        })
    }
}
impl Session for Native {
    fn start(&mut self, format: &Format) -> Result<()> {
        if self.registration.is_some() {
            return Err("Android-Dekoder bereits initialisiert.");
        }
        let app = android_platform::activity().ok_or("Android-Activity fehlt.")?;
        let vm = java(unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) })?;
        let object = call(&vm, |env| {
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            // State "no reordering" so the codec releases each picture at once.
            // VideoToolbox streams carry no bitstream_restriction; Android then
            // held Mac pictures past the receive deadline (Paul 02.12.), the
            // same buffering the Windows MFT showed on 27.11.
            let low_latency = super::super::sps::without_reordering(&format.sps);
            let sps = java(env.byte_array_from_slice(low_latency.as_deref().unwrap_or(&format.sps)))?;
            let pps = java(env.byte_array_from_slice(&format.pps))?;
            let object = java(
                java(env.call_method(
                    &activity,
                    "localTakeOpenVideoDecoder",
                    "(II[B[B)Lorg/localtake/studio/VideoDecoder;",
                    &[
                        JValue::Int(format.width as i32),
                        JValue::Int(format.height as i32),
                        JValue::Object(sps.as_ref()),
                        JValue::Object(pps.as_ref()),
                    ],
                ))?
                .l(),
            )?;
            if object.is_null() {
                return Err("Android-Dekoder fehlt.");
            }
            match env.new_global_ref(&object) {
                Ok(global) => Ok(global),
                Err(_) => {
                    let _ = clear(env);
                    loop {
                        let _ = env.call_method(&object, "close", "()V", &[]);
                        let _ = clear(env);
                        if env
                            .call_method(&object, "closed", "()Z", &[])
                            .and_then(|v| v.z())
                            .unwrap_or(false)
                        {
                            break;
                        }
                        let _ = clear(env);
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err("Android-Dekoderreferenz konnte nicht gehalten werden.")
                }
            }
        })?;
        self.registration = Some(Registration {
            object,
            app,
            vm,
            owner: thread::current().id(),
            closed: false,
            width: format.width,
            height: format.height,
            sps_color: super::super::vui::sps(&format.sps),
        });
        Ok(())
    }
    fn queue(&mut self, avc: &[u8], token: i64) -> Result<bool> {
        let r = self.registration.as_ref().ok_or("Android-Dekoder fehlt.")?;
        r.call(|env, o| {
            let bytes = java(env.byte_array_from_slice(avc))?;
            java(
                java(env.call_method(
                    o,
                    "queue",
                    "([BJ)Z",
                    &[JValue::Object(bytes.as_ref()), JValue::Long(token)],
                ))?
                .z(),
            )
        })
    }
    fn poll(&mut self, select: impl FnOnce(i64) -> Result<bool>) -> Result<Event> {
        let r = self.registration.as_ref().ok_or("Android-Dekoder fehlt.")?;
        r.call(|env, o| {
            let output = java(
                java(env.call_method(
                    o,
                    "pollOutput",
                    "()Lorg/localtake/studio/VideoDecoder$Output;",
                    &[],
                ))?
                .l(),
            )?;
            if output.is_null() {
                return Ok(Event::Idle);
            }
            with_release(
                env,
                |env| {
                    let kind = field(env, &output, "kind")?;
                    if kind == 1 {
                        return Ok(Event::Progress);
                    }
                    if kind != 2 {
                        return Err("Unbekanntes Android-Dekoderereignis.");
                    }
                    let token = java(java(env.get_field(&output, "token", "J"))?.j())?;
                    if !select(token)? {
                        return Ok(Event::Picture(None));
                    }
                    Ok(Event::Picture(Some(pixels(
                        env,
                        &output,
                        (r.width, r.height),
                        r.sps_color,
                    )?)))
                },
                |env| {
                    clear(env)?;
                    java(env.call_method(
                        o,
                        "release",
                        "(Lorg/localtake/studio/VideoDecoder$Output;)V",
                        &[JValue::Object(&output)],
                    ))?;
                    Ok(())
                },
            )
        })
    }
}
fn field(env: &mut JNIEnv<'_>, o: &JObject<'_>, name: &str) -> Result<i32> {
    java(java(env.get_field(o, name, "I"))?.i())
}
fn integer(env: &mut JNIEnv<'_>, o: &JObject<'_>, method: &str) -> Result<usize> {
    usize::try_from(java(java(env.call_method(o, method, "()I", &[]))?.i())?)
        .map_err(|_| "Android-Bildwert negativ.")
}
fn pixels(
    env: &mut JNIEnv<'_>,
    output: &JObject<'_>,
    visible: (u32, u32),
    sps_color: super::super::super::video_source::Color,
) -> Result<super::port::Frame> {
    let image = java(java(env.get_field(output, "image", "Landroid/media/Image;"))?.l())?;
    if image.is_null() || integer(env, &image, "getFormat")? != 35 {
        return Err("Android-YUV-Bild fehlt.");
    }
    let storage = (
        integer(env, &image, "getWidth")?,
        integer(env, &image, "getHeight")?,
    );
    let rect =
        java(java(env.call_method(&image, "getCropRect", "()Landroid/graphics/Rect;", &[]))?.l())?;
    if integer(env, &rect, "width")? != visible.0 as usize
        || integer(env, &rect, "height")? != visible.1 as usize
    {
        return Err("Android-Ausschnitt widerspricht der SPS.");
    }
    let crop = (
        usize::try_from(field(env, &rect, "left")?).map_err(|_| "Android-Ausschnitt negativ.")?,
        usize::try_from(field(env, &rect, "top")?).map_err(|_| "Android-Ausschnitt negativ.")?,
    );
    let array = JObjectArray::from(java(
        java(env.call_method(&image, "getPlanes", "()[Landroid/media/Image$Plane;", &[]))?.l(),
    )?);
    if java(env.get_array_length(&array))? != 3 {
        return Err("Android-YUV benötigt drei Planes.");
    }
    let mut buffers = Vec::with_capacity(3);
    let mut layouts = Vec::with_capacity(3);
    for i in 0..3 {
        let plane = java(env.get_object_array_element(&array, i))?;
        let buffer = JByteBuffer::from(java(
            java(env.call_method(&plane, "getBuffer", "()Ljava/nio/ByteBuffer;", &[]))?.l(),
        )?);
        let capacity = java(env.get_direct_buffer_capacity(&buffer))?;
        let pointer = java(env.get_direct_buffer_address(&buffer))?;
        let position = integer(env, &buffer, "position")?;
        let limit = integer(env, &buffer, "limit")?;
        if pointer.is_null() || position > limit || limit > capacity || capacity > 16 * 1024 * 1024
        {
            return Err("Android-Plane ohne bestätigten direkten Bereich.");
        }
        layouts.push((
            pointer,
            position,
            limit - position,
            integer(env, &plane, "getRowStride")?,
            integer(env, &plane, "getPixelStride")?,
        ));
        buffers.push(buffer);
    }
    let color = planes::color(
        field(env, output, "standard")?,
        field(env, output, "range")?,
        field(env, output, "transfer")?,
        sps_color,
    );
    let p = |i: usize| {
        let (pointer, position, len, row, pixel) = layouts[i];
        planes::Plane {
            bytes: unsafe { std::slice::from_raw_parts(pointer.add(position), len) },
            row,
            pixel,
        }
    };
    // All slices are read-only and remain inside the exact open Image lease.
    // Overlapping interleaved chroma therefore never aliases mutable Rust refs.
    planes::frame(visible, storage, crop, [p(0), p(1), p(2)], color)
}
