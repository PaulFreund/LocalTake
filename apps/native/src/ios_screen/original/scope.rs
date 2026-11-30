//! Inert completion rendezvous bound to the actual recorder room origin and
//! lifecycle generation. No capture, consumer, timer or SDK call on creation.
use super::owner::Lease;
use crate::ios_screen::{Consent, Error, Phase, Result};
use localtake_native_core::Lifecycle;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::watch;

struct State {
    used: bool,
    busy: bool,
    closing: bool,
    source: Option<Lease>,
    finalizer: bool,
    prepared: bool,
    retired: Option<Result<()>>,
}
struct Shared {
    origin: Instant,
    lifecycle: Lifecycle,
    generation: u64,
    state: Mutex<State>,
    phase: watch::Sender<Phase>,
    closing: Arc<AtomicBool>,
}
#[derive(Clone)]
pub(crate) struct Scope(Arc<Shared>);
/// Only the actual draft take may discharge this after its finalizer join.
/// Dropping the token never fabricates a completed room retirement.
pub(super) struct Finalization(Scope);
impl Finalization {
    pub(super) fn belongs_to(&self, scope: &Scope) -> bool {
        self.0.is(scope)
    }
    pub(super) fn retire_unstarted(&self, result: Result<()>) {
        let mut state = self.0.lock();
        if state.prepared {
            assert!(state.finalizer && state.busy && state.source.is_none());
            state.prepared = false;
            state.retired = Some(result);
            state.closing = true;
            self.0.0.closing.store(true, Ordering::Release);
            self.0.0.phase.send_replace(Phase::Closing);
        }
    }
    pub(super) fn finish(self, result: Result<()>) {
        let mut state = self.0.lock();
        assert!(state.finalizer && state.busy);
        let retired = state.retired.take().expect("joint owner must retire first");
        state.finalizer = false;
        state.busy = false;
        state.closing = true;
        state.source.take();
        self.0.0.closing.store(true, Ordering::Release);
        self.0
            .0
            .phase
            .send_replace(Phase::Ended(retired.and(result)));
    }
}
impl Scope {
    pub(in crate::ios_screen) fn new(origin: Instant, lifecycle: Lifecycle) -> Self {
        let generation = lifecycle.interruption_count();
        Self::with_generation(origin, lifecycle, generation)
    }
    fn with_generation(origin: Instant, lifecycle: Lifecycle, generation: u64) -> Self {
        Self(Arc::new(Shared {
            origin,
            generation,
            lifecycle,
            state: Mutex::new(State {
                used: false,
                busy: false,
                closing: false,
                source: None,
                finalizer: false,
                prepared: false,
                retired: None,
            }),
            phase: watch::channel(Phase::Starting).0,
            closing: Arc::new(AtomicBool::new(false)),
        }))
    }
    /// A fresh one-use reservation after actual retirement. The predecessor
    /// remains closed, and an interruption can never refresh its consent.
    pub(in crate::ios_screen) fn successor(&self) -> Result<Self> {
        self.consent().check()?;
        let state = self.lock();
        if !self.ended()
            || state.busy
            || state.finalizer
            || state.prepared
            || state.source.is_some()
        {
            return Err(Error::Busy);
        }
        Ok(Self::with_generation(
            self.0.origin,
            self.0.lifecycle.clone(),
            self.0.generation,
        ))
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(crate) fn origin(&self) -> Instant {
        self.0.origin
    }
    /// Inert context validation only. The actual owner must still reserve this
    /// scope and retain the higher media lease through capture/finalizer drain.
    pub(in crate::ios_screen) fn capture_consent(
        &self,
        prepared: &localtake_native_core::PreparedTake,
    ) -> Result<Consent> {
        self.preparation_current()?;
        if self.origin() != prepared.origin() || Instant::now() < self.origin() {
            return Err(Error::Time);
        }
        Ok(self.consent())
    }
    pub(in crate::ios_screen) fn closing_flag(&self) -> Arc<AtomicBool> {
        self.0.closing.clone()
    }
    pub(crate) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn phase(&self) -> Phase {
        *self.0.phase.borrow()
    }
    pub(crate) fn ended(&self) -> bool {
        matches!(self.phase(), Phase::Ended(_))
    }
    pub(crate) fn available(&self) -> bool {
        let state = self.lock();
        !state.used && !state.closing && self.consent().check().is_ok()
    }
    pub(super) fn retain_preparation(&self) -> Result<Finalization> {
        self.consent().check()?;
        let mut state = self.lock();
        if state.used || state.closing {
            return Err(Error::Busy);
        }
        state.used = true;
        state.busy = true;
        state.finalizer = true;
        state.prepared = true;
        Ok(Finalization(self.clone()))
    }
    pub(in crate::ios_screen) fn preparation_current(&self) -> Result<()> {
        self.consent().check()?;
        if self.lock().closing {
            Err(Error::State)
        } else {
            Ok(())
        }
    }
    pub(super) fn start_prepared(&self, finalizer: &Finalization) -> Result<Consent> {
        let consent = self.consent();
        consent.check()?;
        let mut state = self.lock();
        if !self.is(&finalizer.0) || !state.prepared || state.closing {
            return Err(Error::State);
        }
        assert!(state.used && state.busy && state.finalizer && state.source.is_none());
        state.prepared = false;
        Ok(consent)
    }
    fn consent(&self) -> Consent {
        Consent {
            lifecycle: self.0.lifecycle.clone(),
            generation: self.0.generation,
        }
    }
    pub(in crate::ios_screen) fn reserve(&self) -> Result<Consent> {
        let consent = self.consent();
        consent.check()?;
        let mut state = self.lock();
        if state.used || state.closing {
            return Err(Error::Busy);
        }
        state.used = true;
        state.busy = true;
        Ok(consent)
    }
    /// Live and original are mutually exclusive private attempts in this room.
    /// Claim before live SDK start so a concurrent original cannot overtake it.
    pub(in crate::ios_screen) fn claim_live(&self) -> Result<()> {
        let mut state = self.lock();
        if state.used || state.closing {
            return Err(Error::Busy);
        }
        state.used = true;
        state.closing = true;
        self.0.closing.store(true, Ordering::Release);
        self.0.phase.send_replace(Phase::Ended(Ok(())));
        Ok(())
    }
    pub(super) fn attach(&self, source: Lease) {
        let closing = {
            let mut state = self.lock();
            assert!(state.used && state.busy && state.source.is_none());
            state.source = Some(source.clone());
            state.closing
        };
        // A synchronous SDK opener may have reentered room/app close before
        // there was a source to attach. That close cannot be lost or rearmed.
        if closing {
            source.request_close_quiet();
        }
    }
    /// Called once immediately after the joint owner attaches, before any poll.
    pub(super) fn retain_finalizer(&self) -> Finalization {
        let mut state = self.lock();
        assert!(state.used && state.busy && state.source.is_some());
        assert!(!state.finalizer && state.retired.is_none() && !self.ended());
        state.finalizer = true;
        Finalization(self.clone())
    }
    pub(super) fn publish(&self, phase: Phase) {
        let mut state = self.lock();
        if self.ended() {
            return;
        }
        let phase = if state.closing && matches!(phase, Phase::Starting | Phase::Running) {
            Phase::Closing
        } else {
            phase
        };
        if state.finalizer
            && let Phase::Ended(result) = phase
        {
            state.retired = Some(result);
            state.source.take();
            state.closing = true;
            self.0.closing.store(true, Ordering::Release);
            self.0.phase.send_replace(Phase::Closing);
            return;
        }
        if matches!(phase, Phase::Ended(_)) {
            state.busy = false;
            state.closing = true;
            self.0.closing.store(true, Ordering::Release);
            state.source.take();
        }
        self.0.phase.send_replace(phase);
    }
    pub(crate) fn request_close(&self) {
        let source = {
            let mut state = self.lock();
            if self.ended() {
                return;
            }
            state.closing = true;
            self.0.closing.store(true, Ordering::Release);
            self.0.phase.send_replace(if state.busy {
                Phase::Closing
            } else {
                Phase::Ended(Ok(()))
            });
            state.source.clone()
        };
        if let Some(source) = source {
            source.request_close_quiet();
        }
    }
    pub(crate) async fn close(&self) -> Result<()> {
        self.request_close();
        let mut updates = self.0.phase.subscribe();
        loop {
            if let Phase::Ended(result) = *updates.borrow_and_update() {
                return result;
            }
            updates.changed().await.map_err(|_| Error::State)?;
        }
    }
}
