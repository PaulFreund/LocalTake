//! One output ticket for one Core room opening. The port keeps its identity
//! when an explicit input change retires and replaces the iOS audio session.
use super::*;
use crate::{
    ios_audio::scope::{OutputChoice, Room},
    playback,
};
use localtake_native_core::playback as port;
use std::sync::OnceLock;

const INPUT: &str = "Für iOS-Audio vor dem Raumöffnen den Mikrofoneingang ausdrücklich freigeben.";
const PENDING: &str = "iOS-Raumfreigabe noch nicht gebunden. Ausgabe bewusst erneut einschalten.";
const STALE: &str = "iOS-Quellenwahl gehört zu einer anderen Raumöffnung.";
const CLOSED: &str = "iOS-Ausgabeauftrag bereits beendet.";
const CHANGING: &str = "iOS-Audiofreigabe wird gewechselt.";
struct Route {
    backend: playback::Backend,
    allowed: playback::Admission,
}
pub(super) struct Grant {
    audio: OnceLock<port::Audio>,
    route: Mutex<playback::Result<Route>>,
    finished: watch::Sender<Option<bool>>,
    output_only: AtomicBool,
    changed: Arc<tokio::sync::Notify>,
}
impl Grant {
    fn new(changed: Arc<tokio::sync::Notify>) -> Arc<Self> {
        Arc::new(Self {
            audio: OnceLock::new(),
            route: Mutex::new(Err(PENDING)),
            finished: watch::channel(None).0,
            output_only: AtomicBool::new(false),
            changed,
        })
    }
    fn closed(&self) -> bool {
        self.audio.get().is_some_and(|audio| audio.state().closed)
    }
    fn reject(&self, error: &'static str) {
        *self.route.lock().unwrap() = Err(error);
        self.changed.notify_one();
    }
    fn pause(&self, error: &'static str) -> bool {
        let previous = std::mem::replace(&mut *self.route.lock().unwrap(), Err(error));
        if let Some(audio) = self.audio.get() {
            audio.set_enabled(false);
        }
        self.changed.notify_one();
        previous.is_ok() && !self.closed()
    }
    fn bind(&self, room: &Room, provider: playback::Backend, output_only: bool) {
        if self.closed() {
            return;
        }
        if output_only {
            self.output_only.store(true, Ordering::Release);
        }
        *self.route.lock().unwrap() = Ok(Route {
            backend: room.playback_backend(provider),
            allowed: room.playback_admission(),
        });
        self.changed.notify_one();
    }
    fn resolve(&self) -> playback::Result<playback::Backend> {
        if self.closed() {
            return Err(CLOSED);
        }
        self.route
            .lock()
            .unwrap()
            .as_ref()
            .map(|route| route.backend.clone())
            .map_err(|e| *e)
    }
    fn allowed(&self) -> bool {
        let allowed = self
            .route
            .lock()
            .unwrap()
            .as_ref()
            .ok()
            .map(|route| route.allowed.clone());
        allowed.is_some_and(|allowed| allowed())
    }
    pub(super) fn needs_end(&self) -> bool {
        self.output_only.load(Ordering::Acquire)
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
    choice: Option<OutputChoice>,
    grant: Arc<Grant>,
    provider: playback::Backend,
    listen: bool,
}
pub(super) struct Bound {
    grant: Arc<Grant>,
    provider: playback::Backend,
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
        if choice.is_none() && (input.is_some() || listen) {
            grant.reject(INPUT);
            return;
        }
        self.ios_playback = Some(Opening {
            choice,
            grant,
            provider,
            listen,
        });
    }
    pub(super) fn bind_ios_playback(&mut self, rooms: &[Arc<Room>]) -> Option<Arc<Grant>> {
        let Some(opening) = self.ios_playback.take() else {
            return None;
        };
        if opening.grant.closed() {
            opening.grant.reject(CLOSED);
            return None;
        }
        if let Some(choice) = &opening.choice {
            let Some(room) = rooms
                .iter()
                .map(Arc::as_ref)
                .chain(self.active_ios_output.as_ref())
                .find(|room| room.accepts_output(choice))
            else {
                opening.grant.reject(STALE);
                return None;
            };
            opening
                .grant
                .bind(room, opening.provider.clone(), opening.listen);
        } else if rooms.is_empty() && self.active_ios_output.is_none() {
            // A room may start without audio. Only its later explicit choice
            // can bind this same port, which remains muted until enabled.
            opening.grant.reject(INPUT);
        } else {
            opening.grant.reject(STALE);
            return None;
        }
        self.active_ios_playback = Some(Bound {
            grant: opening.grant.clone(),
            provider: opening.provider,
        });
        Some(opening.grant)
    }
    pub(super) fn pause_ios_room_playback(&self) -> bool {
        self.active_ios_playback
            .as_ref()
            .is_some_and(|bound| bound.grant.pause(CHANGING))
    }
    pub(super) fn bind_changed_ios_playback(&self, room: &Room, output_only: bool) {
        if let Some(bound) = &self.active_ios_playback {
            bound.grant.bind(room, bound.provider.clone(), output_only);
        }
    }
    pub(super) fn revoke_ios_room_playback(&mut self) {
        if let Some(bound) = self.active_ios_playback.take() {
            bound.grant.pause(STALE);
        }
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
        let grant = Grant::new(controls.change_signal());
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
                let backend = ticket.resolve()?;
                backend(signal)
            }),
            Some(Arc::new(playback::End {
                allowed: Arc::new(move || admitted.allowed()),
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
