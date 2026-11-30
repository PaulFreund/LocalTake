//! Per-owner JNI bindings. Resolve names before Prepared, keep their defining
//! classes and exact receiver alive, and retain every frame/exception check.
use super::{Error, Result, java};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JByteBuffer, JClass, JFieldID, JMethodID, JObject, JValue},
    signature::{Primitive, ReturnType},
};

pub(super) struct Bindings {
    receiver: GlobalRef,
    _owner_class: GlobalRef,
    packet_class: GlobalRef,
    buffer_class: GlobalRef,
    sequence: JFieldID,
    timestamp: JFieldID,
    copy: JFieldID,
    data_space: JFieldID,
    data: JFieldID,
    poll: JMethodID,
    release: JMethodID,
    error: JMethodID,
    convert: JMethodID,
    rotate: JMethodID,
    direct: JMethodID,
    read_only: JMethodID,
    position: JMethodID,
    remaining: JMethodID,
    readonly_view: JMethodID,
}

#[cfg(feature = "android-camera2-source-probe")]
impl Bindings {
    pub(super) fn probe_costs(
        &self,
        env: &mut JNIEnv<'_>,
        packet: &JObject<'_>,
        bytes: usize,
    ) -> (
        Result<()>,
        super::super::camera2_probe::timing::BindingBench,
    ) {
        use super::super::camera2_probe::timing::{BindingBench, thread_cpu_nanos};
        let mut out = BindingBench {
            rows: Vec::with_capacity(4),
            producer_stopped: false,
            metadata_matched: false,
            error: None,
        };
        let result = (|| -> Result<()> {
            self.packet(env, packet)?;
            let expected = self.metadata(env, packet, "timestampNanos")?;
            let buffer = self.buffer(env, packet)?;
            let data = env.auto_local(buffer);
            if !self.valid_buffer(env, &data, bytes)? {
                return Err(Error::Input);
            }
            let address = java(env.get_direct_buffer_address(&data))? as usize;
            drop(data);
            // Fixture only: stop the producer while retaining this actual lease.
            // CameraMailbox keeps the leased owned buffer unchanged through close.
            java(env.call_method(self.receiver.as_obj(), "stop", "()V", &[]))?;
            out.producer_stopped =
                !java(java(env.call_method(self.receiver.as_obj(), "running", "()Z", &[]))?.z())?;
            if !out.producer_stopped {
                return Err(Error::Input);
            }
            let began = std::time::Instant::now();
            let mut measure = |cached: bool| -> Result<(u64, u64)> {
                let wall = std::time::Instant::now();
                let cpu = thread_cpu_nanos()?;
                for _ in 0..8 {
                    let metadata = if cached {
                        self.packet(env, packet)?;
                        self.metadata(env, packet, "timestampNanos")?
                    } else {
                        (
                            java(java(env.get_field(packet, "sequence", "J"))?.j())?,
                            java(java(env.get_field(packet, "timestampNanos", "J"))?.j())?,
                            java(java(env.get_field(packet, "copyNanos", "J"))?.j())?,
                            java(java(env.get_field(packet, "dataSpace", "I"))?.i())?,
                        )
                    };
                    let buffer = if cached {
                        self.buffer(env, packet)?
                    } else {
                        JByteBuffer::from(java(
                            java(env.get_field(packet, "data", "Ljava/nio/ByteBuffer;"))?.l(),
                        )?)
                    };
                    let buffer = env.auto_local(buffer);
                    let valid = if cached {
                        self.valid_buffer(env, &buffer, bytes)?
                    } else {
                        java(java(env.call_method(&buffer, "isDirect", "()Z", &[]))?.z())?
                            && java(java(env.call_method(&buffer, "isReadOnly", "()Z", &[]))?.z())?
                            && java(java(env.call_method(&buffer, "position", "()I", &[]))?.i())?
                                == 0
                            && java(java(env.call_method(&buffer, "remaining", "()I", &[]))?.i())?
                                == bytes as i32
                            && java(env.get_direct_buffer_capacity(&buffer))? == bytes
                    };
                    if metadata != expected
                        || !valid
                        || java(env.get_direct_buffer_address(&buffer))? as usize != address
                    {
                        return Err(Error::Input);
                    }
                    std::hint::black_box(metadata);
                }
                let cpu = thread_cpu_nanos()?
                    .checked_sub(cpu)
                    .ok_or(Error::Timestamp)?;
                Ok((wall.elapsed().as_nanos() as u64, cpu))
            };
            for round in 0..4u64 {
                let (checked, cached) = if round % 2 == 0 {
                    let a = measure(false)?;
                    let b = measure(true)?;
                    (a, b)
                } else {
                    let b = measure(true)?;
                    let a = measure(false)?;
                    (a, b)
                };
                out.rows.push([
                    round,
                    round % 2,
                    8,
                    checked.0,
                    cached.0,
                    checked.1,
                    cached.1,
                ]);
                if began.elapsed() > std::time::Duration::from_secs(4) {
                    return Err(Error::Timeout);
                }
            }
            out.metadata_matched = true;
            Ok(())
        })();
        out.error = result.as_ref().err().copied();
        (result, out)
    }
}
impl Bindings {
    pub(super) fn new(env: &mut JNIEnv<'_>, receiver: GlobalRef) -> Result<Self> {
        let owner = java(env.get_object_class(receiver.as_obj()))?;
        // Attached native workers cannot use FindClass for app-loader classes.
        let loader = java(
            java(env.call_method(&owner, "getClassLoader", "()Ljava/lang/ClassLoader;", &[]))?.l(),
        )?;
        if loader.is_null() {
            return Err(Error::Input);
        }
        let name = java(env.new_string("org.localtake.studio.CameraMailbox$Packet"))?;
        let packet = JClass::from(java(
            java(env.call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            ))?
            .l(),
        )?);
        let buffer = java(env.find_class("java/nio/ByteBuffer"))?;
        let out = Self {
            _owner_class: java(env.new_global_ref(&owner))?,
            packet_class: java(env.new_global_ref(&packet))?,
            buffer_class: java(env.new_global_ref(&buffer))?,
            sequence: java(env.get_field_id(&packet, "sequence", "J"))?,
            timestamp: java(env.get_field_id(&packet, "timestampNanos", "J"))?,
            copy: java(env.get_field_id(&packet, "copyNanos", "J"))?,
            data_space: java(env.get_field_id(&packet, "dataSpace", "I"))?,
            data: java(env.get_field_id(&packet, "data", "Ljava/nio/ByteBuffer;"))?,
            poll: java(env.get_method_id(
                &owner,
                "pollFrame",
                "()Lorg/localtake/studio/CameraMailbox$Packet;",
            ))?,
            release: java(env.get_method_id(
                &owner,
                "releasePacket",
                "(Lorg/localtake/studio/CameraMailbox$Packet;)Z",
            ))?,
            error: java(env.get_method_id(&owner, "error", "()I"))?,
            convert: java(env.get_method_id(
                &owner,
                "convertOwnedJfif",
                "(Ljava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)Z",
            ))?,
            rotate: java(env.get_method_id(
                &owner,
                "rotateOwnedNv12",
                "(Ljava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)Z",
            ))?,
            direct: java(env.get_method_id(&buffer, "isDirect", "()Z"))?,
            read_only: java(env.get_method_id(&buffer, "isReadOnly", "()Z"))?,
            position: java(env.get_method_id(&buffer, "position", "()I"))?,
            remaining: java(env.get_method_id(&buffer, "remaining", "()I"))?,
            readonly_view: java(env.get_method_id(
                &buffer,
                "asReadOnlyBuffer",
                "()Ljava/nio/ByteBuffer;",
            ))?,
            receiver,
        };
        Ok(out)
    }
    pub(super) fn poll<'local>(&self, env: &mut JNIEnv<'local>) -> Result<JObject<'local>> {
        // SAFETY: exact retained receiver/class, ()Packet descriptor above,
        // zero arguments and Object return. The surrounding call clears errors.
        java(
            java(unsafe {
                env.call_method_unchecked(
                    self.receiver.as_obj(),
                    self.poll,
                    ReturnType::Object,
                    &[],
                )
            })?
            .l(),
        )
    }
    pub(super) fn packet(&self, env: &mut JNIEnv<'_>, packet: &JObject<'_>) -> Result<()> {
        if packet.is_null() || !java(env.is_instance_of(packet, &self.packet_class))? {
            return Err(Error::Input);
        }
        Ok(())
    }
    pub(super) fn metadata(
        &self,
        env: &mut JNIEnv<'_>,
        packet: &JObject<'_>,
        timestamp_field: &str,
    ) -> Result<(i64, i64, i64, i32)> {
        // packet() runs first. Every cached field's class and exact primitive
        // descriptor were resolved above and remain retained through release.
        let sequence = java(
            java(env.get_field_unchecked(
                packet,
                self.sequence,
                ReturnType::Primitive(Primitive::Long),
            ))?
            .j(),
        )?;
        let timestamp = if timestamp_field == "timestampNanos" {
            java(
                java(env.get_field_unchecked(
                    packet,
                    self.timestamp,
                    ReturnType::Primitive(Primitive::Long),
                ))?
                .j(),
            )?
        } else {
            // Keep the real missing-field/exception-during-lease regression.
            java(java(env.get_field(packet, timestamp_field, "J"))?.j())?
        };
        let copy = java(
            java(env.get_field_unchecked(
                packet,
                self.copy,
                ReturnType::Primitive(Primitive::Long),
            ))?
            .j(),
        )?;
        let data_space = java(
            java(env.get_field_unchecked(
                packet,
                self.data_space,
                ReturnType::Primitive(Primitive::Int),
            ))?
            .i(),
        )?;
        Ok((sequence, timestamp, copy, data_space))
    }
    pub(super) fn buffer<'local>(
        &self,
        env: &mut JNIEnv<'local>,
        packet: &JObject<'_>,
    ) -> Result<JByteBuffer<'local>> {
        Ok(JByteBuffer::from(java(
            java(env.get_field_unchecked(packet, self.data, ReturnType::Object))?.l(),
        )?))
    }
    pub(super) fn valid_buffer(
        &self,
        env: &mut JNIEnv<'_>,
        data: &JByteBuffer<'_>,
        bytes: usize,
    ) -> Result<bool> {
        if data.is_null() || !java(env.is_instance_of(data, &self.buffer_class))? {
            return Ok(false);
        }
        // SAFETY: checked ByteBuffer receiver; all four no-argument methods
        // and exact returns were resolved on its retained class above. Virtual
        // dispatch remains active for the concrete direct/read-only subclass.
        let direct = java(
            java(unsafe {
                env.call_method_unchecked(
                    data,
                    self.direct,
                    ReturnType::Primitive(Primitive::Boolean),
                    &[],
                )
            })?
            .z(),
        )?;
        if !direct {
            return Ok(false);
        }
        let readonly = java(
            java(unsafe {
                env.call_method_unchecked(
                    data,
                    self.read_only,
                    ReturnType::Primitive(Primitive::Boolean),
                    &[],
                )
            })?
            .z(),
        )?;
        if !readonly {
            return Ok(false);
        }
        let position = java(
            java(unsafe {
                env.call_method_unchecked(
                    data,
                    self.position,
                    ReturnType::Primitive(Primitive::Int),
                    &[],
                )
            })?
            .i(),
        )?;
        if position != 0 {
            return Ok(false);
        }
        let remaining = java(
            java(unsafe {
                env.call_method_unchecked(
                    data,
                    self.remaining,
                    ReturnType::Primitive(Primitive::Int),
                    &[],
                )
            })?
            .i(),
        )?;
        Ok(remaining == bytes as i32 && java(env.get_direct_buffer_capacity(data))? == bytes)
    }
    pub(super) fn release(&self, env: &mut JNIEnv<'_>, packet: &JObject<'_>) -> Result<bool> {
        // SAFETY: poll's declared Packet result, one exact object argument,
        // same retained owner and (Packet)boolean descriptor. Caller clears
        // any pending exception before invoking this exact-owner release.
        java(
            java(unsafe {
                env.call_method_unchecked(
                    self.receiver.as_obj(),
                    self.release,
                    ReturnType::Primitive(Primitive::Boolean),
                    &[JValue::Object(packet).as_jni()],
                )
            })?
            .z(),
        )
    }
    pub(super) fn error(&self, env: &mut JNIEnv<'_>) -> Result<i32> {
        // SAFETY: retained exact owner, resolved ()int, no arguments.
        java(
            java(unsafe {
                env.call_method_unchecked(
                    self.receiver.as_obj(),
                    self.error,
                    ReturnType::Primitive(Primitive::Int),
                    &[],
                )
            })?
            .i(),
        )
    }
    pub(super) fn readonly<'local>(
        &self,
        env: &mut JNIEnv<'local>,
        buffer: &JByteBuffer<'_>,
    ) -> Result<JObject<'local>> {
        // SAFETY: caller just created this ByteBuffer with NewDirectByteBuffer;
        // resolved no-argument virtual method returns a ByteBuffer object.
        java(
            java(unsafe {
                env.call_method_unchecked(buffer, self.readonly_view, ReturnType::Object, &[])
            })?
            .l(),
        )
    }
    pub(super) fn convert(
        &self,
        env: &mut JNIEnv<'_>,
        owned: &JByteBuffer<'_>,
        table: &JObject<'_>,
    ) -> Result<bool> {
        // SAFETY: exact retained owner; both arguments are local ByteBuffers
        // created by JNI/read-only view, matching (ByteBuffer,ByteBuffer)boolean.
        java(
            java(unsafe {
                env.call_method_unchecked(
                    self.receiver.as_obj(),
                    self.convert,
                    ReturnType::Primitive(Primitive::Boolean),
                    &[
                        JValue::Object(owned).as_jni(),
                        JValue::Object(table).as_jni(),
                    ],
                )
            })?
            .z(),
        )
    }
    pub(super) fn rotate(
        &self,
        env: &mut JNIEnv<'_>,
        input: &JObject<'_>,
        output: &JByteBuffer<'_>,
    ) -> Result<bool> {
        // SAFETY: same bounded local ByteBuffer contract as convert(), with
        // the separately resolved rotation method and retained exact receiver.
        java(
            java(unsafe {
                env.call_method_unchecked(
                    self.receiver.as_obj(),
                    self.rotate,
                    ReturnType::Primitive(Primitive::Boolean),
                    &[
                        JValue::Object(input).as_jni(),
                        JValue::Object(output).as_jni(),
                    ],
                )
            })?
            .z(),
        )
    }
}
