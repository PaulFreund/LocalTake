//! macOS screen recording permission, asked up front from the lobby together
//! with camera and microphone. Only the system permission state; no capture
//! starts here and no screen is chosen or shared.
use super::StudioWindow;
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc, time::Duration};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

fn granted() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub(crate) struct ScreenPermission {
    _timer: slint::Timer,
}

pub(crate) fn bind(app: &StudioWindow) -> ScreenPermission {
    app.set_screen_permission_required(true);
    app.set_screen_permission_granted(granted());
    let asked = Rc::new(Cell::new(false));
    let weak = app.as_weak();
    app.on_request_screen_permission(move || {
        if !granted() {
            if !asked.replace(true) {
                // macOS asks once per app; its dialog leads to the settings.
                unsafe { CGRequestScreenCaptureAccess() };
            } else {
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
                    .spawn();
            }
        }
        if let Some(app) = weak.upgrade() {
            let now = granted();
            app.set_screen_permission_granted(now);
            // macOS applies a new screen recording grant only to a restarted
            // app; once asked, it no longer holds up the lobby hint.
            if !now {
                app.set_screen_permission_required(false);
            }
        }
    });
    // The grant is made in the system settings; pick it up without a click.
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    timer.start(slint::TimerMode::Repeated, Duration::from_secs(2), move || {
        if let Some(app) = weak.upgrade() {
            let now = granted();
            if app.get_screen_permission_granted() != now {
                app.set_screen_permission_granted(now);
            }
        }
    });
    ScreenPermission { _timer: timer }
}
