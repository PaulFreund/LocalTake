//! In-memory consent shared by explicit camera binders; no native operation.
use super::{Control, Error, Result};
use localtake_native_core::Lifecycle;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};
type Stop = Arc<dyn Fn() + Send + Sync>;
#[derive(Clone)]
pub(crate) struct Admission {
    selected: Arc<AtomicBool>,
    catalog: Arc<AtomicBool>,
    owner: Arc<AtomicBool>,
    room: Option<Arc<AtomicBool>>,
    lifecycle: Lifecycle,
    generation: u64,
    stops: Arc<Mutex<Vec<Weak<dyn Fn() + Send + Sync>>>>,
}
impl Admission {
    pub(crate) fn new(
        lifecycle: Lifecycle,
        catalog: Arc<AtomicBool>,
        owner: Arc<AtomicBool>,
    ) -> Self {
        Self {
            selected: Arc::new(AtomicBool::new(true)),
            catalog,
            owner,
            room: None,
            generation: lifecycle.interruption_count(),
            lifecycle,
            stops: Arc::new(Mutex::new(Vec::new())),
        }
    }
    pub(crate) fn for_room(&self, room: Arc<AtomicBool>) -> Self {
        let mut admission = self.clone();
        admission.room = Some(room);
        admission
    }
    /// Local lobby preview of an unbound choice: valid only while the choice
    /// is, but its own failure or stop never revokes the choice or a room.
    pub(crate) fn for_preview(&self) -> Self {
        let mut admission = self.clone();
        admission.room = Some(self.selected.clone());
        admission.selected = Arc::new(AtomicBool::new(true));
        admission.stops = Arc::new(Mutex::new(Vec::new()));
        admission
    }
    pub(crate) fn watch_source(&self, control: &Control) -> Stop {
        let stopping = control.clone();
        self.watch(Arc::new(move || stopping.stop()))
    }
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
            Err(Error::Unavailable)
        }
    }
    pub(crate) fn revoke(&self) {
        self.selected.store(false, Ordering::Release);
        let stops: Vec<_> = self
            .stops
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for stop in stops {
            stop();
        }
    }
    /// Retain the guard through the actual source/SDK join, including before Start.
    pub(crate) fn watch(&self, stop: Stop) -> Stop {
        {
            let mut stops = self.stops.lock().unwrap();
            stops.retain(|s| s.strong_count() != 0);
            stops.push(Arc::downgrade(&stop));
        }
        if self.check().is_err() {
            stop();
        }
        stop
    }
}
