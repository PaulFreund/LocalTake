//! Volatile explicit Mac input and one room. No native work while selecting.
use super::super::{Capture, Error, Result, Settings, Source, State};
use crate::media_recorder::{DeviceEndpoint, Spec};
use localtake_native_core::Lifecycle;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::watch;

pub(crate) type Builder = Arc<
    dyn Fn(String, Settings, Capture, Admission) -> Result<(Source, watch::Receiver<State>)>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub(crate) struct Admission {
    selected: Arc<AtomicBool>,
    catalog: Arc<AtomicBool>,
    owner: Arc<AtomicBool>,
    room: Option<Arc<AtomicBool>>,
    lifecycle: Lifecycle,
    generation: u64,
}
impl Admission {
    pub(crate) fn check(&self) -> Result<()> {
        if self.selected.load(Ordering::Acquire)
            && self.catalog.load(Ordering::Acquire)
            && self.owner.load(Ordering::Acquire)
            && self.room.as_ref().is_none_or(|r| r.load(Ordering::Acquire))
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
        {
            Ok(())
        } else {
            Err(Error::State)
        }
    }
    pub(crate) fn revoke(&self) {
        self.selected.store(false, Ordering::Release);
    }
}
// No Debug/Serialize: UID, inventory and room identities stay in memory.
pub(crate) struct Input {
    id: String,
    settings: Settings,
    admission: Admission,
    builder: Builder,
    used: bool,
    room_openings: Option<Arc<AtomicBool>>,
}
impl Input {
    pub(crate) fn new(
        id: String,
        settings: Settings,
        lifecycle: Lifecycle,
        catalog: Arc<AtomicBool>,
        owner: Arc<AtomicBool>,
        builder: Builder,
    ) -> Result<Self> {
        if id.is_empty() || id.contains('\0') || id.encode_utf16().count() > 4096 {
            return Err(Error::Input);
        }
        settings.validate()?;
        let admission = Admission {
            selected: Arc::new(AtomicBool::new(true)),
            catalog,
            owner,
            room: None,
            generation: lifecycle.interruption_count(),
            lifecycle,
        };
        admission.check()?;
        Ok(Self {
            id,
            settings,
            admission,
            builder,
            used: false,
            room_openings: None,
        })
    }
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
    pub(crate) fn ready(&self) -> bool {
        !self.used && self.admission.check().is_ok()
    }
    pub(crate) fn revoke(&self) {
        self.admission.revoke();
    }
    pub(crate) fn unbound_spec(&self) -> Spec {
        Spec::Audio {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: Arc::new(|_| Err(Error::State)),
            live_source: Some(Arc::new(|_| Err(Error::State))),
            label: String::new(),
        }
    }
    /// Lobby level check before a room: local only, follows this choice but
    /// neither uses up its room binding nor revokes it on a failure.
    pub(crate) fn preview_live(&self) -> crate::audio_source::LiveFactory {
        let mut admission = self.admission.clone();
        admission.room = Some(self.admission.selected.clone());
        admission.selected = Arc::new(AtomicBool::new(true));
        let (id, settings, builder) = (self.id.clone(), self.settings, self.builder.clone());
        Arc::new(move |origin| {
            admission.check()?;
            let result = builder(id.clone(), settings, Capture::Live(origin), admission.clone())?;
            admission.check()?;
            Ok(result)
        })
    }
    pub(crate) fn bind(&mut self) -> Room {
        let current = self.ready();
        let allowed = Arc::new(AtomicBool::new(current));
        self.used = true;
        let mut admission = self.admission.clone();
        admission.room = Some(allowed.clone());
        Room {
            id: self.id.clone(),
            settings: self.settings,
            admission,
            builder: self.builder.clone(),
            allowed,
            openings: Arc::new(AtomicBool::new(current)),
        }
    }
    pub(crate) fn bind_for_room(&mut self) -> Arc<Room> {
        let room = self.bind();
        self.room_openings = Some(room.openings.clone());
        Arc::new(room)
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        match &self.room_openings {
            // The recorder still owns any active capture on this admission.
            Some(openings) => openings.store(false, Ordering::Release),
            None => self.revoke(),
        }
    }
}
pub(crate) struct Room {
    id: String,
    settings: Settings,
    admission: Admission,
    builder: Builder,
    allowed: Arc<AtomicBool>,
    openings: Arc<AtomicBool>,
}
impl Room {
    pub(crate) fn revoke(&self) {
        self.openings.store(false, Ordering::Release);
        self.allowed.store(false, Ordering::Release);
        self.admission.revoke();
    }
    pub(crate) fn scoped_spec(self: &Arc<Self>) -> Spec {
        self.spec_with_endpoint(Some(DeviceEndpoint::scoped(&self.id, self.clone())))
    }
    #[cfg(test)]
    pub(crate) fn spec(&self) -> Spec {
        self.spec_with_endpoint(None)
    }
    fn spec_with_endpoint(&self, device_id: Option<DeviceEndpoint>) -> Spec {
        let (id, settings, admission, builder) = (
            self.id.clone(),
            self.settings,
            self.admission.clone(),
            self.builder.clone(),
        );
        let (live_id, live_admission, live_builder) =
            (id.clone(), admission.clone(), builder.clone());
        let mut opening = self.admission.clone();
        opening.room = Some(self.openings.clone());
        let live_opening = opening.clone();
        Spec::Audio {
            device_id,
            source: Arc::new(move |plan| {
                opening.check()?;
                let result = builder(
                    id.clone(),
                    settings,
                    Capture::Recording(plan),
                    admission.clone(),
                )?;
                opening.check()?;
                Ok(result)
            }),
            live_source: Some(Arc::new(move |origin| {
                live_opening.check()?;
                let result = live_builder(
                    live_id.clone(),
                    settings,
                    Capture::Live(origin),
                    live_admission.clone(),
                )?;
                live_opening.check()?;
                Ok(result)
            })),
            label: String::new(),
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.revoke();
    }
}

/// Keep all native cleanup unconditional after admission has ended.
pub(super) struct Guarded<R> {
    pub(super) inner: R,
    pub(super) admission: Admission,
}
impl<R: super::queue::Registration> super::queue::Registration for Guarded<R> {
    fn preflight(&self) -> Result<()> {
        self.admission.check()?;
        let result = self.inner.preflight();
        if result.is_err() {
            self.admission.revoke();
        }
        result?;
        self.admission.check()
    }
    fn authorized(&self) -> bool {
        let allowed = self.admission.check().is_ok() && self.inner.authorized();
        if !allowed {
            self.admission.revoke();
        }
        allowed
    }
    fn check_route(&self) -> Result<()> {
        self.admission.check()?;
        let result = self.inner.check_route();
        if result.is_err() {
            self.admission.revoke();
        }
        result?;
        self.admission.check()
    }
    fn check_event(&self) -> Result<()> {
        self.admission.check()?;
        let result = self.inner.check_event();
        if result.is_err() {
            self.admission.revoke();
        }
        result?;
        self.admission.check()
    }
    fn start(&mut self) -> Result<()> {
        self.admission.check()?;
        self.inner.start()?;
        self.admission.check()
    }
    fn drain_callbacks(&self) {
        self.inner.drain_callbacks();
    }
    fn stop(&mut self) -> Result<()> {
        self.inner.stop()
    }
    fn dispose(&mut self) -> Result<()> {
        self.inner.dispose()
    }
}
#[cfg(target_os = "macos")]
pub(crate) fn native_builder() -> Builder {
    Arc::new(|id, settings, capture, admission| match capture {
        Capture::Recording(plan) => super::native::spawn(plan, id, settings, admission),
        Capture::Live(origin) => super::native::spawn_live(origin, id, settings, admission),
    })
}
#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
