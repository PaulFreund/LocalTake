//! Unique existing worker join permission, with optional test-only absence of
//! process accounting. Native source/codec factories always supply Retirement.
use super::Retirement;
use crate::macos_screen::{Error, Result};
use std::thread::{self, Builder, JoinHandle};

pub(crate) struct Thread {
    handle: JoinHandle<Result<()>>,
    retirement: Option<Retirement>,
}
impl Thread {
    pub(crate) fn spawn(
        builder: Builder,
        retirement: Option<&Retirement>,
        body: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Self> {
        Self::start(retirement, move || builder.spawn(body))
    }
    fn start(
        retirement: Option<&Retirement>,
        create: impl FnOnce() -> std::io::Result<JoinHandle<Result<()>>>,
    ) -> Result<Self> {
        let retirement = retirement.cloned();
        if let Some(proof) = &retirement {
            let mut state = proof.0.0.lock().map_err(|_| Error::State)?;
            if state.closed {
                return Err(Error::State);
            }
            state.workers = state.workers.checked_add(1).ok_or(Error::Limit)?;
        }
        // No registry lock across OS creation, user factory/drop or the join.
        // A panic/unknown outcome deliberately keeps the reservation pending.
        match create() {
            Ok(handle) => Ok(Self { handle, retirement }),
            Err(_) => {
                Self::release(retirement);
                Err(Error::Worker)
            }
        }
    }
    fn release(retirement: Option<Retirement>) {
        if let Some(proof) = retirement {
            if let Ok(mut state) = proof.0.0.lock() {
                state.workers -= 1;
            }
        }
    }
    pub(crate) fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }
    pub(crate) fn join(self) -> thread::Result<Result<()>> {
        let result = self.handle.join();
        Self::release(self.retirement);
        result
    }
}
// No Drop release: dropping/detaching or retaining a lost job is not a join.
#[cfg(test)]
mod tests;
