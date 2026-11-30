//! Strict admission and SDK/copy-port retirement for a future original source.
//! No native capture constructor, recorder or acquisition clock is activated.
//! Raw SDK+port completion remains separate from the joint consumer owner.
use super::frames::ordered::Port;
#[cfg(test)]
use super::frames::{Meta, pixels::Pixel};
use super::{Backend, Callbacks, Consent, Error, Owner, Permit, Phase, Result, Shared, Wake};
use std::sync::{Arc, TryLockError, atomic::AtomicBool};

pub(super) mod archive;
#[cfg(test)]
mod bgra_tests;
#[cfg(test)]
mod clock_binding_tests;
#[cfg(test)]
mod encode_tests;
pub(super) mod input;
pub(super) mod owner;
#[cfg(test)]
mod packet_tests;
pub(super) mod picture;
pub(super) mod scope;
pub(super) mod segments;
pub(super) mod take;
pub(super) mod worker;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CopyState {
    Empty,
    Started,
    Done,
}

impl Shared {
    pub(super) fn close_life(&self, error: Option<Error>) {
        let mut life = self.lock();
        if let Some(port) = &self.ordered {
            port.set_video_admission(false);
        }
        life.close(error);
    }
    pub(super) fn ordered_check(&self) {
        let Some(port) = &self.ordered else { return };
        let fault = {
            let life = self.lock();
            if life.ended {
                return;
            }
            life.fault
        };
        if let Some(error) = fault {
            if error == Error::Loss {
                port.reported_loss();
            } else {
                port.abort(error);
            }
        }
        if let Some(error) = port.failure() {
            self.lock().close(Some(error));
        }
    }
}
impl Callbacks {
    pub(super) fn sample_ordered(
        &self,
        kind: isize,
        failed: bool,
        video: impl FnOnce() -> Result<()>,
    ) -> bool {
        let port = self.0.ordered.as_ref().unwrap();
        if failed {
            self.0.close(Some(Error::Platform));
            return false;
        }
        match kind {
            1 | 2 => return false,
            0 => {}
            _ => {
                self.0.close(Some(Error::Sample));
                return false;
            }
        }
        if self.0.room_is_closing() {
            self.0.close(None);
            return false;
        }
        if let Err(error) = self.0.consent.check() {
            self.0.close(Some(error));
            return false;
        }
        if !port.video_admission() || !port.accepting() {
            return false;
        }
        {
            let mut life = match self.0.life.try_lock() {
                Ok(life) => life,
                Err(TryLockError::WouldBlock) => {
                    if port.video_admission() {
                        port.reported_loss();
                        (self.0.wake)();
                    }
                    return false;
                }
                Err(TryLockError::Poisoned(poisoned)) => {
                    poisoned.into_inner().close(Some(Error::State));
                    self.0.ordered_check();
                    (self.0.wake)();
                    return false;
                }
            };
            if life.phase() != Phase::Running {
                return false;
            }
            if life.inflight != 0 {
                life.close(Some(Error::Loss));
                drop(life);
                port.reported_loss();
                (self.0.wake)();
                return false;
            }
            life.inflight = 1;
            life.original_copy = CopyState::Empty;
        }
        struct Flight(Arc<Shared>);
        impl Drop for Flight {
            fn drop(&mut self) {
                self.0.lock().inflight -= 1;
                (self.0.wake)();
            }
        }
        let _flight = Flight(self.0.clone());
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(video)) {
            Ok(Ok(())) => {
                self.0.ordered_check();
                let copied = self.0.lock().original_copy == CopyState::Done;
                if !copied {
                    self.0.close(Some(Error::Loss));
                }
            }
            Ok(Err(error)) => self.0.close(Some(error)),
            Err(_) => self.0.close(Some(Error::State)),
        }
        self.0.check();
        self.0.lock().phase() == Phase::Running
    }
}
impl<B: Backend> Owner<B> {
    pub(super) fn start_ordered(
        consent: Consent,
        occupied: Arc<AtomicBool>,
        backend: B,
        wake: Wake,
        port: Arc<Port>,
    ) -> Result<Self> {
        Self::start_ordered_with_close(consent, occupied, backend, wake, port, None)
    }
    pub(super) fn start_ordered_with_close(
        consent: Consent,
        occupied: Arc<AtomicBool>,
        backend: B,
        wake: Wake,
        port: Arc<Port>,
        room_closing: Option<Arc<AtomicBool>>,
    ) -> Result<Self> {
        Self::start_ordered_with_media(consent, occupied, backend, wake, port, room_closing, None)
    }
    pub(super) fn start_ordered_with_media(
        consent: Consent,
        occupied: Arc<AtomicBool>,
        backend: B,
        wake: Wake,
        port: Arc<Port>,
        room_closing: Option<Arc<AtomicBool>>,
        media: Option<&Permit>,
    ) -> Result<Self> {
        port.bind_once()?;
        match Self::start_with(
            consent,
            occupied,
            backend,
            wake,
            Some(port.clone()),
            room_closing,
            media,
        ) {
            Ok(owner) => Ok(owner),
            Err(error) => {
                port.abort(error);
                Err(error)
            }
        }
    }
    pub(super) fn ordered_drained(&self) -> bool {
        let Some(port) = &self.shared.ordered else {
            return true;
        };
        {
            let life = self.shared.lock();
            if life.ended {
                return true;
            }
            if !life.closing || life.inflight != 0 {
                return false;
            }
        }
        // No new video is admitted after closing; an earlier video closure may
        // have begun before reserving its port buffer. Stop admission only once
        // it returns, so normal stop cannot silently discard that whole sample.
        if !self
            .backend
            .as_ref()
            .is_some_and(Backend::owns_ordered_drain)
        {
            port.stop();
        }
        match port.completion() {
            Ok(drained) => drained,
            Err(error) => {
                self.shared.lock().close(Some(error));
                true
            }
        }
    }
}
#[cfg(test)]
mod tests;
