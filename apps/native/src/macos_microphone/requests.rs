//! One explicit permission request and at most one queued UI update. Copied
//! native blocks retain only this Arc state; dropping the UI owner retires it,
//! without pretending to cancel or join an OS-owned permission dialog.
use super::{Media, Snapshot};
use std::sync::{Arc, Mutex, MutexGuard};
mod broker;
use broker::{Broker, Ticket};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    Queued,
}
#[derive(Default)]
struct State {
    closed: bool,
    generation: u64,
    phase: Phase,
    dispatch_failed: bool,
    ticket: Option<Ticket>,
}
struct Shared(Mutex<State>, Arc<Broker>);
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.0.lock() {
            Ok(state) => state,
            Err(error) => {
                let mut state = error.into_inner();
                state.closed = true;
                state.phase = Phase::Idle;
                state
            }
        }
    }
    fn retire(&self) {
        let mut state = self.lock();
        state.closed = true;
        state.phase = Phase::Idle;
    }
    fn failed(&self, generation: u64) {
        let mut state = self.lock();
        if !state.closed && state.generation == generation && state.phase != Phase::Idle {
            state.phase = Phase::Idle;
            state.dispatch_failed = true;
        }
    }
    fn status(&self) -> Status {
        let state = self.lock();
        let mut status = Status {
            closed: state.closed,
            pending: state.phase != Phase::Idle,
            dispatch_failed: state.dispatch_failed,
            media: state.ticket.map(|ticket| ticket.media),
            process_media: None,
            process_closed: false,
        };
        drop(state);
        (status.process_media, status.process_closed) = self.1.status();
        status
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Status {
    pub closed: bool,
    pub pending: bool,
    pub dispatch_failed: bool,
    pub media: Option<Media>,
    pub process_media: Option<Media>,
    pub process_closed: bool,
}
pub(super) struct Owner {
    shared: Arc<Shared>,
}
impl Default for Owner {
    fn default() -> Self {
        Self::with_broker(Broker::process())
    }
}
impl Owner {
    fn with_broker(broker: Arc<Broker>) -> Self {
        Self {
            shared: Arc::new(Shared(Mutex::new(State::default()), broker)),
        }
    }
    pub(super) fn begin(&self, media: Media, snapshot: Snapshot) -> Option<Callback> {
        if snapshot.media != media || !snapshot.requestable() {
            return None;
        }
        let mut state = self.shared.lock();
        if state.closed || state.phase != Phase::Idle {
            return None;
        }
        let Some(generation) = state.generation.checked_add(1) else {
            state.closed = true;
            return None;
        };
        let ticket = self.shared.1.begin(media)?;
        state.generation = generation;
        state.phase = Phase::Waiting;
        state.dispatch_failed = false;
        state.ticket = Some(ticket);
        Some(Callback {
            shared: self.shared.clone(),
            generation,
            ticket,
        })
    }
    pub(super) fn snapshot(
        &self,
        media: Media,
        read: impl FnOnce() -> Snapshot,
    ) -> Option<(Snapshot, Status)> {
        if self.shared.status().closed {
            return None;
        }
        let snapshot = read();
        let status = self.shared.status();
        (!status.closed && snapshot.media == media).then_some((snapshot, status))
    }
    pub(super) fn shutdown(&self) {
        self.shared.retire();
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Clone)]
pub(super) struct Callback {
    shared: Arc<Shared>,
    generation: u64,
    ticket: Ticket,
}
impl Callback {
    pub(super) fn current(&self) -> bool {
        let state = self.shared.lock();
        !state.closed && state.generation == self.generation && state.ticket == Some(self.ticket)
    }
    pub(super) fn reject(&self) {
        self.shared.failed(self.generation);
    }
    pub(super) fn not_started(&self) {
        self.shared.1.complete(self.ticket);
        self.reject();
    }
    pub(super) fn notify(&self, post: impl FnOnce(Update) -> Result<(), ()>) {
        // This method is called only by an actual native completion. Even a
        // retired UI must release that exact process ticket, never a later one.
        self.shared.1.complete(self.ticket);
        {
            let mut state = self.shared.lock();
            if state.closed
                || state.generation != self.generation
                || state.ticket != Some(self.ticket)
                || state.phase != Phase::Waiting
            {
                return;
            }
            state.phase = Phase::Queued;
        }
        let update = Update {
            shared: self.shared.clone(),
            generation: self.generation,
            ticket: self.ticket,
        };
        // No lock or UI object is held across the dispatcher. A Rust panic
        // cannot unwind out through an Objective-C block invocation.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| post(update)));
        if !matches!(result, Ok(Ok(()))) {
            self.reject();
        }
    }
}
pub(super) struct Update {
    shared: Arc<Shared>,
    generation: u64,
    ticket: Ticket,
}
impl Update {
    pub(super) fn apply(self, refresh: impl FnOnce()) -> bool {
        {
            let mut state = self.shared.lock();
            if state.closed
                || state.generation != self.generation
                || state.ticket != Some(self.ticket)
                || state.phase != Phase::Queued
            {
                return false;
            }
            state.phase = Phase::Idle;
            state.dispatch_failed = false;
        }
        // Only signal a fresh status/policy query on the UI thread. The native
        // completion's Boolean is deliberately not an authorization capability.
        if self.shared.status().closed {
            return false;
        }
        refresh();
        true
    }
}
#[cfg(test)]
mod tests;
