//! One immutable output ticket for one Core room opening. Core constructs its
//! muted playback Port before recorder::factory freezes the same selection.
//! No native operation, worker join or Output drop occurs under choice mutex.
use super::*;
use crate::{
    ios_audio::scope::{OutputChoice, Room},
    playback,
};
use localtake_native_core::playback as port;
use std::sync::OnceLock;

const INPUT: &str = "Für iOS-Audio vor dem Raumöffnen den Mikrofoneingang ausdrücklich freigeben.";
const PENDING: &str = "iOS-Raumfreigabe noch nicht gebunden. Ausgabe bewusst erneut einschalten.";
const STALE: &str = "iOS-Quellenwahl geändert. Raum trennen und den Eingang erneut freigeben.";
const CLOSED: &str = "iOS-Ausgabeauftrag bereits beendet.";
pub(super) struct Grant {
    audio: OnceLock<port::Audio>,
    backend: OnceLock<playback::Result<playback::Backend>>,
    finished: watch::Sender<Option<bool>>,
    allowed: OnceLock<playback::Admission>,
}
impl Grant {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            audio: OnceLock::new(),
            backend: OnceLock::new(),
            finished: watch::channel(None).0,
            allowed: OnceLock::new(),
        })
    }
    fn closed(&self) -> bool {
        self.audio.get().is_some_and(|audio| audio.state().closed)
    }
    fn reject(&self, error: &'static str) {
        let _ = self.backend.set(Err(error));
    }
    fn resolve(&self) -> playback::Result<playback::Backend> {
        if self.closed() {
            return Err(CLOSED);
        }
        self.backend.get().cloned().unwrap_or(Err(PENDING))
    }
    pub(super) fn ended(&self) -> bool {
        *self.finished.borrow() == Some(true)
    }
    pub(super) async fn wait_ended(&self) {
        // A failed actual join/Dispose is permanent, never a release receipt.
        let mut finished = self.finished.subscribe();
        let _ = finished.wait_for(|state| *state == Some(true)).await;
    }
}
pub(super) struct Opening {
    choice: OutputChoice,
    grant: Arc<Grant>,
    provider: playback::Backend,
    listen: bool,
}
impl Choices {
    pub(crate) fn set_ios_output(
        &mut self,
        output: Option<crate::ios_audio::scope::Output>,
    ) -> Result<(), String> {
        self.editable()?;
        if output.is_some() && (self.has_microphone() || self.ios_output.is_some()) {
            return Err("Zuerst die bisherige Audiofreigabe ausdrücklich zurücknehmen.".into());
        }
        self.cancel_ios_playback();
        self.ios_output = output;
        Ok(())
    }
    pub(crate) fn has_ios_output(&self) -> bool {
        self.ios_output.is_some()
    }
    pub(crate) fn ios_output_selected(&self) -> bool {
        self.ios_output
            .as_ref()
            .is_some_and(|output| output.selected())
    }
    fn reserve_ios_playback(&mut self, grant: Arc<Grant>, provider: playback::Backend) {
        if self.locked {
            grant.reject(STALE);
            return;
        }
        if let Some(old) = self.ios_playback.take() {
            if !old.grant.closed() {
                self.ios_playback = Some(old);
                grant.reject("iOS-Ausgabeauftrag für diese Raumöffnung bereits vorhanden.");
                return;
            }
            old.grant.reject(CLOSED);
        }
        let mut inputs = self
            .entries
            .iter()
            .filter_map(|entry| entry.ios_input.as_ref());
        let input = inputs.next();
        if inputs.next().is_some() || (input.is_some() && self.ios_output.is_some()) {
            grant.reject(INPUT);
            return;
        }
        let listen = self.ios_output.is_some();
        let choice = if let Some(output) = &self.ios_output {
            output.output_choice()
        } else {
            input.and_then(|input| input.output_choice())
        };
        match choice {
            Some(choice) => {
                self.ios_playback = Some(Opening {
                    choice,
                    grant,
                    provider,
                    listen,
                })
            }
            None => grant.reject(INPUT),
        }
    }
    pub(super) fn bind_ios_playback(
        &mut self,
        rooms: &[Room],
        output: Option<&Room>,
    ) -> Option<Arc<Grant>> {
        let Some(opening) = self.ios_playback.take() else {
            return None;
        };
        if opening.grant.closed() {
            opening.grant.reject(CLOSED);
            return None;
        }
        let Some(room) = rooms
            .iter()
            .chain(output)
            .find(|room| room.accepts_output(&opening.choice))
        else {
            opening.grant.reject(STALE);
            return None;
        };
        // Pure Rust closure construction only; provider is invoked later on the
        // already owned playback worker, outside every selection lock.
        let backend = room.playback_backend(opening.provider);
        let _ = opening.grant.backend.set(Ok(backend));
        let _ = opening.grant.allowed.set(room.playback_admission());
        opening.listen.then_some(opening.grant)
    }
    pub(super) fn cancel_ios_playback(&mut self) {
        if let Some(opening) = self.ios_playback.take() {
            opening.grant.reject(STALE);
        }
    }
}
pub(crate) fn factory(
    selection: Selection,
    controls: playback::Controls,
    provider: playback::Backend,
) -> port::Factory {
    Arc::new(move || {
        let grant = Grant::new();
        selection
            .lock()
            .unwrap()
            .reserve_ios_playback(grant.clone(), provider.clone());
        let ticket = grant.clone();
        let ended = grant.clone();
        let admitted = grant.clone();
        let port = playback::factory_with_end(
            controls.clone(),
            Arc::new(move |signal| {
                // Resolved once per opening, never look up a later room's consent.
                let backend = ticket.resolve()?;
                backend(signal)
            }),
            Some(Arc::new(playback::End {
                allowed: Arc::new(move || admitted.allowed.get().is_some_and(|allowed| allowed())),
                report: Arc::new(move |joined| {
                    ended.finished.send_replace(Some(joined));
                }),
            })),
        )();
        let _ = grant.audio.set(port.audio.clone());
        port
    })
}
#[cfg(test)]
#[path = "ios_playback_tests.rs"]
mod tests;
