//! Keep the iOS event loop alive for BOTH the real session join/retirement and
//! the owned document picker's acknowledged dismissal and screen retirement.
//! Stop is not a join.
use super::{StudioWindow, ios_documents, session_close::SessionClose};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
#[cfg(target_os = "ios")]
mod native;

pub(crate) trait ScreenClose {
    fn request_close(&self);
    fn poll_closed(&self) -> bool;
    fn result(&self) -> Result<(), String>;
    fn failure(&self) -> Option<String>;
}

pub(crate) struct Ui {
    window: slint::Weak<StudioWindow>,
    session: Rc<RefCell<SessionClose>>,
    documents: Rc<ios_documents::Ui>,
    screen: Option<Rc<dyn ScreenClose>>,
    closing: Cell<bool>,
    complete: Cell<bool>,
    polling: Cell<bool>,
    timer: slint::Timer,
}
pub(crate) fn bind(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    documents: Rc<ios_documents::Ui>,
) -> Rc<Ui> {
    bind_screen(app, session, documents, None)
}
pub(crate) fn bind_with_screen(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    documents: Rc<ios_documents::Ui>,
    screen: Rc<dyn ScreenClose>,
) -> Rc<Ui> {
    bind_screen(app, session, documents, Some(screen))
}
fn bind_screen(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    documents: Rc<ios_documents::Ui>,
    screen: Option<Rc<dyn ScreenClose>>,
) -> Rc<Ui> {
    let ui = Rc::new(Ui {
        window: app.as_weak(),
        session,
        documents,
        screen,
        closing: Cell::new(false),
        complete: Cell::new(false),
        polling: Cell::new(false),
        timer: slint::Timer::default(),
    });
    let weak = Rc::downgrade(&ui);
    ui.documents.coordinate_close(Rc::new(move || {
        if let Some(ui) = weak.upgrade() {
            ui.poll();
        }
    }));
    ui
}
impl Ui {
    fn begin(&self) {
        if self.closing.replace(true) {
            return;
        }
        if let Some(screen) = &self.screen {
            screen.request_close();
        }
        self.session.borrow_mut().request();
        if let Some(app) = self.window.upgrade() {
            app.set_application_closing(true);
            app.set_busy(true);
            app.set_status("Lokale Vorgänge werden beendet …".into());
        }
        // No RefCell/session borrow across a possibly synchronous completion.
        self.documents.request_close();
    }
    fn poll(&self) -> bool {
        if self.complete.get() {
            return true;
        }
        if !self.closing.get() || self.polling.replace(true) {
            return false;
        }
        struct Polling<'a>(&'a Cell<bool>);
        impl Drop for Polling<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _polling = Polling(&self.polling);
        // Main must keep driving SDK retirement and the actual encoder join
        // even while the session/recorder future waits for this same lease.
        let screen_ready = self.screen.as_ref().is_none_or(|s| s.poll_closed());
        let session_ready = self.session.borrow_mut().poll();
        let error = self.session.borrow().evidence().retirement_error;
        if let Some(error) = error
            && let Some(app) = self.window.upgrade()
        {
            app.set_error(error.into());
        }
        if let Some(screen) = &self.screen
            && let Some(error) = screen.failure()
            && let Some(app) = self.window.upgrade()
        {
            app.set_error(error.into());
        }
        if !screen_ready || !session_ready || !self.documents.closed() {
            return false;
        }
        self.complete.set(true);
        self.timer.stop();
        if let Some(app) = self.window.upgrade() {
            let _ = app.hide();
        }
        let _ = slint::quit_event_loop();
        true
    }
    pub(crate) fn request_close(self: &Rc<Self>) {
        self.begin();
        if self.poll() || self.timer.running() {
            return;
        }
        let weak = Rc::downgrade(self);
        // This timer exists only during shutdown; no idle/background poller.
        self.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(25),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.poll();
                }
            },
        );
    }
    /// After an exceptional event-loop return keep pumping the owning main
    /// thread. No live worker is detached or joined while it still needs main.
    /// The injected pump also exercises this contract without an Apple SDK.
    pub(crate) fn finish_with(&self, mut pump: impl FnMut()) -> Result<(), String> {
        self.begin();
        while !self.poll() {
            pump();
        }
        self.session
            .borrow()
            .result()
            .and_then(|_| match &self.screen {
                Some(screen) => screen.result(),
                None => Ok(()),
            })
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn finish_session(&self) -> Result<(), String> {
        self.finish_with(native::pump)
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        self.timer.stop();
        if !self.session.borrow().evidence().attached {
            self.session.borrow_mut().cancel_before_attach();
        }
        #[cfg(target_os = "ios")]
        let _ = self.finish_session();
    }
}
