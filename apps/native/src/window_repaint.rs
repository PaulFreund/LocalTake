//! Full repaint after the window returns from minimized (Paul 01.12.: on
//! Windows parts of the window stayed stale after minimizing). Slint's
//! software renderer only redraws dirty regions; the buffer content is not
//! kept while the window is minimized. Two complete repaints follow a restore
//! (one at once, one shortly after, in case the first frame raced the restore).
//!
//! Windows (Paul 02.12.: a quick minimize/restore still left it black): the
//! restore is taken from the window's own WM_SIZE messages, so no minimize is
//! missed between two polls. Other platforms poll the minimized state.
use super::StudioWindow;
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc, time::Duration};

pub(crate) struct Repaint {
    _timer: slint::Timer,
}

/// Two complete repaints: toggling the root background marks the whole
/// window dirty; the second one follows after the restore animation.
fn repaint_twice(app: &StudioWindow) {
    let full = |app: &StudioWindow| {
        app.set_repaint_all(!app.get_repaint_all());
        app.window().request_redraw();
    };
    full(app);
    let weak = app.as_weak();
    slint::Timer::single_shot(Duration::from_millis(200), move || {
        if let Some(app) = weak.upgrade() {
            full(&app);
        }
    });
}

pub(crate) fn bind(app: &StudioWindow) -> Repaint {
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    let was_minimized = Rc::new(Cell::new(false));
    let hooked = Cell::new(false);
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(app) = weak.upgrade() else { return };
        if !hooked.get() {
            hooked.set(windows_hook::install(&app));
        }
        let minimized = app.window().is_minimized();
        if was_minimized.replace(minimized) && !minimized {
            repaint_twice(&app);
        }
    });
    Repaint { _timer: timer }
}

#[cfg(windows)]
mod windows_hook {
    use super::{StudioWindow, repaint_twice};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::ComponentHandle;
    use std::{
        cell::RefCell,
        sync::atomic::{AtomicBool, Ordering},
    };
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::WM_SIZE,
        },
    };

    const SUBCLASS_ID: usize = 0x4c54_5250; // "LTRP"
    const SIZE_MINIMIZED: usize = 1;
    static MINIMIZED: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static APP: RefCell<Option<slint::Weak<StudioWindow>>> = const { RefCell::new(None) };
    }

    /// Installs once the native window exists; false until then.
    pub(super) fn install(app: &StudioWindow) -> bool {
        let handle = app.window().window_handle();
        let Ok(raw) = handle.window_handle() else {
            return false;
        };
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return true; // Not a Win32 window: nothing to hook.
        };
        APP.with(|slot| *slot.borrow_mut() = Some(app.as_weak()));
        let hwnd = HWND(raw.hwnd.get() as *mut _);
        // SAFETY: the window belongs to this UI thread; the procedure only
        // reads its arguments and forwards to DefSubclassProc.
        unsafe { SetWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID, 0) }.as_bool()
    }

    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if message == WM_SIZE {
            if wparam.0 == SIZE_MINIMIZED {
                MINIMIZED.store(true, Ordering::Release);
            } else if MINIMIZED.swap(false, Ordering::AcqRel) {
                // Never re-enter Slint from inside the window procedure.
                let _ = slint::invoke_from_event_loop(|| {
                    APP.with(|slot| {
                        if let Some(app) = slot.borrow().as_ref().and_then(|w| w.upgrade()) {
                            repaint_twice(&app);
                        }
                    });
                });
            }
        }
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }
}

#[cfg(not(windows))]
mod windows_hook {
    pub(super) fn install(_: &super::StudioWindow) -> bool {
        true
    }
}
