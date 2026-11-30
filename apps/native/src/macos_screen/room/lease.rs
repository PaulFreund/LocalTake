//! Rust-only room lifetime for the existing Main Pump. No timer/SDK owner.
use super::{Error, Result};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::watch;

struct State {
    busy: bool,
    admissions: usize,
    closing: bool,
    first_error: Option<Error>,
    shutdown: Option<watch::Receiver<bool>>,
}
struct Shared {
    origin: Instant,
    state: Mutex<State>,
    closed: watch::Sender<Option<Result<()>>>,
}
impl Shared {
    fn closing(&self, state: &State) -> bool {
        state.closing
            || state
                .shutdown
                .as_ref()
                .is_some_and(|s| *s.borrow() || s.has_changed().is_err())
    }
    fn settle(&self, state: &State) {
        if self.closing(state) && !state.busy && state.admissions == 0 {
            self.closed.send_if_modified(|old| {
                if old.is_some() {
                    return false;
                }
                *old = Some(state.first_error.map_or(Ok(()), Err));
                true
            });
        }
    }
}
/// Closed certifies native children only. Original writers/archive and the
/// Main object itself have their own completion barriers.
#[derive(Clone)]
pub(crate) struct Lease(Arc<Shared>);
pub(crate) struct Admission(Lease);
impl Drop for Admission {
    fn drop(&mut self) {
        let mut state = self.0.0.state.lock().unwrap_or_else(|e| e.into_inner());
        state.admissions -= 1;
        self.0.0.settle(&state);
    }
}
impl Lease {
    pub(crate) fn new(origin: Instant, busy: bool) -> Self {
        let (closed, _) = watch::channel(None);
        Self(Arc::new(Shared {
            origin,
            state: Mutex::new(State {
                busy,
                admissions: 0,
                closing: false,
                first_error: None,
                shutdown: None,
            }),
            closed,
        }))
    }
    pub(crate) fn origin(&self) -> Instant {
        self.0.origin
    }
    pub(crate) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn admit(&self, origin: Instant) -> Result<Admission> {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        if origin != self.0.origin {
            return Err(Error::Time);
        }
        if self.0.closing(&state) {
            return Err(Error::State);
        }
        state.admissions = state.admissions.checked_add(1).ok_or(Error::Limit)?;
        Ok(Admission(self.clone()))
    }
    pub(crate) fn publish(&self, busy: bool, error: Option<Error>) {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        state.busy = busy;
        if let Some(error) = error {
            state.first_error.get_or_insert(error);
        }
        self.0.settle(&state);
    }
    pub(crate) fn follow_shutdown(&self, shutdown: watch::Receiver<bool>) {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.shutdown.is_none() {
            state.shutdown = Some(shutdown);
        }
        self.0.settle(&state);
    }
    pub(crate) fn request_close(&self) {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        state.closing = true;
        self.0.settle(&state);
    }
    pub(crate) fn closing(&self) -> bool {
        let state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        self.0.closing(&state)
    }
    pub(crate) fn closed(&self) -> bool {
        self.0.closed.borrow().is_some()
    }
    pub(crate) fn error(&self) -> Option<Error> {
        self.0
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .first_error
    }
    pub(crate) async fn close(&self) -> Result<()> {
        self.request_close();
        let mut closed = self.0.closed.subscribe();
        loop {
            if let Some(result) = *closed.borrow_and_update() {
                return result;
            }
            closed.changed().await.map_err(|_| Error::Worker)?;
        }
    }
}
