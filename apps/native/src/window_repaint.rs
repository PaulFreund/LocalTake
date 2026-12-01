//! Full repaint after the window returns from minimized (Paul 01.12.: on
//! Windows parts of the window stayed stale after minimizing). Slint's
//! software renderer only redraws dirty regions; the buffer content is not
//! kept while the window is minimized. Two complete repaints follow a restore
//! (one at once, one shortly after, in case the first frame raced the restore).
use super::StudioWindow;
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc, time::Duration};

pub(crate) struct Repaint {
    _timer: slint::Timer,
}

pub(crate) fn bind(app: &StudioWindow) -> Repaint {
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    let was_minimized = Rc::new(Cell::new(false));
    let pending = Rc::new(Cell::new(0u8));
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(app) = weak.upgrade() else { return };
        let minimized = app.window().is_minimized();
        if was_minimized.replace(minimized) && !minimized {
            pending.set(2);
        }
        if pending.get() > 0 && !minimized {
            pending.set(pending.get() - 1);
            app.set_repaint_all(!app.get_repaint_all());
            app.window().request_redraw();
        }
    });
    Repaint { _timer: timer }
}
