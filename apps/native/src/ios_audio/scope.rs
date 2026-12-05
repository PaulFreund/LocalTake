//! One explicit input, one room lifetime. Retained Spec/factory clones cannot
//! acquire a later room's consent. Construction and revocation are Rust-only.
use super::{bridge::Client, session};
use crate::{
    audio_source,
    media_recorder::{DeviceEndpoint, Spec},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[cfg(target_os = "ios")]
mod native;
#[cfg(target_os = "ios")]
pub(crate) use native::Native;
#[cfg(test)]
mod tests;

// No Debug/Serialize. The UID comes from Sources, not a second caller-supplied
// name, and is never included in room/recording labels.
pub(crate) struct Input {
    client: Client,
    selected: Arc<AtomicBool>,
    used: bool,
    room_openings: Option<Arc<AtomicBool>>,
}
// Opaque volatile identity of this exact explicit choice, never just its UID.
// Reselecting even the same UID must not validate an older opening's ticket.
pub(crate) struct OutputChoice(Arc<AtomicBool>);
/// Explicit receive-only choice. No input ID, Spec or Source factory is exposed.
pub(crate) struct Output {
    client: Client,
    selected: Arc<AtomicBool>,
    used: bool,
    room_allowed: Option<Arc<AtomicBool>>,
}
impl Output {
    pub(crate) fn new(client: Client) -> Result<Self, String> {
        if !client.input_id().is_empty() || !client.current() {
            return Err("Empfang erfordert einen eigenen Ausgabeauftrag ohne Eingang.".into());
        }
        Ok(Self {
            client,
            selected: Arc::new(AtomicBool::new(true)),
            used: false,
            room_allowed: None,
        })
    }
    pub(crate) fn selected(&self) -> bool {
        self.client.current()
            && self.selected.load(Ordering::Acquire)
            && (!self.used
                || self
                    .room_allowed
                    .as_ref()
                    .is_some_and(|v| v.load(Ordering::Acquire)))
    }
    pub(crate) fn output_choice(&self) -> Option<OutputChoice> {
        (!self.used && self.client.current() && self.selected.load(Ordering::Acquire))
            .then(|| OutputChoice(self.selected.clone()))
    }
    pub(crate) fn bind(&mut self) -> Room {
        let allowed = Arc::new(AtomicBool::new(
            !self.used && self.client.current() && self.selected.load(Ordering::Acquire),
        ));
        self.used = true;
        self.room_allowed = Some(allowed.clone());
        Room {
            client: self.client.clone(),
            selected: self.selected.clone(),
            openings: Arc::new(AtomicBool::new(allowed.load(Ordering::Acquire))),
            allowed,
        }
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        self.selected.store(false, Ordering::Release);
        self.client.revoke();
    }
}
impl Input {
    pub(crate) fn new(client: Client) -> Self {
        Self {
            client,
            selected: Arc::new(AtomicBool::new(true)),
            used: false,
            room_openings: None,
        }
    }
    pub(crate) fn input_id(&self) -> &str {
        self.client.input_id()
    }
    pub(crate) fn output_choice(&self) -> Option<OutputChoice> {
        (!self.used && self.selected.load(Ordering::Acquire))
            .then(|| OutputChoice(self.selected.clone()))
    }
    pub(crate) fn unbound_spec(&self) -> Spec {
        Spec::Audio {
            device_id: None,
            source: Arc::new(|_| Err(audio_source::Error::Session(session::Error::Interrupted))),
            live_source: Some(Arc::new(|_| {
                Err(audio_source::Error::Session(session::Error::Interrupted))
            })),
            label: String::new(),
        }
    }
    pub(crate) fn bind(&mut self) -> Room {
        let allowed = Arc::new(AtomicBool::new(
            !self.used && self.selected.load(Ordering::Acquire),
        ));
        self.used = true;
        Room {
            client: self.client.clone(),
            selected: self.selected.clone(),
            openings: Arc::new(AtomicBool::new(allowed.load(Ordering::Acquire))),
            allowed,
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
        if let Some(openings) = &self.room_openings {
            // The recorder must place the cutoff before stopping a running
            // source. Close new admissions while it joins the current one.
            openings.store(false, Ordering::Release);
        } else {
            self.selected.store(false, Ordering::Release);
            self.client.revoke();
        }
    }
}
pub(crate) struct Room {
    client: Client,
    selected: Arc<AtomicBool>,
    allowed: Arc<AtomicBool>,
    openings: Arc<AtomicBool>,
}
#[derive(Clone)]
struct Permit {
    selected: Arc<AtomicBool>,
    allowed: Arc<AtomicBool>,
}
impl Permit {
    fn check(&self) -> audio_source::Result<()> {
        if self.selected.load(Ordering::Acquire) && self.allowed.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(audio_source::Error::Session(session::Error::Interrupted))
        }
    }
}
impl Room {
    pub(crate) fn revoke(&self) {
        self.openings.store(false, Ordering::Release);
        self.allowed.store(false, Ordering::Release);
        self.client.revoke();
    }
    pub(crate) fn scoped_spec(self: &Arc<Self>) -> Spec {
        self.spec_with_endpoint(Some(DeviceEndpoint::scoped(
            self.client.input_id(),
            self.clone(),
        )))
    }
    pub(crate) fn accepts_output(&self, choice: &OutputChoice) -> bool {
        Arc::ptr_eq(&self.selected, &choice.0)
            && self.selected.load(Ordering::Acquire)
            && self.allowed.load(Ordering::Acquire)
    }
    /// Produces an initially muted playback port for this one explicit room.
    /// Retained factory copies cannot regain consent after Room/Input drop.
    pub(crate) fn playback_factory(
        &self,
        controls: crate::playback::Controls,
        provider: crate::playback::Backend,
    ) -> localtake_native_core::playback::Factory {
        crate::playback::factory_with(controls, self.playback_backend(provider))
    }
    pub(crate) fn playback_backend(
        &self,
        provider: crate::playback::Backend,
    ) -> crate::playback::Backend {
        let allowed = self.playback_admission();
        let backend = self.client.output_backend(provider);
        Arc::new(move |signal| {
            if !allowed() {
                return Err("iOS-Raumfreigabe für Ausgabe beendet.");
            }
            let output = backend(signal)?;
            if !allowed() {
                return Err("iOS-Raumfreigabe für Ausgabe beendet.");
            }
            Ok(output)
        })
    }
    /// Same immutable room/lifecycle admission for UI and backend. No SDK work.
    pub(crate) fn playback_admission(&self) -> crate::playback::Admission {
        let permit = Permit {
            selected: self.selected.clone(),
            allowed: self.allowed.clone(),
        };
        let client = self.client.clone();
        Arc::new(move || permit.check().is_ok() && client.current())
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn native_playback_factory(
        &self,
        controls: crate::playback::Controls,
    ) -> localtake_native_core::playback::Factory {
        self.playback_factory(controls, crate::playback::ios_backend())
    }
    #[cfg(test)]
    pub(crate) fn spec(&self) -> Spec {
        self.spec_with_endpoint(None)
    }
    fn spec_with_endpoint(&self, device_id: Option<DeviceEndpoint>) -> Spec {
        let permit = Permit {
            selected: self.selected.clone(),
            allowed: self.allowed.clone(),
        };
        let live_permit = permit.clone();
        let live = self.client.live_factory();
        let original = self.client.factory();
        let (live_openings, original_openings) = (self.openings.clone(), self.openings.clone());
        Spec::Audio {
            device_id,
            live_source: Some(Arc::new(move |origin| {
                live_permit.check()?;
                check_openings(&live_openings)?;
                let result = live(origin)?;
                // A losing race drops/joins Source on this factory caller.
                live_permit.check()?;
                check_openings(&live_openings)?;
                Ok(result)
            })),
            source: Arc::new(move |plan| {
                permit.check()?;
                check_openings(&original_openings)?;
                let result = original(plan)?;
                permit.check()?;
                check_openings(&original_openings)?;
                Ok(result)
            }),
            label: String::new(),
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.revoke();
    }
}
fn check_openings(openings: &AtomicBool) -> audio_source::Result<()> {
    if openings.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err(audio_source::Error::Session(session::Error::Interrupted))
    }
}
