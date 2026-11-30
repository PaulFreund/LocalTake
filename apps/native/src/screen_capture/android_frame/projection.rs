//! Exact Activity/Java SDK owner; the Java service retains its separate lease.
//! Private qualified consumers may obtain bounded acquire-fence completion
//! facts. Image PTS remains uncorrelated; this is not a screen_source factory.
use super::super::{android_camera_contract::with_release, android_platform};
use super::{Error, Frame, Reader, Result};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JObject, JValue},
};
use slint::android::AndroidApp;
use std::{
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    thread::{self, ThreadId},
    time::Duration,
};

fn java<T>(result: jni::errors::Result<T>) -> Result<T> {
    result.map_err(|_| Error::Native)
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
        return Err(Error::Native);
    }
    let mut output = None;
    let local = env.with_local_frame(32, |env| -> jni::errors::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| f(env)));
        let pending = clear(env);
        output = Some(match result {
            Ok(Ok(_)) if pending != Ok(false) => Ok(Err(Error::Native)),
            value => value,
        });
        Ok(())
    });
    let pending = clear(&mut env);
    match output {
        Some(Err(panic)) => resume_unwind(panic),
        Some(Ok(result)) => {
            java(local)?;
            if pending != Ok(false) {
                return Err(Error::Native);
            }
            result
        }
        None => {
            java(local)?;
            Err(Error::Native)
        }
    }
}
fn close_local(env: &mut JNIEnv<'_>, object: &JObject<'_>) -> bool {
    let _ = clear(env);
    let _ = env.call_method(object, "close", "()V", &[]);
    let _ = clear(env);
    let closed = env
        .call_method(object, "nativeClosed", "()Z", &[])
        .and_then(|v| v.z())
        .unwrap_or(false);
    let _ = clear(env);
    closed
}
struct Registration {
    object: GlobalRef,
    _activity: AndroidApp,
    vm: JavaVM,
    owner: ThreadId,
    closed: bool,
}
/// Snapshot the ready grant before scheduling its native owner. The exact
/// Activity and positive process-local lease token cannot become a newer grant.
/// Moving this value never moves an opened MediaProjection or ImageReader.
pub(crate) struct Grant {
    app: AndroidApp,
    token: i64,
}
/// Request/status/cancel calls stay on the exact binding Activity. The ready
/// token must match the explicit request before native thread scheduling.
pub(crate) struct Access {
    app: AndroidApp,
}
impl Access {
    pub(crate) fn new() -> Result<Self> {
        let app = android_platform::activity().ok_or(Error::Native)?;
        Ok(Self { app })
    }
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
        let vm = java(unsafe { JavaVM::from_raw(self.app.vm_as_ptr().cast()) })?;
        call(&vm, |env| {
            let activity = unsafe { JObject::from_raw(self.app.activity_as_ptr().cast()) };
            f(env, &activity)
        })
    }
    pub(crate) fn request(&self) -> Result<i64> {
        let token = self.call(|env, activity| {
            java(java(env.call_method(activity, "localTakeRequestScreen", "()J", &[]))?.j())
        })?;
        if token <= 0 {
            return Err(Error::Native);
        }
        Ok(token)
    }
    pub(crate) fn status(&self, token: i64) -> Result<i32> {
        self.call(|env, activity| {
            java(
                java(env.call_method(
                    activity,
                    "localTakeScreenStatus",
                    "(J)I",
                    &[JValue::Long(token)],
                ))?
                .i(),
            )
        })
    }
    pub(crate) fn cancel(&self, token: i64) -> Result<()> {
        self.call(|env, activity| {
            java(env.call_method(
                activity,
                "localTakeCancelScreen",
                "(J)V",
                &[JValue::Long(token)],
            ))?;
            Ok(())
        })
    }
    pub(crate) fn ready(&self, expected: i64) -> Result<Grant> {
        let token = self.call(|env, activity| {
            java(java(env.call_method(activity, "localTakeScreenToken", "()J", &[]))?.j())
        })?;
        if expected <= 0 || token != expected {
            return Err(Error::Native);
        }
        Ok(Grant {
            app: self.app.clone(),
            token,
        })
    }
}
impl Registration {
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
        if self.owner != thread::current().id() {
            return Err(Error::Native);
        }
        call(&self.vm, |env| f(env, self.object.as_obj()))
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        while !self.closed {
            self.closed = self
                .call(|env, object| Ok(close_local(env, object)))
                .unwrap_or(false);
            if !self.closed {
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}
/// One native worker for this grant's entire lifetime, including any pauses.
/// No Send: pause/resume never transfers Java/SDK ownership to another thread.
pub(crate) struct Capture {
    registration: Registration,
    reader: Reader,
    failed: Option<Error>,
    clock: Option<super::clock::Clock>,
    _owner: PhantomData<Rc<()>>,
}
impl Capture {
    pub(crate) fn size(&self) -> (u32, u32) {
        self.reader.expected
    }
    pub(crate) fn check(&mut self) -> Result<()> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = self.registration.call(|env, object| {
            if java(java(env.call_method(object, "error", "()I", &[]))?.i())? == 0 {
                Ok(())
            } else {
                Err(Error::Native)
            }
        });
        if let Err(error) = result {
            self.failed = Some(error);
        }
        result
    }
    pub(crate) fn claim(grant: Grant) -> Result<Self> {
        let Grant { app, token } = grant;
        let vm = java(unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) })?;
        let object = call(&vm, |env| {
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            let object = java(
                java(env.call_method(
                    &activity,
                    "localTakeOpenScreen",
                    "(J)Lorg/localtake/studio/ScreenCapture;",
                    &[JValue::Long(token)],
                ))?
                .l(),
            )?;
            if object.is_null() {
                return Err(Error::Native);
            }
            match env.new_global_ref(&object) {
                Ok(global) => Ok(global),
                Err(_) => {
                    while !close_local(env, &object) {
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err(Error::Native)
                }
            }
        })?;
        let registration = Registration {
            object,
            _activity: app,
            vm,
            owner: thread::current().id(),
            closed: false,
        };
        let size = registration.call(|env, object| {
            if !java(java(env.call_method(object, "open", "()Z", &[]))?.z())?
                || !java(
                    java(env.call_method(object, "awaitPrepared", "(I)Z", &[JValue::Int(3000)]))?
                        .z(),
                )?
            {
                return Err(Error::Native);
            }
            let width = u32::try_from(java(
                java(env.call_method(object, "width", "()I", &[]))?.i(),
            )?)
            .map_err(|_| Error::Geometry)?;
            let height = u32::try_from(java(
                java(env.call_method(object, "height", "()I", &[]))?.i(),
            )?)
            .map_err(|_| Error::Geometry)?;
            Ok((width, height))
        })?;
        Ok(Self {
            registration,
            reader: Reader::new(size)?,
            failed: None,
            clock: None,
            _owner: PhantomData,
        })
    }
    fn command(&mut self, method: &str) -> Result<()> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = self.registration.call(|env, object| {
            if java(java(env.call_method(object, method, "()Z", &[]))?.z())? {
                Ok(())
            } else {
                Err(Error::Native)
            }
        });
        if let Err(error) = result {
            self.failed = Some(error);
        }
        result
    }
    pub(crate) fn start(&mut self) -> Result<()> {
        self.command("start")
    }
    pub(crate) fn start_qualified(&mut self) -> Result<()> {
        if self.clock.is_none() {
            self.clock = Some(super::clock::Clock::new(super::clock::read()?)?);
        }
        self.command("start")
    }
    pub(crate) fn pause(&mut self) -> Result<()> {
        self.command("pause")
    }
    pub(crate) fn next(&mut self, timeout_ms: u32) -> Result<Option<Frame>> {
        self.read_image(timeout_ms, false, false)
    }
    pub(crate) fn preview(&mut self, timeout_ms: u32) -> Result<Option<Frame>> {
        self.read_image(timeout_ms, true, false)
    }
    pub(crate) fn next_qualified(&mut self, timeout_ms: u32) -> Result<Option<Frame>> {
        self.read_image(timeout_ms, false, true)
    }
    fn read_image(
        &mut self,
        timeout_ms: u32,
        latest: bool,
        qualified: bool,
    ) -> Result<Option<Frame>> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        if timeout_ms > 10_000 {
            return Err(Error::Bounds);
        }
        let reader = &mut self.reader;
        let clock = &mut self.clock;
        let result = self.registration.call(|env, object| {
            let image = java(
                java(env.call_method(
                    object,
                    if latest {
                        "awaitLatestImage"
                    } else {
                        "awaitImage"
                    },
                    "(I)Landroid/media/Image;",
                    &[JValue::Int(timeout_ms as i32)],
                ))?
                .l(),
            )?;
            if image.is_null() {
                if java(java(env.call_method(object, "error", "()I", &[]))?.i())? != 0 {
                    return Err(Error::Native);
                }
                return Ok(None);
            }
            with_release(
                env,
                |env| {
                    if qualified {
                        reader.read_qualified_and_close(
                            env,
                            &image,
                            clock.as_mut().ok_or(Error::Clock)?,
                        )
                    } else {
                        reader.read_and_close(env, &image)
                    }
                    .map(Some)
                },
                |env| {
                    clear(env)?;
                    if java(
                        java(env.call_method(
                            object,
                            "released",
                            "(Landroid/media/Image;)Z",
                            &[JValue::Object(&image)],
                        ))?
                        .z(),
                    )? {
                        Ok(())
                    } else {
                        Err(Error::Native)
                    }
                },
            )
        });
        if let Err(error) = &result {
            super::debug_trace(|| {
                format!(
                    "capture-read-first-failure error={error:?} qualified={qualified} latest={latest}"
                )
            });
            self.failed = Some(*error);
        }
        result
    }
}
