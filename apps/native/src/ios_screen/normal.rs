//! Main-owned attempt service and ordinary room/app retirement. Construction
//! opens nothing; the normal UI intentionally has no screen-start callback yet.
use super::{
    Error, Phase, Result,
    frames::Plan,
    original::{owner::MainOwner as OriginalOwner, scope::Scope as OriginalScope},
    room::{self, Capture, Lease, Owner},
};
use crate::{source_choices::Selection, video_encoder::Settings};
use localtake_native_core::Lifecycle;
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
#[cfg(test)]
mod draft_tests;
#[cfg(test)]
#[path = "normal/fixture.rs"]
mod lifecycle_fixture;
#[cfg(test)]
#[path = "normal/lifecycle_tests.rs"]
mod lifecycle_tests;
#[cfg(test)]
mod original_tests;
pub(in crate::ios_screen) mod preparation;
#[cfg(test)]
mod recorder_tests;
#[cfg(test)]
mod tests;

pub(crate) fn message(error: Error) -> &'static str {
    match error {
        Error::Interrupted => {
            "Bildschirmfreigabe durch eine Unterbrechung beendet. Erneut bestätigen."
        }
        Error::Format | Error::Sample | Error::Time | Error::PixelStatus(_) => {
            "Bildschirmformat konnte nicht sicher verarbeitet werden."
        }
        Error::Busy => "Vorherige Bildschirmfreigabe zuerst vollständig beenden.",
        _ => "Bildschirmfreigabe konnte nicht vollständig bestätigt werden.",
    }
}
pub(crate) struct Service<C: Capture> {
    selection: Selection,
    active: Option<(Lease, Owner<C>)>,
    opening: Option<Lease>,
    original: Option<(Lease, Box<dyn OriginalOwner>)>,
    original_opening: Option<Lease>,
    closing: bool,
    result: Result<()>,
}
impl<C: Capture> Service<C> {
    fn new(selection: Selection, lifecycle: Lifecycle) -> std::result::Result<Self, String> {
        selection
            .lock()
            .unwrap()
            .install_ios_screen_service(lifecycle)?;
        Ok(Self {
            selection,
            active: None,
            opening: None,
            original: None,
            original_opening: None,
            closing: false,
            result: Ok(()),
        })
    }
    /// Called only for a new explicit action. The closure's Err contract is the
    /// room owner's: no SDK start is left unowned on an unsuccessful open.
    fn prepare(&mut self, plan: Plan, settings: Settings) -> Result<Lease> {
        room::validate_profile(plan, settings)?;
        if self.closing
            || self.active.is_some()
            || self.opening.is_some()
            || self.original.is_some()
            || self.original_opening.is_some()
        {
            return Err(Error::Busy);
        }
        let lease = {
            let mut choices = self.selection.lock().unwrap();
            let lease = choices.ios_screen_room().ok_or(Error::State)?;
            choices
                .authorize_ios_screen(&lease)
                .map_err(|_| Error::State)?;
            lease
        };
        self.opening = Some(lease.clone());
        Ok(lease)
    }
    fn prepare_original(&mut self, plan: Plan) -> Result<Lease> {
        self.prepare_original_with(plan, false)
    }
    /// No normal UI/factory calls this while acquisition remains unqualified.
    fn prepare_next_original(&mut self, plan: Plan) -> Result<Lease> {
        self.prepare_original_with(plan, true)
    }
    fn prepare_original_with(&mut self, plan: Plan, next: bool) -> Result<Lease> {
        plan.validate()?;
        if self.closing
            || self.active.is_some()
            || self.opening.is_some()
            || self.original.is_some()
            || self.original_opening.is_some()
        {
            return Err(Error::Busy);
        }
        let lease = {
            let choices = self.selection.lock().unwrap();
            let lease = choices.ios_screen_room().ok_or(Error::State)?;
            if next {
                lease.prepare_next_original()?;
            }
            choices
                .authorize_ios_original(&lease)
                .map_err(|_| Error::State)?;
            lease
        };
        self.original_opening = Some(lease.clone());
        Ok(lease)
    }
    fn original_started(
        &mut self,
        lease: Lease,
        result: Result<Box<dyn OriginalOwner>>,
    ) -> Result<()> {
        assert!(self.original_opening.as_ref().is_some_and(|l| l.is(&lease)));
        self.original_opening = None;
        match result {
            Ok(owner) => {
                if self.closing {
                    owner.request_close();
                }
                self.result = Ok(());
                self.original = Some((lease, owner));
                Ok(())
            }
            Err(error) => {
                lease.request_close();
                self.selection.lock().unwrap().finish_ios_screen(&lease);
                self.result = Err(error);
                Err(error)
            }
        }
    }
    fn started(&mut self, lease: Lease, result: Result<Owner<C>>) -> Result<()> {
        assert!(self.opening.as_ref().is_some_and(|l| l.is(&lease)));
        self.opening = None;
        match result {
            Ok(owner) => {
                if self.closing {
                    owner.request_close();
                }
                self.result = Ok(());
                self.active = Some((lease, owner));
                Ok(())
            }
            Err(error) => {
                lease.request_close();
                self.selection.lock().unwrap().finish_ios_screen(&lease);
                self.result = Err(error);
                Err(error)
            }
        }
    }
    fn request_close(&mut self) {
        self.closing = true;
        let lease = self.selection.lock().unwrap().ios_screen_room();
        if let Some(lease) = lease {
            lease.request_close();
        }
        if let Some(lease) = &self.opening {
            lease.request_close();
        }
        if let Some(lease) = &self.original_opening {
            lease.request_close();
        }
        if let Some((_, owner)) = &self.original {
            owner.request_close();
        }
        if let Some((_, owner)) = &self.active {
            owner.request_close();
        }
    }
    fn poll(&mut self) -> bool {
        if let Some((lease, owner)) = &mut self.original {
            let current = self.selection.lock().unwrap().ios_screen_room();
            if self.closing || !current.as_ref().is_some_and(|r| r.is(lease)) {
                owner.request_close();
            }
            match owner.poll() {
                Phase::Ended(result) => {
                    self.result = result;
                    self.selection.lock().unwrap().finish_ios_screen(lease);
                    self.original.take(); // actual consumer destructor/join returned
                }
                Phase::Retained(error) => self.result = Err(error),
                _ => {}
            }
        }
        if let Some((lease, owner)) = &mut self.active {
            let current = self.selection.lock().unwrap().ios_screen_room();
            if self.closing || !current.as_ref().is_some_and(|r| r.is(lease)) {
                owner.request_close();
            }
            match owner.poll() {
                Phase::Ended(result) => {
                    self.result = result;
                    self.selection.lock().unwrap().finish_ios_screen(lease);
                    self.active.take(); // actual joins already returned
                }
                Phase::Retained(error) => {
                    self.result = Err(error);
                }
                _ => {}
            }
        }
        self.opening.is_none()
            && self.active.is_none()
            && self.original.is_none()
            && self.original_opening.is_none()
            && self
                .selection
                .lock()
                .unwrap()
                .ios_screen_room()
                .as_ref()
                .is_none_or(|r| r.ended() && r.original().ended())
    }
}
pub(crate) struct Ui<C: Capture + 'static> {
    window: slint::Weak<crate::StudioWindow>,
    service: RefCell<Service<C>>,
    polling: Cell<bool>,
    timer: slint::Timer,
}
pub(crate) fn bind_with<C: Capture + 'static>(
    app: &crate::StudioWindow,
    selection: Selection,
    lifecycle: Lifecycle,
) -> std::result::Result<Rc<Ui<C>>, String> {
    Ok(Rc::new(Ui {
        window: app.as_weak(),
        service: RefCell::new(Service::new(selection, lifecycle)?),
        polling: Cell::new(false),
        timer: slint::Timer::default(),
    }))
}
impl<C: Capture + 'static> Ui<C> {
    /// Private Main dispatch for a queued ordinary recorder preparation. No
    /// normal source/UI registers the factory before acquisition qualification.
    pub(in crate::ios_screen) fn prepare_requested<B: super::Backend + 'static>(
        self: &Rc<Self>,
        request: preparation::Request,
        raw: Plan,
        spec: crate::video_worker::Spec,
        wake: super::Wake,
        open: impl FnOnce(
            &mut super::original::take::Take<B>,
            localtake_native_core::StartedTake,
            &OriginalScope,
        ) -> Result<()>
        + 'static,
    ) -> Result<()> {
        let result = request.install(&mut self.service.borrow_mut(), raw, spec, wake, open);
        if self.service.borrow().original.is_some() {
            self.arm_timer();
        }
        result
    }
    fn start_with(
        self: &Rc<Self>,
        plan: Plan,
        settings: Settings,
        start: impl FnOnce(&Lease, Plan, Settings) -> Result<Owner<C>>,
    ) -> Result<()> {
        let lease = self.service.borrow_mut().prepare(plan, settings)?;
        // A synchronous native completion or app close may reenter Main.
        // Neither RefCell nor Choices is borrowed across the actual open.
        let result = start(&lease, plan, settings);
        self.service.borrow_mut().started(lease, result)?;
        self.arm_timer();
        Ok(())
    }
    /// The opener must return the owner created by start_bound for this scope.
    /// No normal UI callback or native constructor invokes this private route.
    fn start_original_with(
        self: &Rc<Self>,
        plan: Plan,
        start: impl FnOnce(&OriginalScope, Plan) -> Result<Box<dyn OriginalOwner>>,
    ) -> Result<()> {
        let lease = self.service.borrow_mut().prepare_original(plan)?;
        let result = start(&lease.original(), plan);
        self.service.borrow_mut().original_started(lease, result)?;
        self.arm_timer();
        Ok(())
    }
    fn arm_timer(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        // Only an explicitly opened owner has a timer. No idle SDK poller.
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
    fn poll(&self) -> bool {
        if self.polling.replace(true) {
            return false;
        }
        struct Reset<'a>(&'a Cell<bool>);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _reset = Reset(&self.polling);
        let (ready, idle, result) = {
            let mut service = self.service.borrow_mut();
            (
                service.poll(),
                service.active.is_none() && service.original.is_none(),
                service.result,
            )
        };
        if idle {
            self.timer.stop();
        }
        if let Err(error) = result
            && let Some(app) = self.window.upgrade()
        {
            app.set_error(message(error).into());
        }
        ready
    }
}
impl<C: Capture + 'static> crate::ios_close::ScreenClose for Ui<C> {
    fn failure(&self) -> Option<String> {
        self.service
            .borrow()
            .result
            .err()
            .map(|e| message(e).into())
    }
    fn request_close(&self) {
        self.service.borrow_mut().request_close();
    }
    fn poll_closed(&self) -> bool {
        self.poll()
    }
    fn result(&self) -> std::result::Result<(), String> {
        let service = self.service.borrow();
        if service.active.is_some()
            || service.opening.is_some()
            || service.original.is_some()
            || service.original_opening.is_some()
        {
            return Err("Bildschirmfreigabe noch nicht beendet.".into());
        }
        service.result.map_err(|e| message(e).into())
    }
}
impl<C: Capture + 'static> Drop for Ui<C> {
    fn drop(&mut self) {
        self.timer.stop();
        self.service.get_mut().request_close();
        // Normal ios_close pumps until completion. Exceptional owner loss uses
        // room::Owner's bounded Retained fallback, never a blocking Main join.
        self.service.get_mut().poll();
    }
}
#[cfg(target_os = "ios")]
pub(crate) fn bind(
    app: &crate::StudioWindow,
    selection: Selection,
    lifecycle: Lifecycle,
) -> std::result::Result<Rc<Ui<super::Capture>>, String> {
    bind_with(app, selection, lifecycle)
}
#[cfg(target_os = "ios")]
impl Ui<super::Capture> {
    /// Not connected to normal UI before Apple build and format qualification.
    pub(crate) fn start_explicit(self: &Rc<Self>, plan: Plan, settings: Settings) -> Result<()> {
        self.start_with(plan, settings, Owner::start_native)
    }
}
