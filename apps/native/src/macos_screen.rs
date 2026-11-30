//! System-picker and stream ownership. Normal controls require explicit actions
//! and bind the existing private live/original ports to one current room.
use std::sync::{Arc, Mutex};

pub(crate) mod controller;
pub(crate) mod live;
pub(crate) mod pump;
mod retirement;
pub(crate) mod room;
pub(crate) use retirement::Retirement;
pub(crate) mod normal;
pub(crate) mod session;
pub(crate) mod source;
pub(crate) mod stream;
pub(crate) mod ui;

#[cfg(target_os = "macos")]
mod native;
#[cfg(target_os = "macos")]
pub(crate) use native::{Picker, Selection};
#[cfg(all(test, target_os = "macos"))]
mod protocol_test_sdk;
#[cfg(test)]
mod tests;

// Each native observer gets one stable guard for this process. SDK removal
// is not treated as a callback join. Guards never get rebound to another pick.
const MAX_GUARDS: usize = 64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Window,
    Display,
}
impl Kind {
    fn style(self) -> isize {
        match self {
            Self::Window => 1,
            Self::Display => 2,
        }
    }
    fn mode(self) -> usize {
        match self {
            Self::Window => 1,
            Self::Display => 1 << 4,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Unavailable,
    Busy,
    Limit,
    Loss,
    Interrupted,
    Cancelled,
    Changed,
    Thread,
    State,
    Platform,
    Format,
    Color,
    Alpha,
    Time,
    Clock(i32),
    Timeout,
    Worker,
    Codec(crate::video_encoder::Error),
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "Die macOS-Bildschirmauswahl ist nicht verfügbar.",
            Self::Busy => "Eine Bildschirmauswahl ist bereits aktiv.",
            Self::Limit => "Die Bildschirmauswahl kann nicht sicher erneut geöffnet werden.",
            Self::Loss => "Mac-Bildschirmbilder fehlen. Aufnahme als Teilbestand prüfen.",
            Self::Interrupted => {
                "Mac-Bildschirmquelle unterbrochen. Aufnahme als Teilbestand prüfen."
            }
            Self::Cancelled => "Bildschirmauswahl abgebrochen.",
            Self::Changed => "Das Ergebnis gehört nicht zur angefragten Bildschirmquelle.",
            Self::Thread => "Die Bildschirmauswahl benötigt die laufende Oberfläche.",
            Self::State => "Diese Bildschirmauswahl ist bereits beendet.",
            Self::Platform => "Die macOS-Bildschirmauswahl konnte nicht abgeschlossen werden.",
            Self::Format => "Das macOS-Bildschirmformat ist nicht bestätigt.",
            Self::Color => "Die sRGB-Farbe des macOS-Bildschirmbildes ist nicht bestätigt.",
            Self::Alpha => "Das macOS-Bildschirmbild enthält nicht deckende Pixel.",
            Self::Time => "Die macOS-Bildschirmzeit ist nicht bestätigt.",
            Self::Timeout => "Der macOS-Bildschirmstart wurde nicht rechtzeitig bestätigt.",
            Self::Worker => "Der macOS-Bildworker wurde nicht erfolgreich abgeschlossen.",
            Self::Codec(error) => return write!(f, "Live-Bildschirm: {error}"),
            Self::Clock(code) => {
                return write!(
                    f,
                    "Die macOS-Bildschirmuhr konnte nicht korreliert werden ({code})."
                );
            }
        })
    }
}
impl std::error::Error for Error {}
#[derive(Clone, Copy)]
struct Availability {
    major: u32,
    framework: bool,
    classes: bool,
    protocol: bool,
    selectors: bool,
    main_thread: bool,
}
impl Availability {
    fn check(self) -> Result<()> {
        if !self.main_thread {
            return Err(Error::Thread);
        }
        if self.major < 14 || !self.framework || !self.classes || !self.protocol || !self.selectors
        {
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}
#[derive(Default)]
struct Registry(Mutex<RegistryState>);
#[derive(Default)]
struct RegistryState {
    active: Option<u64>,
    next: u64,
    guards: usize,
    closed: bool,
    deliveries: usize,
    workers: usize,
}
impl Registry {
    fn begin<T>(
        self: &Arc<Self>,
        available: Availability,
        kind: Kind,
        picker: usize,
        externally_active: bool,
    ) -> Result<Pending<T>> {
        available.check()?;
        if picker == 0 {
            return Err(Error::Unavailable);
        }
        let mut state = self.0.lock().map_err(|_| Error::State)?;
        if state.closed {
            return Err(Error::State);
        }
        if state.active.is_some() || externally_active {
            return Err(Error::Busy);
        }
        if state.guards >= MAX_GUARDS {
            return Err(Error::Limit);
        }
        let id = state.next.checked_add(1).ok_or(Error::Limit)?;
        state.next = id;
        state.guards += 1;
        state.active = Some(id);
        Ok(Pending {
            registry: self.clone(),
            id,
            gate: Arc::new(Gate {
                registry: self.clone(),
                picker,
                kind,
                state: Mutex::new(State::Waiting),
            }),
        })
    }
}
enum State<T> {
    Waiting,
    Delivering,
    Ready(Result<T>),
    Consumed,
    Closed,
}
struct Gate<T> {
    registry: Arc<Registry>,
    picker: usize,
    kind: Kind,
    state: Mutex<State<T>>,
}
impl<T> Gate<T> {
    /// Claim before retaining/queueing an SDK payload. At most one queued
    /// selection can exist; foreign active-stream broadcasts consume nothing.
    fn claim(&self, picker: usize, has_stream: bool) -> bool {
        if picker != self.picker || has_stream {
            return false;
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(*state, State::Waiting) {
            return false;
        }
        *state = State::Delivering;
        true
    }
    fn complete(&self, value: Result<T>) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(*state, State::Delivering) {
            return false;
        }
        *state = State::Ready(value);
        true
    }
    fn fail(&self, error: Error) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*state, State::Waiting | State::Delivering) {
            *state = State::Ready(Err(error));
        }
    }
    fn take(&self) -> Result<Option<T>> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match &*state {
            State::Waiting | State::Delivering => Ok(None),
            State::Closed | State::Consumed => Err(Error::State),
            State::Ready(_) => {
                let State::Ready(value) = std::mem::replace(&mut *state, State::Consumed) else {
                    unreachable!()
                };
                value.map(Some)
            }
        }
    }
    fn close(&self) {
        // Drop owned payloads after unlocking, including user-defined drops.
        let previous = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *state, State::Closed)
        };
        drop(previous);
    }
    fn delivering(&self) -> bool {
        matches!(
            *self.state.lock().unwrap_or_else(|e| e.into_inner()),
            State::Delivering
        )
    }
}
struct Pending<T> {
    registry: Arc<Registry>,
    id: u64,
    gate: Arc<Gate<T>>,
}
impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        self.gate.close();
        let mut state = self.registry.0.lock().unwrap_or_else(|e| e.into_inner());
        if state.active == Some(self.id) {
            state.active = None;
        }
    }
}
