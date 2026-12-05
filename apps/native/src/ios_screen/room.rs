//! One private iOS room-screen owner. This binds the real bounded core feed;
//! no actor/UI/permission/SDK opens at Lease construction or watch subscription.
use super::{
    Consent, Error, Permit, Phase, Result,
    frames::{Frames, Plan, Stop as InputStop},
    live::{self, Factory, worker::Worker},
};
use crate::video_encoder::Settings;
use localtake_native_core::{
    Lifecycle,
    live::{Screen, Stop},
};
use std::{
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::Instant,
};
use tokio::sync::watch;
#[cfg(test)]
mod tests;
mod transport;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Stats {
    pub epochs: u64,
    /// Core admission is nonblocking and can drop for pressure. This is an
    /// attempted feed call, never a peer/RTP acknowledgement or receipt.
    pub attempted_frames: u64,
    pub last_presentation_us: Option<u64>,
    pub last_native_meta: Option<super::frames::Meta>,
    pub last_source_sequence: Option<u64>,
}
struct State {
    busy: bool,
    closing: bool,
    fault: Option<Error>,
    input: Option<InputStop>,
    output: Option<Stop>,
    stats: Stats,
}
struct Shared {
    origin: Instant,
    original: Mutex<super::original::scope::Scope>,
    lifecycle: Lifecycle,
    generation: u64,
    screen: Screen,
    state: Mutex<State>,
    progress: watch::Sender<Phase>,
}
impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn current(&self, revision: u64) -> bool {
        !self.lock().closing
            && self.generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
            && self.screen.capture_revision() == Some(revision)
    }
    fn close(&self, error: Option<Error>) {
        if matches!(*self.progress.borrow(), Phase::Ended(_)) {
            return;
        }
        let (input, output, ended) = {
            let mut state = self.lock();
            if let Some(error) = error {
                state.fault.get_or_insert(error);
            }
            state.closing = true;
            (state.input.take(), state.output.take(), !state.busy)
        };
        if let Some(input) = input {
            input.close();
        }
        if let Some(output) = output {
            output.close();
        }
        let old = *self.progress.borrow();
        if !matches!(old, Phase::Ended(_) | Phase::Retained(_)) {
            self.progress.send_replace(if ended {
                Phase::Ended(self.lock().fault.map_or(Ok(()), Err))
            } else {
                Phase::Closing
            });
        }
    }
}
/// A room-local completion handle. Ended certifies BOTH actual SDK retirement
/// and the live worker's actual join. Raw Capture.phase certifies only the SDK.
#[derive(Clone)]
pub(crate) struct Lease(Arc<Shared>);
impl Lease {
    pub(crate) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn ended(&self) -> bool {
        matches!(self.progress(), Phase::Ended(_))
    }
    pub(crate) fn new(screen: Screen, origin: Instant, lifecycle: Lifecycle) -> Self {
        Self(Arc::new(Shared {
            origin,
            original: Mutex::new(super::original::scope::Scope::new(
                origin,
                lifecycle.clone(),
            )),
            generation: lifecycle.interruption_count(),
            lifecycle,
            screen,
            state: Mutex::new(State {
                busy: false,
                closing: false,
                fault: None,
                input: None,
                output: None,
                stats: Stats::default(),
            }),
            progress: watch::channel(Phase::Starting).0,
        }))
    }
    pub(crate) fn origin(&self) -> Instant {
        self.0.origin
    }
    pub(crate) fn original(&self) -> super::original::scope::Scope {
        self.0
            .original
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    /// Private explicit preparation only. Live attempts, room close and stale
    /// lifecycle consent cannot be rearmed by finishing an original take.
    pub(in crate::ios_screen) fn prepare_next_original(&self) -> Result<()> {
        let state = self.0.lock();
        if state.busy || state.closing || self.progress() != Phase::Starting {
            return Err(Error::Busy);
        }
        let mut original = self.0.original.lock().unwrap_or_else(|e| e.into_inner());
        if original.ended() {
            *original = original.successor()?;
        }
        if !original.available() {
            return Err(Error::Busy);
        }
        Ok(())
    }
    pub(crate) fn request_close(&self) {
        // Publish room close under the same gate as successor selection before
        // reading the current original. A close cannot miss a newly chosen one.
        self.0.close(None);
        self.original().request_close();
    }
    pub(crate) fn progress(&self) -> Phase {
        *self.0.progress.borrow()
    }
    pub(crate) fn updates(&self) -> watch::Receiver<Phase> {
        self.0.progress.subscribe()
    }
    pub(crate) fn stats(&self) -> Stats {
        self.0.lock().stats
    }
    pub(crate) async fn close(&self) -> Result<()> {
        self.request_close();
        let mut progress = self.updates();
        loop {
            if let Phase::Ended(result) = *progress.borrow_and_update() {
                return result;
            }
            progress.changed().await.map_err(|_| Error::State)?;
        }
    }
}
/// Err from an opener means no SDK start/retirement is owed. Once opened, every
/// failure must remain owned/pumped until both completion facts have returned.
pub(crate) trait Capture {
    fn request_close(&self);
    fn phase(&mut self) -> Phase;
}
pub(crate) struct Owner<C: Capture> {
    lease: Lease,
    revision: u64,
    capture: Option<C>,
    worker: Option<Worker>,
    sdk_result: Option<Result<()>>,
    worker_result: Option<Result<()>>,
    permit: Option<Permit>,
}
pub(super) fn validate_profile(plan: Plan, settings: Settings) -> Result<()> {
    plan.validate()?;
    live::period(settings)?;
    let axes = (u32::try_from(plan.width), u32::try_from(plan.height));
    if u64::from(settings.width) * u64::from(settings.height) > 1280 * 720
        || !matches!(axes, (Ok(w), Ok(h)) if (w, h) == (settings.width, settings.height) || (h, w) == (settings.width, settings.height))
    {
        return Err(Error::Format);
    }
    Ok(())
}
impl<C: Capture> Owner<C> {
    /// All native live rooms share the higher gate through actual worker join.
    /// The raw opener receives proof from this owner, not a room-local flag.
    pub(super) fn start_in_process<F: Factory + Send + 'static>(
        lease: &Lease,
        plan: Plan,
        settings: Settings,
        open: impl FnOnce(Consent, Plan, u32, &Permit) -> Result<(C, Frames)>,
        factory: F,
    ) -> Result<Self> {
        Self::start_with(
            lease,
            plan,
            settings,
            super::process::media(),
            open,
            factory,
        )
    }
    #[cfg(test)]
    pub(super) fn start<F: Factory + Send + 'static>(
        lease: &Lease,
        plan: Plan,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        open: impl FnOnce(Consent, Plan, u32) -> Result<(C, Frames)>,
        factory: F,
    ) -> Result<Self> {
        Self::start_with(
            lease,
            plan,
            settings,
            occupied,
            move |consent, plan, fps, _permit| open(consent, plan, fps),
            factory,
        )
    }
    fn start_with<F: Factory + Send + 'static>(
        lease: &Lease,
        plan: Plan,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        open: impl FnOnce(Consent, Plan, u32, &Permit) -> Result<(C, Frames)>,
        factory: F,
    ) -> Result<Self> {
        validate_profile(plan, settings)?;
        // Core live currently admits constrained baseline <=level3.1. Do not
        // silently reduce a requested capture/profile to fit that send contract.
        if lease.origin() > Instant::now() {
            return Err(Error::Format);
        }
        let revision = lease.0.screen.capture_revision().ok_or(Error::State)?;
        if !lease.0.current(revision) || lease.0.screen.state().active {
            return Err(Error::State);
        }
        let consent = Consent::app_screen(lease.0.lifecycle.clone())?;
        let permit = Permit::acquire(occupied)?;
        {
            let mut state = lease.0.lock();
            if state.closing || state.busy {
                return Err(Error::Busy);
            }
            state.busy = true;
        }
        if let Err(error) = lease.original().claim_live() {
            lease.0.lock().busy = false;
            return Err(error);
        }
        let opened = open(consent, plan, settings.rate_num, &permit);
        let (capture, frames) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                let mut state = lease.0.lock();
                state.busy = false;
                drop(state);
                lease.0.close(Some(error));
                return Err(error);
            }
        };
        let stop = frames.stopper();
        {
            let mut state = lease.0.lock();
            state.input = Some(stop);
        }
        let mut sink = transport::Sink::new(lease.clone(), revision);
        let recovery_lease = lease.clone();
        let take_keyframe_request = move || {
            let source = recovery_lease.0.lock().output.clone();
            source.is_some_and(|source| source.take_keyframe_request(revision))
        };
        let (worker, worker_result) = if lease.0.current(revision) {
            match Worker::spawn_at(
                frames,
                settings,
                factory,
                lease.origin(),
                take_keyframe_request,
                move |output| sink.push(output),
            ) {
                Ok(worker) => (Some(worker), None),
                Err(error) => {
                    lease.0.close(Some(error));
                    (None, Some(Err(error)))
                }
            }
        } else {
            frames.close();
            (None, Some(Ok(())))
        };
        let owner = Self {
            lease: lease.clone(),
            revision,
            capture: Some(capture),
            worker,
            sdk_result: None,
            worker_result,
            permit: Some(permit),
        };
        if !lease.0.current(revision) {
            owner.request_close();
        }
        Ok(owner)
    }
    pub(crate) fn request_close(&self) {
        self.lease.request_close();
        if let Some(capture) = &self.capture {
            capture.request_close();
        }
        if let Some(worker) = &self.worker {
            worker.request_close();
        }
    }
    /// Main-thread service tick. Never joins a running encoder on main. The
    /// caller must keep pumping SDK callbacks until this returns Ended.
    pub(crate) fn poll(&mut self) -> Phase {
        if matches!(self.lease.progress(), Phase::Ended(_)) {
            return self.lease.progress();
        }
        if !self.lease.0.current(self.revision) {
            self.request_close();
        }
        let mut retained = None;
        if let Some(capture) = &mut self.capture {
            match capture.phase() {
                Phase::Ended(result) => {
                    self.sdk_result = Some(result);
                    self.capture.take();
                    self.lease.0.close(result.err());
                }
                Phase::Retained(error) => {
                    retained = Some(error);
                    self.lease.0.close(Some(error));
                }
                Phase::Closing => self.lease.request_close(),
                _ => {}
            }
        }
        if let Some(worker) = &mut self.worker {
            if let Some(result) = worker.poll_join() {
                self.worker_result = Some(result);
                self.worker.take();
                self.lease.0.close(result.err());
            }
        }
        let closing = self.lease.0.lock().closing;
        if self.sdk_result.is_some() && self.worker_result.is_some() {
            self.permit.take();
            let mut state = self.lease.0.lock();
            state.busy = false;
            let result = state.fault.map_or(
                self.sdk_result.unwrap().and(self.worker_result.unwrap()),
                Err,
            );
            drop(state);
            self.lease.0.progress.send_replace(Phase::Ended(result));
        } else if let Some(error) = retained {
            self.lease.0.progress.send_replace(Phase::Retained(error));
        } else if closing {
            self.request_close();
        } else if self.lease.0.screen.state().active {
            self.lease.0.progress.send_replace(Phase::Running);
        }
        self.lease.progress()
    }
}
impl<C: Capture> Drop for Owner<C> {
    fn drop(&mut self) {
        self.request_close();
        if !matches!(self.poll(), Phase::Ended(_)) {
            // Exceptional missing Main service: preserve a bounded owner and
            // process permit instead of blocking main, detaching or lying Ended.
            self.lease
                .0
                .progress
                .send_replace(Phase::Retained(Error::State));
            if let Some(capture) = self.capture.take() {
                std::mem::forget(capture);
            }
            if let Some(worker) = self.worker.take() {
                std::mem::forget(worker);
            }
            if let Some(permit) = self.permit.take() {
                std::mem::forget(permit);
            }
        }
    }
}
#[cfg(target_os = "ios")]
impl Capture for super::Capture {
    fn request_close(&self) {
        self.close();
    }
    fn phase(&mut self) -> Phase {
        super::Capture::phase(self)
    }
}
#[cfg(target_os = "ios")]
impl Owner<super::Capture> {
    /// Explicit screen action only. Returns a Main-owned object that must be
    /// serviced; this private route is not registered by the normal UI yet.
    pub(crate) fn start_native(lease: &Lease, plan: Plan, settings: Settings) -> Result<Self> {
        Self::start_in_process(
            lease,
            plan,
            settings,
            super::Capture::start_live_frames,
            live::Native,
        )
    }
}
