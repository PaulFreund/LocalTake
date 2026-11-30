//! Observation of the existing picker/selection lease, including retained
//! filters queued to main. No SDK calls, owner collection, timeout or join.
use super::{Gate, Registry};
use std::sync::Arc;
pub(crate) mod joins;

#[derive(Clone)]
pub(crate) struct Retirement(Arc<Registry>);
impl Registry {
    pub(super) fn retirement(self: &Arc<Self>) -> Retirement {
        Retirement(self.clone())
    }
}
impl Retirement {
    /// Explicit whole-app close only. This process registry never reopens.
    pub(crate) fn close(&self) {
        if let Ok(mut state) = self.0.0.lock() {
            state.closed = true;
        }
    }
    pub(crate) fn retired(&self) -> bool {
        self.0
            .0
            .lock()
            .is_ok_and(|state| state.closed && state.active.is_none() && state.deliveries == 0)
    }
    pub(crate) fn workers_joined(&self) -> bool {
        self.0
            .0
            .lock()
            .is_ok_and(|state| state.closed && state.workers == 0)
    }
}
// This is deliberately not an automatic Drop decrement: a discarded queued
// closure still contains an unreleased raw SDK retain. Losing delivery proof
// must keep retirement unconfirmed, even if the request lease is gone.
pub(super) struct Delivery(Arc<Registry>);
impl Delivery {
    /// The body and all its local/captured payload drops finish before the
    /// count is released. Unwinding or an unserved callback keeps it pending.
    pub(super) fn run(self, body: impl FnOnce()) {
        body();
        if let Ok(mut state) = self.0.0.lock() {
            state.deliveries -= 1;
        }
    }
}
impl<T> Gate<T> {
    pub(super) fn delivery(&self, picker: usize, has_stream: bool) -> Option<Delivery> {
        let mut state = self.registry.0.lock().ok()?;
        if state.closed {
            return None;
        }
        let next = state.deliveries.checked_add(1)?;
        // Reserve and seal use the same lock. close cannot observe no pending
        // delivery in the gap between a successful claim and an SDK retain.
        if !self.claim(picker, has_stream) {
            return None;
        }
        state.deliveries = next;
        Some(Delivery(self.registry.clone()))
    }
}
#[cfg(test)]
mod tests;
