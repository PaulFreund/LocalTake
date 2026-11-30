//! Platform notifications publish a coalesced signal. The room actor
//! owns cancellation, durability and real joins; no OS sleep is delayed here.
use localtake_native_core::Lifecycle;

pub(crate) struct Monitor {
    signal: Lifecycle,
    #[cfg(any(windows, target_os = "macos", target_os = "ios"))]
    _registration: platform::Registration,
}
impl Monitor {
    pub(crate) fn start() -> Result<Self, String> {
        #[cfg(not(target_os = "ios"))]
        let signal = Lifecycle::default();
        #[cfg(target_os = "ios")]
        let signal = Lifecycle::initially_suspended();
        Ok(Self {
            #[cfg(any(windows, target_os = "macos", target_os = "ios"))]
            _registration: platform::Registration::start(signal.clone())?,
            signal,
        })
    }
    pub(crate) fn signal(&self) -> Lifecycle {
        self.signal.clone()
    }
}

#[cfg(any(target_os = "ios", test))]
#[cfg_attr(test, allow(dead_code))]
mod ios_signal;
#[cfg(any(target_os = "macos", test))]
mod notification_signal;
#[cfg(target_os = "ios")]
#[path = "system_lifecycle/ios.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "system_lifecycle/macos.rs"]
mod platform;

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        collections::BTreeMap,
        ffi::c_void,
        sync::{Mutex, OnceLock},
    };
    use windows::Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE},
        System::Power::{
            DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY,
            PowerRegisterSuspendResumeNotification, PowerUnregisterSuspendResumeNotification,
        },
        UI::WindowsAndMessaging::{
            DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
        },
    };
    #[derive(Default)]
    struct Registry {
        next: usize,
        entries: BTreeMap<usize, Lifecycle>,
    }
    fn registry() -> &'static Mutex<Registry> {
        static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
        REGISTRY.get_or_init(Mutex::default)
    }
    // Context is a never-reused integer token, never dereferenced. Cancellation
    // need not be assumed to join callbacks: removed tokens are harmless, and a
    // callback never touches an allocation owned by a dropped registration.
    unsafe extern "system" fn notify(
        context: *const c_void,
        kind: u32,
        _setting: *const c_void,
    ) -> u32 {
        if let Ok(registry) = registry().lock() {
            if let Some(signal) = registry.entries.get(&(context as usize)) {
                match kind {
                    PBT_APMSUSPEND => signal.suspend(),
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => signal.resume(),
                    _ => {}
                }
            }
        }
        ERROR_SUCCESS.0
    }
    pub(super) struct Registration {
        token: usize,
        handle: HPOWERNOTIFY,
    }
    impl Registration {
        pub(super) fn start(signal: Lifecycle) -> Result<Self, String> {
            let token = {
                let mut registry = registry()
                    .lock()
                    .map_err(|_| "Windows-Systemüberwachung nicht verfügbar.".to_string())?;
                let token = registry
                    .next
                    .checked_add(1)
                    .ok_or("Windows-Systemüberwachung: Kennungen erschöpft.")?;
                registry.next = token;
                registry.entries.insert(token, signal);
                token
            };
            let parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(notify),
                Context: token as *mut c_void,
            };
            let mut handle = std::ptr::null_mut();
            let result = unsafe {
                PowerRegisterSuspendResumeNotification(
                    DEVICE_NOTIFY_CALLBACK,
                    HANDLE(
                        (&parameters as *const DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS)
                            .cast_mut()
                            .cast(),
                    ),
                    &mut handle,
                )
            };
            if result != ERROR_SUCCESS {
                if let Ok(mut registry) = registry().lock() {
                    registry.entries.remove(&token);
                }
                return Err(format!(
                    "Windows-Systemüberwachung konnte nicht registriert werden ({}).",
                    result.0
                ));
            }
            Ok(Self {
                token,
                handle: HPOWERNOTIFY(handle as isize),
            })
        }
    }
    impl Drop for Registration {
        fn drop(&mut self) {
            // The short registry lock also retires an already-entered callback.
            if let Ok(mut registry) = registry().lock() {
                registry.entries.remove(&self.token);
            }
            let result = unsafe { PowerUnregisterSuspendResumeNotification(self.handle) };
            if result != ERROR_SUCCESS {
                eprintln!(
                    "Windows-Systemüberwachung konnte nicht abgemeldet werden ({}); ihr Callback ist bereits gesperrt.",
                    result.0
                );
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn windows_lifecycle_real_registration_and_callback_token_retirement() {
            let monitor = Monitor::start().unwrap();
            let signal = monitor.signal();
            let token = monitor._registration.token;
            let call = |kind| unsafe { notify(token as *const c_void, kind, std::ptr::null()) };
            assert_eq!(call(0), 0);
            assert_eq!(signal.interruption_count(), 0);
            assert_eq!(call(PBT_APMSUSPEND), 0);
            assert_eq!(call(PBT_APMSUSPEND), 0);
            assert!(signal.is_suspended());
            assert_eq!(signal.interruption_count(), 1);
            call(PBT_APMRESUMEAUTOMATIC);
            call(PBT_APMRESUMESUSPEND);
            assert!(!signal.is_suspended());
            assert_eq!(signal.interruption_count(), 1);
            drop(monitor);
            call(PBT_APMSUSPEND);
            assert_eq!(signal.interruption_count(), 1);
            let next = Monitor::start().unwrap();
            assert_ne!(next._registration.token, token);
        }
    }
}
