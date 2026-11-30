//! Private command/status binding. Normal startup never calls bind; shared UI
//! remains unsupported until actual Mac acceptance and final capability work.
use super::{
    Error, Result,
    controller::{Id, Platform, Request},
    pump::{Pump, Snapshot, Subscription},
};
use crate::{
    StudioWindow,
    session_close::{Evidence, SessionClose},
};
use localtake_native_core::live::Screen;
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
mod model;
pub(super) use model::model as view_model;
pub(crate) use model::{Model, Phase};
#[derive(Clone, Debug)]
pub(crate) struct CloseStatus {
    pub(crate) requested: bool,
    pub(crate) screen_drained: bool,
    pub(crate) picker_retired: bool,
    pub(crate) workers_joined: bool,
    pub(crate) room: Evidence,
    pub(crate) external_retired: bool,
    pub(crate) ready: bool,
}
pub(crate) struct Commands {
    pub(crate) choose: Box<dyn Fn() -> Result<Id>>,
    pub(crate) cancel: Box<dyn Fn() -> Result<bool>>,
    pub(crate) close: Box<dyn Fn() -> Result<()>>,
}
pub(crate) struct Adapter<P: Platform + 'static> {
    pump: Pump<P>,
    screen: Screen,
    profile: Cell<Request>,
    session: Rc<RefCell<SessionClose>>,
    // Caller-owned proof for native constructor rollback and other owners;
    // screen/pump Ended alone never establishes whole-app quiescence.
    external_retired: Rc<dyn Fn() -> bool>,
    local_error: RefCell<Option<Error>>,
    model: RefCell<Model>,
    app: RefCell<slint::Weak<StudioWindow>>,
    subscription: RefCell<Option<Subscription<P>>>,
}
impl<P: Platform + 'static> Adapter<P> {
    pub(crate) fn new(
        pump: Pump<P>,
        screen: Screen,
        profile: Request,
        session: Rc<RefCell<SessionClose>>,
        external_retired: impl Fn() -> bool + 'static,
    ) -> Rc<Self> {
        let state = model::model(&pump.observe().snapshot(), screen.state(), profile, None);
        let owner = Rc::new(Self {
            pump,
            screen,
            profile: Cell::new(profile),
            session,
            external_retired: Rc::new(external_retired),
            local_error: RefCell::new(None),
            model: RefCell::new(state),
            app: RefCell::new(Default::default()),
            subscription: RefCell::new(None),
        });
        let weak = Rc::downgrade(&owner);
        *owner.subscription.borrow_mut() = Some(owner.pump.subscribe(move |snapshot| {
            if let Some(owner) = weak.upgrade() {
                owner.refresh(snapshot);
            }
        }));
        owner
    }
    fn refresh(&self, snapshot: &Snapshot) {
        let model = model::model(
            snapshot,
            self.screen.state(),
            self.profile.get(),
            *self.local_error.borrow(),
        );
        *self.model.borrow_mut() = model.clone();
        let app = self.app.borrow().upgrade();
        if let Some(app) = app {
            render(&app, &model);
        }
    }
    fn finish<T>(&self, result: Result<T>) -> Result<T> {
        *self.local_error.borrow_mut() = result.as_ref().err().copied();
        self.refresh(&self.pump.observe().snapshot());
        result
    }
    pub(crate) fn model(&self) -> Model {
        self.model.borrow().clone()
    }
    /// Called by the app's existing core-state notification path; no idle poll.
    pub(crate) fn core_changed(&self) {
        self.refresh(&self.pump.observe().snapshot());
    }
    pub(crate) fn configure(&self, profile: Request) -> Result<()> {
        if let Err(error) = profile.validate() {
            return self.finish(Err(error));
        }
        let state = self.pump.observe().snapshot();
        if state.closing {
            return self.finish(Err(Error::State));
        }
        if state.view.owner.is_some() {
            return self.finish(Err(Error::Busy));
        }
        self.profile.set(profile);
        self.finish(Ok(()))
    }
    pub(crate) fn choose(&self) -> Result<Id> {
        self.finish(self.pump.request(self.profile.get()))
    }
    pub(crate) fn cancel(&self) -> Result<bool> {
        let state = self.pump.observe().snapshot();
        let id = state.view.queued.or_else(|| state.view.owner.map(|o| o.id));
        self.finish(id.map_or(Ok(false), |id| self.pump.cancel(id)))
    }
    pub(crate) fn request_close(&self) -> Result<()> {
        let mut session = self.session.try_borrow_mut().map_err(|_| Error::Busy)?;
        self.pump.retirement().close();
        session.request();
        drop(session);
        self.pump.shutdown();
        self.refresh(&self.pump.observe().snapshot());
        Ok(())
    }
    pub(crate) fn close_status(&self) -> Result<CloseStatus> {
        let room = self
            .session
            .try_borrow()
            .map_err(|_| Error::Busy)?
            .evidence();
        let snapshot = self.pump.observe().snapshot();
        let picker_retired = self.pump.retirement().retired();
        let workers_joined = self.pump.retirement().workers_joined();
        let external_retired = (self.external_retired)();
        let ready = snapshot.closing
            && snapshot.ended
            && picker_retired
            && workers_joined
            && room.close_requested
            && room.attached
            && room.worker_joined
            && room.selections_retired
            && external_retired;
        Ok(CloseStatus {
            requested: snapshot.closing && room.close_requested,
            screen_drained: snapshot.ended,
            picker_retired,
            workers_joined,
            room,
            external_retired,
            ready,
        })
    }
    pub(crate) fn commands(self: &Rc<Self>) -> Commands {
        let choose = Rc::downgrade(self);
        let cancel = Rc::downgrade(self);
        let close = Rc::downgrade(self);
        Commands {
            choose: Box::new(move || choose.upgrade().ok_or(Error::State)?.choose()),
            cancel: Box::new(move || cancel.upgrade().ok_or(Error::State)?.cancel()),
            close: Box::new(move || close.upgrade().ok_or(Error::State)?.request_close()),
        }
    }
}
#[cfg(target_os = "macos")]
impl Adapter<super::controller::Native> {
    pub(crate) fn native(
        main: objc2::MainThreadMarker,
        screen: Screen,
        profile: Request,
        session: Rc<RefCell<SessionClose>>,
        external_retired: impl Fn() -> bool + 'static,
    ) -> Rc<Self> {
        Self::new(
            Pump::native(main, screen.clone()),
            screen,
            profile,
            session,
            external_retired,
        )
    }
}
fn render(app: &StudioWindow, model: &Model) {
    // Capture/live facts cannot impersonate local preview or durable originals.
    app.set_screen_supported(false);
    app.set_screen_preview_only(false);
    app.set_screen_picking(model.phase == Phase::Picking);
    app.set_screen_selected(model.selected);
    app.set_screen_running(false);
    app.set_screen_closing(model.closing);
    app.set_screen_recording_ready(false);
    app.set_screen_recording_selected(false);
    app.set_screen_handover_pending(false);
    app.set_screen_has_frame(false);
    app.set_screen_image(Default::default());
    app.set_screen_status(model.status.clone().into());
    app.set_screen_live_status(model.status.clone().into());
    app.set_screen_live_error(model.error.clone().into());
}
/// Private opt-in only. It does not enable the normal screen group, mutate core
/// live consent, bind recording/preview controls, hide a window or quit a loop.
pub(crate) fn bind<P: Platform + 'static>(app: &StudioWindow, owner: &Rc<Adapter<P>>) {
    *owner.app.borrow_mut() = app.as_weak();
    render(app, &owner.model());
    let commands = owner.commands();
    app.on_choose_screen(move || {
        let _ = (commands.choose)();
    });
    let commands = owner.commands();
    app.on_cancel_screen_picker(move || {
        let _ = (commands.cancel)();
    });
    let commands = owner.commands();
    app.on_clear_screen(move || {
        let _ = (commands.cancel)();
    });
}
