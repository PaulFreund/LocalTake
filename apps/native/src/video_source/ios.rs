//! Explicit volatile iOS camera choice. No permission request, SDK work or
//! default device at construction; normal Camera factories stay unavailable.
use super::{Factory, LiveFactory, macos};
use crate::video_encoder::Settings;
use localtake_native_core::Lifecycle;
use macos::{Admission, Callback, Error, Layout, Registration, Result};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
pub(crate) mod orientation;
use orientation::Orientation;

#[derive(Clone)]
struct Ticket {
    selected: Arc<AtomicBool>,
    admitted: Arc<AtomicBool>,
    room: Option<Arc<AtomicBool>>,
    lifecycle: Lifecycle,
    generation: u64,
}
impl Ticket {
    fn check(&self) -> Result<()> {
        if self.selected.load(Ordering::Acquire)
            && self.admitted.load(Ordering::Acquire)
            && self
                .room
                .as_ref()
                .is_none_or(|room| room.load(Ordering::Acquire))
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
        {
            Ok(())
        } else {
            Err(Error::Changed)
        }
    }
    fn admission(&self) -> Admission {
        let ticket = self.clone();
        Arc::new(move || ticket.check())
    }
}
#[cfg(target_os = "ios")]
fn occupied() -> Arc<AtomicBool> {
    use std::sync::OnceLock;
    static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    OCCUPIED
        .get_or_init(|| Arc::new(AtomicBool::new(false)))
        .clone()
}
// No Debug/Serialize: device IDs and the choice token never enter saved rooms.
pub(crate) struct Camera {
    id: Arc<str>,
    ticket: Ticket,
    orientation: Orientation,
}
impl Camera {
    pub(crate) fn selected(id: String, lifecycle: Lifecycle) -> super::Result<Self> {
        Self::selected_under(id, lifecycle, Arc::new(AtomicBool::new(true)))
    }
    /// The private inventory owner can revoke every choice issued from an old
    /// list, including retained factories. A new list always has a new token.
    pub(crate) fn selected_under(
        id: String,
        lifecycle: Lifecycle,
        admitted: Arc<AtomicBool>,
    ) -> super::Result<Self> {
        if !macos::valid_id(&id) {
            return Err(super::Error::Input);
        }
        let ticket = Ticket {
            selected: Arc::new(AtomicBool::new(true)),
            admitted,
            room: None,
            generation: lifecycle.interruption_count(),
            lifecycle,
        };
        ticket.check().map_err(|_| super::Error::Unavailable)?;
        Ok(Self {
            id: id.into(),
            ticket,
            orientation: Orientation::Sensor,
        })
    }
    pub(crate) fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }
    pub(crate) fn orientation(&self) -> Orientation {
        self.orientation
    }
    pub(crate) fn revoke(&self) {
        self.ticket.selected.store(false, Ordering::Release);
    }
    pub(crate) fn current(&self) -> bool {
        self.ticket.check().is_ok()
    }
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn live_factory(&self) -> LiveFactory {
        self.native_factory(None)
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn room_factory(&self, room: Arc<AtomicBool>) -> LiveFactory {
        self.native_factory(Some(room))
    }
    #[cfg(target_os = "ios")]
    fn native_factory(&self, room: Option<Arc<AtomicBool>>) -> LiveFactory {
        let orientation = self.orientation;
        self.factory_scoped_with(
            super::live_settings(),
            occupied(),
            move |origin| macos::ios_registration(origin, orientation),
            room,
        )
    }
    /// Private source route only. Normal iOS main and room selection stay
    /// gated; a prepared iOS original worker is required before any SDK work.
    #[cfg(target_os = "ios")]
    pub(crate) fn original_factory(&self) -> Factory {
        let orientation = self.orientation;
        self.original_scoped_with(
            occupied(),
            move |origin| macos::ios_registration(origin, orientation),
            None,
        )
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn room_original_factory(&self, room: Arc<AtomicBool>) -> Factory {
        let orientation = self.orientation;
        self.original_scoped_with(
            occupied(),
            move |origin| macos::ios_registration(origin, orientation),
            Some(room),
        )
    }
    pub(super) fn original_scoped_with<B: Registration>(
        &self,
        occupied: Arc<AtomicBool>,
        create: impl Fn(Instant) -> B + Send + Sync + 'static,
        room: Option<Arc<AtomicBool>>,
    ) -> Factory {
        let id = self.id.clone();
        let mut ticket = self.ticket.clone();
        ticket.room = room;
        let create = Arc::new(create);
        let orientation = self.orientation;
        Arc::new(move |plan, settings, frames| {
            ticket.check().map_err(|_| super::Error::Unavailable)?;
            orientation.validate(settings)?;
            frames.validate_ios_camera_binding(&plan, settings)?;
            frames.validate_ios_camera_orientation(orientation)?;
            let origin = plan.origin();
            let ticket = ticket.clone();
            let create = create.clone();
            macos::spawn_original_with(
                id.to_string(),
                plan,
                settings,
                frames,
                occupied.clone(),
                move || Guarded {
                    inner: create(origin),
                    ticket,
                },
            )
        })
    }
    fn factory_with<B: Registration>(
        &self,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        create: impl Fn(Instant) -> B + Send + Sync + 'static,
    ) -> LiveFactory {
        self.factory_scoped_with(settings, occupied, create, None)
    }
    pub(super) fn factory_scoped_with<B: Registration>(
        &self,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        create: impl Fn(Instant) -> B + Send + Sync + 'static,
        room: Option<Arc<AtomicBool>>,
    ) -> LiveFactory {
        let id = self.id.clone();
        let mut ticket = self.ticket.clone();
        ticket.room = room;
        let create = Arc::new(create);
        let settings = self.orientation.output(settings);
        let orientation = self.orientation;
        Arc::new(move |origin| {
            ticket.check().map_err(|_| super::Error::Unavailable)?;
            orientation.validate(settings)?;
            let ticket = ticket.clone();
            let create = create.clone();
            macos::spawn_live_with(
                id.to_string(),
                origin,
                settings,
                occupied.clone(),
                move || Guarded {
                    inner: create(origin),
                    ticket,
                },
            )
        })
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.revoke();
    }
}

struct Guarded<B> {
    inner: B,
    ticket: Ticket,
}
impl<B: Registration> Registration for Guarded<B> {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        self.ticket.check()?;
        self.inner
            .prepare(id, layout, callback.with_admission(self.ticket.admission()))?;
        self.ticket.check()
    }
    fn check(&mut self) -> Result<()> {
        self.ticket.check()?;
        self.inner.check()?;
        self.ticket.check()
    }
    fn start(&mut self) -> Result<()> {
        self.ticket.check()?;
        self.inner.start()?;
        self.ticket.check()
    }
    // Revocation must still stop/drain the exact old registration.
    fn stop(&mut self) -> Result<()> {
        self.inner.stop()
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.inner.detach_and_drain()
    }
}

#[derive(Clone, Copy)]
pub(super) struct SessionState {
    pub shared_audio: bool,
    pub automatic_audio: bool,
    pub input_priority: bool,
    pub interrupted: bool,
}
pub(super) trait Session {
    fn automatic_audio(&self, enabled: bool);
    fn shared_audio(&self, enabled: bool);
    fn input_priority(&self) -> Result<()>;
    fn state(&self) -> SessionState;
}
pub(super) fn check_session(session: &impl Session) -> Result<()> {
    let state = session.state();
    if state.shared_audio && !state.automatic_audio && state.input_priority && !state.interrupted {
        Ok(())
    } else {
        Err(Error::Changed)
    }
}
pub(super) fn configure_session(session: &impl Session) -> Result<()> {
    // No private audio session and no implicit category/route/mic changes.
    session.automatic_audio(false);
    session.shared_audio(true);
    session.input_priority()?;
    check_session(session)
}

#[cfg(test)]
mod automatic_tests;
#[cfg(test)]
#[path = "ios/original_tests.rs"]
mod original_tests;
#[cfg(test)]
mod portrait_tests;
#[cfg(test)]
mod tests;
