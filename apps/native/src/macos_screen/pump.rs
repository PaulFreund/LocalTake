//! Private Slint-thread service. No normal UI wiring, window or source starts
//! on construction. Controller remains the sole picker/session state machine.
use super::{
    Error, Result, Retirement,
    controller::{Controller, Id, Platform, Request, Shutdown, Stage, View},
    session::Handle,
    stream::Progress,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use uuid::Uuid;
const ACTIVE: Duration = Duration::from_millis(50);
const CLOSING: Duration = Duration::from_millis(250);

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    pub(crate) view: View,
    pub(crate) closing: bool,
    /// A service callback is scheduled, not a guarantee that the loop runs.
    pub(crate) servicing: bool,
    /// Set only after a shutdown tick observes no actual Controller owner.
    pub(crate) ended: bool,
    /// Owner destruction before an observed end never fabricates completion.
    pub(crate) dropped: bool,
    pub(crate) ticks: u64,
}
#[derive(Clone)]
pub(crate) struct Observer(Arc<Mutex<Snapshot>>);
impl Observer {
    fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(crate) fn snapshot(&self) -> Snapshot {
        self.lock().clone()
    }
}
struct Owner<P: Platform + 'static> {
    controller: RefCell<Controller<P>>,
    timer: slint::Timer,
    closing: Cell<bool>,
    retirement_pending: Cell<bool>,
    observer: Observer,
    shutdown: Shutdown,
    retirement: Retirement,
    lease: Option<super::room::Lease>,
    listener: RefCell<Option<(Uuid, Rc<dyn Fn(&Snapshot)>)>>,
}
/// Detaching an obsolete subscriber cannot remove a newer subscriber.
pub(crate) struct Subscription<P: Platform + 'static> {
    owner: std::rc::Weak<Owner<P>>,
    id: Uuid,
}
impl<P: Platform + 'static> Drop for Subscription<P> {
    fn drop(&mut self) {
        if let Some(owner) = self.owner.upgrade() {
            let mut slot = owner.listener.borrow_mut();
            if slot.as_ref().is_some_and(|(id, _)| *id == self.id) {
                slot.take();
            }
        }
    }
}
impl<P: Platform + 'static> Owner<P> {
    fn notify(&self) {
        let callback = self
            .listener
            .borrow()
            .as_ref()
            .map(|(_, callback)| callback.clone());
        if let Some(callback) = callback {
            let snapshot = self.observer.snapshot();
            callback(&snapshot);
        }
    }
    fn publish(&self, view: View) {
        let busy = view.owner.is_some() || view.queued.is_some();
        let error = view.last.as_ref().and_then(|r| match r.stage {
            Stage::Ended(Err(error)) => Some(error),
            _ => None,
        });
        let mut state = self.observer.lock();
        state.view = view;
        state.closing = self.closing.get();
        drop(state);
        if let Some(lease) = &self.lease {
            lease.publish(busy, error);
        }
    }
    fn arm(this: &Rc<Self>, delay: Duration) {
        let weak = Rc::downgrade(this);
        this.timer
            .start(slint::TimerMode::SingleShot, delay, move || {
                if let Some(owner) = weak.upgrade() {
                    Self::tick(&owner);
                }
            });
        this.observer.lock().servicing = this.timer.running();
    }
    fn retire(this: &Rc<Self>, delay: Duration) {
        if this.retirement_pending.replace(true) {
            return;
        }
        this.observer.lock().servicing = true;
        // The Slint list owns this one callback; Owner does not own its timer
        // handle. No Owner -> strong callback -> Owner reference cycle exists.
        let owner = this.clone();
        slint::Timer::single_shot(delay, move || {
            owner.retirement_pending.set(false);
            Self::tick(&owner);
        });
    }
    fn begin_shutdown(this: &Rc<Self>) {
        if let Some(lease) = &this.lease {
            lease.request_close();
        }
        this.shutdown.close();
        if this.closing.replace(true) {
            return;
        }
        this.timer.stop();
        this.observer.lock().closing = true;
        // Even cancellation is serialized on a service tick. An outstanding
        // borrow/reentrant action cannot panic or start a queued replacement.
        Self::retire(this, Duration::ZERO);
        this.notify();
    }
    fn tick(this: &Rc<Self>) {
        if this.lease.as_ref().is_some_and(|lease| lease.closing()) && !this.closing.get() {
            // Already inside the service callback: the ordinary busy branch
            // below retains it if needed, without scheduling a second tick.
            this.shutdown.close();
            this.closing.set(true);
            this.timer.stop();
        }
        let Ok(mut controller) = this.controller.try_borrow_mut() else {
            if this.closing.get() {
                Self::retire(this, CLOSING);
            } else {
                Self::arm(this, ACTIVE);
            }
            return;
        };
        if this.closing.get() {
            let view = controller.view();
            if let Some(id) = view.queued.or_else(|| view.owner.as_ref().map(|o| o.id)) {
                controller.cancel(id);
            }
        }
        let view = controller.progress();
        drop(controller);
        let busy = view.owner.is_some() || view.queued.is_some();
        let delay = if view.owner.as_ref().is_some_and(|o| {
            matches!(
                o.stage,
                Stage::Session(Progress::Closing | Progress::Retained(_))
            )
        }) {
            CLOSING
        } else {
            ACTIVE
        };
        this.publish(view);
        {
            let mut state = this.observer.lock();
            state.ticks = state.ticks.saturating_add(1);
            state.servicing = busy;
            if this.closing.get() && !busy {
                state.ended = true;
            }
        }
        if busy {
            if this.closing.get() {
                Self::retire(this, CLOSING);
            } else {
                Self::arm(this, delay);
            }
        } else {
            this.timer.stop();
        }
        // All borrowing, metadata and scheduling is finished before external
        // property callbacks: a reentrant request keeps its own wake intact.
        this.notify();
    }
}
impl<P: Platform + 'static> Drop for Owner<P> {
    fn drop(&mut self) {
        let mut state = self.observer.lock();
        state.servicing = false;
        state.dropped = true;
        // Context/loop teardown can destroy an unserved callback. Ended stays
        // false; Controller/Session drops retain existing native retirement.
    }
}
struct Front<P: Platform + 'static>(Rc<Owner<P>>);
impl<P: Platform + 'static> Drop for Front<P> {
    fn drop(&mut self) {
        Owner::begin_shutdown(&self.0);
    }
}
pub(crate) struct Pump<P: Platform + 'static>(Rc<Front<P>>);
impl<P: Platform + 'static> Clone for Pump<P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<P: Platform + 'static> Pump<P> {
    pub(crate) fn new(controller: Controller<P>) -> Self {
        Self::with_lease(controller, None)
    }
    pub(crate) fn for_room(
        controller: Controller<P>,
        origin: std::time::Instant,
    ) -> (Self, super::room::Lease) {
        let view = controller.view();
        let lease = super::room::Lease::new(origin, view.owner.is_some() || view.queued.is_some());
        (Self::with_lease(controller, Some(lease.clone())), lease)
    }
    fn with_lease(controller: Controller<P>, lease: Option<super::room::Lease>) -> Self {
        let view = controller.view();
        let busy = view.owner.is_some() || view.queued.is_some();
        let shutdown = controller.shutdown_signal();
        let retirement = controller.retirement();
        let observer = Observer(Arc::new(Mutex::new(Snapshot {
            view,
            closing: false,
            servicing: false,
            ended: false,
            dropped: false,
            ticks: 0,
        })));
        let pump = Self(Rc::new(Front(Rc::new(Owner {
            controller: RefCell::new(controller),
            timer: slint::Timer::default(),
            closing: Cell::new(false),
            retirement_pending: Cell::new(false),
            observer,
            shutdown,
            retirement,
            lease,
            listener: RefCell::new(None),
        }))));
        if busy {
            Owner::arm(&pump.0.0, Duration::ZERO);
        }
        pump
    }
    pub(crate) fn observe(&self) -> Observer {
        self.0.0.observer.clone()
    }
    pub(crate) fn retirement(&self) -> Retirement {
        self.0.0.retirement.clone()
    }
    pub(crate) fn request(&self, request: Request) -> Result<Id> {
        self.request_mode(request, false)
    }
    pub(crate) fn request_preview(&self, request: Request) -> Result<Id> {
        self.request_mode(request, true)
    }
    fn request_mode(&self, request: Request, preview: bool) -> Result<Id> {
        let owner = &self.0.0;
        let _admission = owner
            .lease
            .as_ref()
            .map(|l| l.admit(request.origin))
            .transpose()?;
        if owner.closing.get() {
            return Err(Error::State);
        }
        let mut controller = owner.controller.try_borrow_mut().map_err(|_| Error::Busy)?;
        let id = if preview {
            controller.request_preview(request)?
        } else {
            controller.request(request)?
        };
        owner.publish(controller.view());
        drop(controller);
        Owner::arm(owner, Duration::ZERO);
        owner.notify();
        Ok(id)
    }
    pub(crate) fn cancel(&self, id: Id) -> Result<bool> {
        let owner = &self.0.0;
        if owner.closing.get() {
            return Err(Error::State);
        }
        let mut controller = owner.controller.try_borrow_mut().map_err(|_| Error::Busy)?;
        let cancelled = controller.cancel(id);
        owner.publish(controller.view());
        drop(controller);
        if cancelled {
            Owner::arm(owner, Duration::ZERO);
        }
        owner.notify();
        Ok(cancelled)
    }
    pub(crate) fn request_original(
        &self,
        request: Request,
        consent: super::stream::original::OriginalConsent,
    ) -> Result<(Id, super::room::Channel)> {
        let owner = &self.0.0;
        let _admission = owner
            .lease
            .as_ref()
            .map(|l| l.admit(request.origin))
            .transpose()?;
        if owner.closing.get() {
            return Err(Error::State);
        }
        let mut controller = owner.controller.try_borrow_mut().map_err(|_| Error::Busy)?;
        let result = controller.request_original(request, consent)?;
        owner.publish(controller.view());
        drop(controller);
        Owner::arm(owner, Duration::ZERO);
        owner.notify();
        Ok(result)
    }
    pub(crate) fn handoff_original(
        &self,
        from: Id,
        request: Request,
        consent: super::stream::original::OriginalConsent,
    ) -> Result<(Id, super::room::Channel)> {
        let owner = &self.0.0;
        let _admission = owner
            .lease
            .as_ref()
            .map(|l| l.admit(request.origin))
            .transpose()?;
        if owner.closing.get() {
            return Err(Error::State);
        }
        let mut controller = owner.controller.try_borrow_mut().map_err(|_| Error::Busy)?;
        let result = controller.handoff_original(from, request, consent)?;
        owner.publish(controller.view());
        drop(controller);
        Owner::arm(owner, Duration::ZERO);
        owner.notify();
        Ok(result)
    }
    pub(crate) fn resume_live(&self, from: Id, request: Request) -> Result<Id> {
        let owner = &self.0.0;
        let _admission = owner
            .lease
            .as_ref()
            .map(|l| l.admit(request.origin))
            .transpose()?;
        if owner.closing.get() {
            return Err(Error::State);
        }
        let mut controller = owner.controller.try_borrow_mut().map_err(|_| Error::Busy)?;
        let id = controller.resume_live(from, request)?;
        owner.publish(controller.view());
        drop(controller);
        Owner::arm(owner, Duration::ZERO);
        owner.notify();
        Ok(id)
    }
    pub(crate) fn handle(&self, id: Id) -> Result<Option<Handle>> {
        self.0
            .0
            .controller
            .try_borrow()
            .map_err(|_| Error::Busy)
            .map(|controller| controller.handle(id))
    }
    pub(crate) fn preview(&self, id: Id) -> Result<Option<super::source::preview::Preview>> {
        if self.0.0.closing.get() {
            return Ok(None);
        }
        self.0
            .0
            .controller
            .try_borrow()
            .map_err(|_| Error::Busy)
            .map(|controller| controller.preview(id))
    }
    /// Caller must keep the Slint loop running until Observer.ended is true.
    /// Closing/Retained is not permission to claim native shutdown complete.
    pub(crate) fn shutdown(&self) -> Observer {
        Owner::begin_shutdown(&self.0.0);
        self.observe()
    }
    pub(crate) fn subscribe(&self, callback: impl Fn(&Snapshot) + 'static) -> Subscription<P> {
        let id = Uuid::new_v4();
        *self.0.0.listener.borrow_mut() = Some((id, Rc::new(callback)));
        Subscription {
            owner: Rc::downgrade(&self.0.0),
            id,
        }
    }
    #[cfg(test)]
    pub(crate) fn owner_for_test(&self) -> impl Fn() -> bool + use<P> {
        let weak = Rc::downgrade(&self.0.0);
        move || weak.upgrade().is_some()
    }
    #[cfg(test)]
    pub(crate) fn borrowed_for_test(&self, f: impl FnOnce()) {
        let _borrow = self.0.0.controller.borrow_mut();
        f();
    }
}
#[cfg(target_os = "macos")]
impl Pump<super::controller::Native> {
    pub(crate) fn native(
        main: objc2::MainThreadMarker,
        screen: localtake_native_core::live::Screen,
    ) -> Self {
        Self::new(Controller::new(
            super::controller::Native::new(main),
            screen,
        ))
    }
}
