//! API33 acquire-fence clone: one bounded wait and exactly one close attempt.
//! Parent owns Image.close even if this nested fence operation fails/unwinds.
use super::super::clock::{self, Reading};
use super::*;
use jni::objects::JValue;

fn failure(stage: &str) -> Error {
    // A failed read is terminal for its Capture, hence bounded per owner.
    super::super::debug_trace(|| format!("acquire-fence failure={stage}"));
    Error::Clock
}

pub(super) fn read(env: &mut JNIEnv<'_>, image: &JObject<'_>) -> Result<(i64, Reading)> {
    let fence =
        java(java(env.call_method(image, "getFence", "()Landroid/hardware/SyncFence;", &[]))?.l())?;
    if fence.is_null() {
        return Err(failure("missing"));
    }
    super::super::with_release(
        env,
        |env| {
            if !java(java(env.call_method(&fence, "isValid", "()Z", &[]))?.z())? {
                return Err(failure("invalid"));
            }
            let duration = java(
                java(env.call_static_method(
                    "java/time/Duration",
                    "ofMillis",
                    "(J)Ljava/time/Duration;",
                    &[JValue::Long(50)],
                ))?
                .l(),
            )?;
            if !java(
                java(env.call_method(
                    &fence,
                    "await",
                    "(Ljava/time/Duration;)Z",
                    &[JValue::Object(&duration)],
                ))?
                .z(),
            )? {
                return Err(failure("await-timeout"));
            }
            let signal = java(java(env.call_method(&fence, "getSignalTime", "()J", &[]))?.j())?;
            Ok((signal, clock::read()?))
        },
        |env| {
            clear(env)?;
            let result = java(env.call_method(&fence, "close", "()V", &[]));
            let cleaned = clear(env);
            result?;
            cleaned
        },
    )
}
