//! Activity-bound JNI calls only. All capture streams stay in their Rust owner.
use super::{StudioWindow, android_cameras, android_inputs, devices::Inventory};
use jni::{
    JNIEnv, JavaVM,
    objects::{JObject, JObjectArray, JString},
};
use slint::ComponentHandle;
use slint::android::AndroidApp;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

static CONTEXT: Mutex<Option<AndroidApp>> = Mutex::new(None);
thread_local! { static UI: RefCell<Option<slint::Weak<StudioWindow>>> = const { RefCell::new(None) }; }

pub(crate) struct Context(AndroidApp);
impl Context {
    pub(crate) fn install(app: AndroidApp) -> Self {
        *CONTEXT.lock().unwrap() = Some(app.clone());
        Self(app)
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        let mut current = CONTEXT.lock().unwrap();
        if current.as_ref() == Some(&self.0) {
            *current = None;
        }
    }
}
fn call<T>(f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<T>) -> Option<T> {
    let app = CONTEXT.lock().unwrap().clone()?;
    call_on(&app, f)
}
pub(crate) fn activity() -> Option<AndroidApp> {
    CONTEXT.lock().unwrap().clone()
}
pub(crate) fn call_on<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Option<T> {
    // AndroidApp keeps the VM/Activity alive until all application workers join.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let result = env.with_local_frame(64, |env| {
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        f(env, &activity)
    });
    if env.exception_check().unwrap_or(true) {
        let _ = env.exception_clear();
        return None;
    }
    result.ok()
}
extern "system" fn audio_focus_changed(
    _env: JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
    token: jni::sys::jlong,
    change: jni::sys::jint,
) {
    // No JNI/device calls or unwind across the Java callback boundary.
    let _ = std::panic::catch_unwind(|| super::playback::focus::changed(token, change));
}
pub(crate) struct AudioFocus(AndroidApp);
impl AudioFocus {
    pub(crate) fn bind() -> Option<Self> {
        let app = CONTEXT.lock().unwrap().clone()?;
        // NativeActivity dlopen does not establish Java native-method lookup.
        // Register against the actual Activity class, not FindClass on an attached
        // native thread (whose system loader cannot see application classes).
        call_on(&app, |env, app| {
            let class = env.get_object_class(app)?;
            env.register_native_methods(
                class,
                &[jni::NativeMethod {
                    name: "localTakeAudioFocusChanged".into(),
                    sig: "(JI)V".into(),
                    fn_ptr: audio_focus_changed as *mut std::ffi::c_void,
                }],
            )
        })?;
        Some(Self(app))
    }
    pub(crate) fn request(&self, token: i64) -> bool {
        call_on(&self.0, |env, app| {
            env.call_method(
                app,
                "localTakeRequestAudioFocus",
                "(J)Z",
                &[jni::objects::JValue::Long(token)],
            )?
            .z()
        })
        .unwrap_or(false)
    }
    pub(crate) fn abandon(&self, token: i64) {
        // Retain the exact requesting Activity through the actual output close.
        // A newer Context must not redirect this older generation's abandon.
        let _ = call_on(&self.0, |env, app| {
            env.call_method(
                app,
                "localTakeAbandonAudioFocus",
                "(J)V",
                &[jni::objects::JValue::Long(token)],
            )
            .map(|_| ())
        });
    }
}
pub(crate) fn microphone_status() -> i32 {
    call(|env, app| {
        env.call_method(app, "microphonePermissionStatus", "()I", &[])?
            .i()
    })
    .unwrap_or(4)
}
pub(crate) fn microphone_granted() -> bool {
    microphone_status() == 2
}
pub(crate) fn microphone_capture_epoch() -> i64 {
    call(|env, app| {
        env.call_method(app, "localTakeMicrophoneCaptureEpoch", "()J", &[])?
            .j()
    })
    .unwrap_or(0)
}
fn camera_status() -> i32 {
    call(|env, app| {
        env.call_method(app, "cameraPermissionStatus", "()I", &[])?
            .i()
    })
    .unwrap_or(4)
}
/// Sensor orientation of a listed camera (raw ID), if the system reports it.
pub(crate) fn camera_orientation_on(app: &AndroidApp, id: &str) -> Option<i32> {
    call_on(app, |env, activity| {
        let id = env.new_string(id)?;
        env.call_method(
            activity,
            "cameraSensorOrientation",
            "(Ljava/lang/String;)I",
            &[jni::objects::JValue::Object(&id)],
        )?
        .i()
    })
    .filter(|angle| matches!(angle, 0 | 90 | 180 | 270))
}
pub(crate) fn camera_granted_on(app: &AndroidApp) -> bool {
    call_on(app, |env, activity| {
        env.call_method(activity, "cameraPermissionStatus", "()I", &[])?
            .i()
    }) == Some(2)
}
fn request_camera() {
    let _ = call(|env, app| {
        env.call_method(app, "requestCameraPermission", "()V", &[])
            .map(|_| ())
    });
}
fn render_camera(app: &StudioWindow, status: i32) {
    super::android_camera::permission_changed(status == 2);
    app.set_camera_permission_required(true);
    app.set_camera_permission_granted(status == 2);
    app.set_camera_permission_pending(status == 1);
    app.set_camera_permission_status(
        match status {
            0 => "Android-Kamerazugriff nicht erlaubt. Nur auf eigenen Tastendruck anfragen.",
            1 => "Android fragt nach dem Kamerazugriff …",
            2 => "Android-Kamerazugriff erlaubt. Kamera bewusst aus der aktuellen Liste auswählen.",
            3 => {
                "Kamerazugriff abgelehnt. Ohne Kamera weiterarbeiten oder bewusst erneut anfragen."
            }
            _ => "Kamerafreigabe momentan nicht verfügbar. Später bewusst erneut versuchen.",
        }
        .into(),
    );
}
pub(crate) fn api_level() -> Option<i32> {
    call(|env, _| {
        env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()
    })
}
// Debug-build metadata only: no device ID, sample value, room or credential.
// A failed diagnostic must never replace the original capture error.
pub(crate) fn audio_diagnostic(message: &str) {
    #[cfg(debug_assertions)]
    let _ = call(|env, _| {
        let tag = env.new_string("LocalTakeAudio")?;
        let message = env.new_string(message)?;
        env.call_static_method(
            "android/util/Log",
            "w",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[
                jni::objects::JValue::Object(tag.as_ref()),
                jni::objects::JValue::Object(message.as_ref()),
            ],
        )?;
        Ok(())
    });
    #[cfg(not(debug_assertions))]
    let _ = message;
}
fn request_microphone() {
    let _ = call(|env, app| {
        env.call_method(app, "requestMicrophonePermission", "()V", &[])
            .map(|_| ())
    });
}
pub(crate) fn inventory(stop: &AtomicBool) -> Inventory {
    let result = call(|env, app| {
        let mut list = Inventory::default();
        for (method, output) in [
            ("localTakeAudioInputs", false),
            ("localTakeAudioOutputs", true),
        ] {
            if stop.load(Ordering::Acquire) {
                break;
            }
            let array = JObjectArray::from(
                env.call_method(app, method, "()[Ljava/lang/String;", &[])?
                    .l()?,
            );
            let length = env.get_array_length(&array)?;
            if length > 128 {
                list.issues
                    .push("Android-Geräteliste überschreitet das Budget.".into());
                continue;
            }
            for i in 0..length {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let object = env.get_object_array_element(&array, i)?;
                let object = env.auto_local(object);
                let string: &JString<'_> = object.as_ref().into();
                let value: String = env.get_string(string)?.into();
                let device = if output {
                    android_inputs::parse_output(&value)
                } else {
                    android_inputs::parse(&value)
                };
                match device.and_then(|device| list.push(device)) {
                    Ok(()) => {}
                    Err(_) => {
                        // One bounded notice, never include opaque endpoint IDs.
                        let notice =
                            "Mindestens ein Android-Audiogerät konnte nicht gelesen werden.";
                        if !list.issues.iter().any(|s| s == notice) {
                            list.issues.push(notice.into());
                        }
                    }
                }
            }
        }
        Ok(list)
    });
    let mut list = result
        .unwrap_or_else(|| Inventory::failure("Android-Audiogeräte konnten nicht gelesen werden."));
    // Separate JNI frame/exception boundary: camera-service failure must not
    // turn a valid audio inventory into an apparently empty device list.
    if !stop.load(Ordering::Acquire) {
        let cameras = call(|env, app| {
            let array = JObjectArray::from(
                env.call_method(app, "localTakeCameras", "()[Ljava/lang/String;", &[])?
                    .l()?,
            );
            let length = env.get_array_length(&array)?;
            if length > 128 {
                return Ok(Inventory::failure(
                    "Android-Kameraliste überschreitet das Budget.",
                ));
            }
            let mut cameras = Inventory::default();
            for i in 0..length {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let object = env.get_object_array_element(&array, i)?;
                let object = env.auto_local(object);
                let string: &JString<'_> = object.as_ref().into();
                let value: String = env.get_string(string)?.into();
                if android_cameras::parse(&value)
                    .and_then(|d| cameras.push(d))
                    .is_err()
                    && cameras.issues.is_empty()
                {
                    cameras
                        .issues
                        .push("Mindestens eine Android-Kamera konnte nicht gelesen werden.".into());
                }
            }
            Ok(cameras)
        });
        let cameras = cameras.unwrap_or_else(|| Inventory::failure("Android-Kamerametadaten konnten nicht gelesen werden; Audioübersicht bleibt erhalten."));
        list.devices.extend(cameras.devices);
        list.issues.extend(cameras.issues);
    }
    list.issues.push("Kameraübersicht liest nur Metadaten. Kameraaufnahme und Freigabe sind auf Android noch nicht angebunden. Die gewählte Audioausgangsroute wird beim Einschalten des Audioempfangs geprüft.".into());
    android_inputs::finish(&mut list);
    list
}
fn render(app: &StudioWindow, status: i32) {
    app.set_microphone_permission_required(true);
    app.set_microphone_permission_granted(status == 2);
    app.set_microphone_permission_pending(status == 1);
    app.set_microphone_permission_status(match status {
        0 => "Für ein Mikrofon zuerst den Android-Zugriff erlauben. Das startet keine Aufnahme.",
        1 => "Android fragt nach dem Mikrofonzugriff …",
        2 => "Android-Mikrofonzugriff erlaubt. Eingänge weiterhin einzeln auswählen und freigeben.",
        3 => "Mikrofonzugriff nicht erlaubt. Ohne Mikrofon weiterarbeiten oder bewusst erneut anfragen.",
        _ => "Android-Mikrofonfreigabe momentan nicht verfügbar.",
    }.into());
}
pub(crate) fn refresh_permission_ui() {
    UI.with_borrow(|slot| {
        if let Some(app) = slot.as_ref().and_then(|w| w.upgrade()) {
            render(&app, microphone_status());
            render_camera(&app, camera_status());
            open_launch_link(&app);
        }
    });
}
/// An invitation link that opened the app (App Link on /join) fills the
/// join form once; joining itself stays the user's tap.
fn open_launch_link(app: &StudioWindow) {
    let link = call(|env, activity| {
        let value = env
            .call_method(activity, "localTakeTakeLink", "()Ljava/lang/String;", &[])?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let text: String = env.get_string(&JString::from(value))?.into();
        Ok(Some(text))
    })
    .flatten();
    if let Some(link) = link {
        app.invoke_open_invitation(link.into());
    }
}
pub(crate) struct PermissionUi {
    timer: slint::Timer,
    camera_timer: slint::Timer,
}
impl Drop for PermissionUi {
    fn drop(&mut self) {
        self.timer.stop();
        self.camera_timer.stop();
        UI.with_borrow_mut(|slot| *slot = None);
    }
}
pub(crate) fn bind(app: &StudioWindow) -> Rc<PermissionUi> {
    let state = Rc::new(PermissionUi {
        timer: slint::Timer::default(),
        camera_timer: slint::Timer::default(),
    });
    UI.with_borrow_mut(|slot| *slot = Some(app.as_weak()));
    render(app, microphone_status());
    render_camera(app, camera_status());
    // Cold start from an invitation link: the first Resume may precede this.
    open_launch_link(app);
    let (weak, window) = (Rc::downgrade(&state), app.as_weak());
    app.on_request_microphone_permission(move || {
        let (Some(state), Some(app)) = (weak.upgrade(), window.upgrade()) else {
            return;
        };
        if app.get_busy()
            || app.get_source_choice_locked()
            || app.get_microphone_permission_pending()
            || app.get_camera_permission_pending()
        {
            return;
        }
        request_microphone();
        let status = microphone_status();
        render(&app, status);
        if status != 1 {
            return;
        }
        let (weak, window) = (Rc::downgrade(&state), app.as_weak());
        state.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let (Some(state), Some(app)) = (weak.upgrade(), window.upgrade()) else {
                    return;
                };
                let status = microphone_status();
                render(&app, status);
                if status != 1 {
                    state.timer.stop();
                }
            },
        );
    });
    let (weak, window) = (Rc::downgrade(&state), app.as_weak());
    app.on_request_camera_permission(move || {
        let (Some(state), Some(app)) = (weak.upgrade(), window.upgrade()) else {
            return;
        };
        if app.get_busy()
            || app.get_source_choice_locked()
            || app.get_camera_permission_pending()
            || app.get_microphone_permission_pending()
        {
            return;
        }
        request_camera();
        let status = camera_status();
        render_camera(&app, status);
        if status != 1 {
            return;
        }
        let (weak, window) = (Rc::downgrade(&state), app.as_weak());
        state.camera_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let (Some(state), Some(app)) = (weak.upgrade(), window.upgrade()) else {
                    return;
                };
                let status = camera_status();
                render_camera(&app, status);
                if status != 1 {
                    state.camera_timer.stop();
                }
            },
        );
    });
    state
}
