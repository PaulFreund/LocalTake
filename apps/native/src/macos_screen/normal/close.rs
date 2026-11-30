use super::*;
use std::time::Duration;
impl<P: Platform + 'static> Ui<P> {
    fn begin_close(&self) {
        if self.closing.replace(true) {
            return;
        }
        self.clear_preview();
        // Seal the process registry before final proof; never seal on a room change.
        self.retirement.close();
        let pump = self.room.borrow().as_ref().map(|r| r.pump.clone());
        if let Some(pump) = pump {
            pump.shutdown();
        }
        self.session.borrow_mut().request();
        if let Some(app) = self.window.upgrade() {
            app.set_application_closing(true);
            app.set_busy(true);
            app.set_status("Bildschirmquellen und Raum werden tatsächlich beendet …".into());
        }
    }
    fn poll_close(&self) -> bool {
        if self.complete.get() {
            return true;
        }
        if !self.closing.get() {
            return false;
        }
        let session_ready = self.session.borrow_mut().poll();
        let screen_ready = self
            .room
            .borrow()
            .as_ref()
            .is_none_or(|r| r.pump.observe().snapshot().ended && r.lease.closed());
        if !session_ready
            || !screen_ready
            || !self.retirement.retired()
            || !self.retirement.workers_joined()
        {
            return false;
        }
        self.complete.set(true);
        self.close_timer.stop();
        if let Some(app) = self.window.upgrade() {
            let _ = app.hide();
        }
        let _ = slint::quit_event_loop();
        true
    }
    pub(crate) fn request_close(self: &Rc<Self>) {
        self.begin_close();
        if self.poll_close() || self.close_timer.running() {
            return;
        }
        let weak = Rc::downgrade(self);
        // Shutdown only: active screen service retains its existing50/250ms pump.
        self.close_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(25),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.poll_close();
                }
            },
        );
    }
    pub(crate) fn finish_with(&self, mut pump: impl FnMut()) -> Result<(), String> {
        self.begin_close();
        while !self.poll_close() {
            pump();
            slint::platform::update_timers_and_animations();
        }
        self.session.borrow().result()
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn finish_session(&self) -> Result<(), String> {
        self.finish_with(platform::pump)
    }
}
impl<P: Platform + 'static> Drop for Ui<P> {
    fn drop(&mut self) {
        self.close_timer.stop();
        if !self.session.borrow().evidence().attached {
            self.session.borrow_mut().cancel_before_attach();
        }
        self.begin_close();
        #[cfg(target_os = "macos")]
        let _ = self.finish_session();
    }
}
