//! Private joint SDK/ordered-consumer owner and room completion binding.
//! No original encoder, recording store or native capture route is activated.
use super::scope::Scope;
use super::worker::{Consumer, Worker};
use crate::ios_screen::{
    Backend, Consent, Error, Owner as SdkOwner, Permit, Phase, Result, Shared, Wake,
    frames::{Plan, ordered::Port},
};
use std::sync::{Arc, atomic::AtomicBool};
use tokio::sync::watch;

struct Progress {
    source: Arc<Shared>,
    phase: watch::Sender<Phase>,
}
#[derive(Clone)]
pub(super) struct Lease(Arc<Progress>);
impl Lease {
    pub(super) fn phase(&self) -> Phase {
        *self.0.phase.borrow()
    }
    pub(super) fn request_close(&self) {
        if !matches!(self.phase(), Phase::Ended(_)) {
            self.0.source.close(None);
        }
    }
    pub(super) fn updates(&self) -> watch::Receiver<Phase> {
        self.0.phase.subscribe()
    }
    pub(super) fn request_close_quiet(&self) {
        if !matches!(self.phase(), Phase::Ended(_)) {
            // A room can revoke under Choices' mutex. No SDK/user wake call
            // here; the active Main service continues pumping this owner.
            self.0.source.close_life(None);
            self.0.source.ordered_check();
        }
    }
}
pub(in crate::ios_screen) struct Owner<B: Backend> {
    capture: Option<SdkOwner<B>>,
    worker: Option<Worker>,
    sdk_result: Option<Result<()>>,
    worker_result: Option<Result<()>>,
    permit: Option<Permit>,
    lease: Lease,
    scope: Option<Scope>,
    finalizing: bool,
}
pub(in crate::ios_screen) trait MainOwner {
    fn request_close(&self);
    fn poll(&mut self) -> Phase;
}
impl<B: Backend> MainOwner for Owner<B> {
    fn request_close(&self) {
        self.lease.request_close();
    }
    fn poll(&mut self) -> Phase {
        Self::poll(self)
    }
}
impl<B: Backend> Owner<B> {
    /// Prepared source/take input only. This does not qualify acquisition time,
    /// register a native source or authorize durable recording completion.
    pub(in crate::ios_screen) fn start_take_in_process<C: Consumer + 'static>(
        scope: &Scope,
        plan: Plan,
        prepared: &localtake_native_core::PreparedTake,
        settings: crate::video_encoder::Settings,
        backend: impl FnOnce(&Permit) -> Result<B>,
        wake: Wake,
        create: impl FnOnce(super::input::Input) -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        Self::start_prepared_take(scope, None, plan, prepared, settings, backend, wake, create)
    }
    pub(super) fn start_prepared_take<C: Consumer + 'static>(
        scope: &Scope,
        finalization: Option<&super::scope::Finalization>,
        plan: Plan,
        prepared: &localtake_native_core::PreparedTake,
        settings: crate::video_encoder::Settings,
        backend: impl FnOnce(&Permit) -> Result<B>,
        wake: Wake,
        create: impl FnOnce(super::input::Input) -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        settings.frame_bytes().map_err(|_| Error::Format)?;
        if scope.origin() != prepared.origin() {
            return Err(Error::State);
        }
        let prepared = prepared.clone();
        let consent = match finalization {
            Some(held) => scope.start_prepared(held)?,
            None => scope.reserve()?,
        };
        match Self::start_with_close(
            consent,
            plan,
            crate::ios_screen::process::sdk(),
            crate::ios_screen::process::media(),
            backend,
            wake,
            move |port| create(super::input::Input::new(prepared, settings, port.source())?),
            Some(scope.closing_flag()),
        ) {
            Ok(mut owner) => {
                scope.attach(owner.lease());
                owner.scope = Some(scope.clone());
                owner.finalizing = finalization.is_some();
                Ok(owner)
            }
            Err(error) => {
                scope.publish(Phase::Ended(Err(error)));
                Err(error)
            }
        }
    }
    /// Prepared native ownership entry. Construction stays private/unregistered;
    /// no native original source/encoder is opened here without its caller.
    /// Both gates are process-wide, and backend construction needs our permit.
    pub(in crate::ios_screen) fn start_bound_in_process<C: Consumer + 'static>(
        scope: &Scope,
        plan: Plan,
        backend: impl FnOnce(&Permit) -> Result<B>,
        wake: Wake,
        create: impl FnOnce() -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        Self::start_bound_with(
            scope,
            plan,
            crate::ios_screen::process::sdk(),
            crate::ios_screen::process::media(),
            backend,
            wake,
            move |_| create(),
        )
    }
    /// Only a new private explicit action on the current room scope. Native
    /// source/encoder construction is intentionally not registered by any UI.
    #[cfg(test)]
    pub(in crate::ios_screen) fn start_bound<C: Consumer + 'static>(
        scope: &Scope,
        plan: Plan,
        sdk_occupied: Arc<AtomicBool>,
        occupied: Arc<AtomicBool>,
        backend: B,
        wake: Wake,
        create: impl FnOnce() -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        Self::start_bound_with(
            scope,
            plan,
            sdk_occupied,
            occupied,
            move |_permit| Ok(backend),
            wake,
            move |_| create(),
        )
    }
    fn start_bound_with<C: Consumer + 'static>(
        scope: &Scope,
        plan: Plan,
        sdk_occupied: Arc<AtomicBool>,
        occupied: Arc<AtomicBool>,
        backend: impl FnOnce(&Permit) -> Result<B>,
        wake: Wake,
        create: impl FnOnce(Arc<Port>) -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        let consent = scope.reserve()?;
        match Self::start_with_close(
            consent,
            plan,
            sdk_occupied,
            occupied,
            backend,
            wake,
            create,
            Some(scope.closing_flag()),
        ) {
            Ok(mut owner) => {
                scope.attach(owner.lease());
                owner.scope = Some(scope.clone());
                Ok(owner)
            }
            Err(error) => {
                scope.publish(Phase::Ended(Err(error)));
                Err(error)
            }
        }
    }
    /// Two gates: the existing raw SDK gate and the shared higher-level gate.
    /// Every eventual original opener must use the latter through real join.
    /// Preflight errors promise no SDK start; other failures remain Main-owned.
    #[cfg(test)]
    pub(super) fn start<C: Consumer + 'static>(
        consent: Consent,
        plan: Plan,
        sdk_occupied: Arc<AtomicBool>,
        occupied: Arc<AtomicBool>,
        backend: B,
        wake: Wake,
        create: impl FnOnce() -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        Self::start_with_close(
            consent,
            plan,
            sdk_occupied,
            occupied,
            move |_permit| Ok(backend),
            wake,
            move |_| create(),
            None,
        )
    }
    fn start_with_close<C: Consumer + 'static>(
        consent: Consent,
        plan: Plan,
        sdk_occupied: Arc<AtomicBool>,
        occupied: Arc<AtomicBool>,
        backend: impl FnOnce(&Permit) -> Result<B>,
        wake: Wake,
        create: impl FnOnce(Arc<Port>) -> Result<C> + Send + 'static,
        room_closing: Option<Arc<AtomicBool>>,
    ) -> Result<Self> {
        plan.validate()?;
        let permit = Permit::acquire(occupied)?;
        let backend = backend(&permit)?;
        let port = match backend.ordered_port() {
            Some(port) if port.plan() == plan => port,
            Some(_) => return Err(Error::Format),
            None => Port::new(plan)?,
        };
        let capture = SdkOwner::start_ordered_with_media(
            consent,
            sdk_occupied,
            backend,
            wake.clone(),
            port.clone(),
            room_closing,
            Some(&permit),
        )?;
        let lease = Lease(Arc::new(Progress {
            source: capture.shared.clone(),
            phase: watch::channel(Phase::Starting).0,
        }));
        let input = port.clone();
        let (worker, worker_result) = match Worker::spawn(port.clone(), wake, move || create(input))
        {
            Ok(worker) => (Some(worker), None),
            Err(error) => {
                port.abort(error);
                while let Some(frame) = port.take() {
                    drop(frame);
                }
                lease.0.source.close(Some(error));
                (None, Some(Err(error)))
            }
        };
        Ok(Self {
            capture: Some(capture),
            worker,
            sdk_result: None,
            worker_result,
            permit: Some(permit),
            lease,
            scope: None,
            finalizing: false,
        })
    }
    pub(super) fn lease(&self) -> Lease {
        self.lease.clone()
    }
    /// The draft take keeps this actual owner/permit until its finalizer joins.
    pub(super) fn retain_finalizer(&mut self) -> super::scope::Finalization {
        assert!(!self.finalizing && self.permit.is_some());
        let finalization = self
            .scope
            .as_ref()
            .expect("bound room owner")
            .retain_finalizer();
        self.finalizing = true;
        finalization
    }
    pub(super) fn poll(&mut self) -> Phase {
        if matches!(self.lease.phase(), Phase::Ended(_)) {
            return self.lease.phase();
        }
        let mut sdk_phase = Phase::Closing;
        if let Some(capture) = &mut self.capture {
            sdk_phase = capture.poll();
            if let Phase::Ended(result) = sdk_phase {
                self.sdk_result = Some(result);
                self.capture.take();
            }
        }
        if let Some(worker) = &mut self.worker
            && let Some(result) = worker.poll_join()
        {
            self.worker_result = Some(result);
            self.worker.take();
            if let Err(error) = result {
                self.lease.0.source.close(Some(error));
            }
        }
        let phase = if let (Some(sdk), Some(worker)) = (self.sdk_result, self.worker_result) {
            // Both destructors and the actual join returned before release.
            if !self.finalizing {
                self.permit.take();
            }
            Phase::Ended(sdk.and(worker))
        } else if let Phase::Retained(error) = sdk_phase {
            Phase::Retained(error)
        } else if self.lease.0.source.lock().closing || self.sdk_result.is_some() {
            Phase::Closing
        } else {
            sdk_phase
        };
        self.lease.0.phase.send_replace(phase);
        if let Some(scope) = &self.scope {
            scope.publish(phase);
        }
        phase
    }
}
impl<B: Backend> Drop for Owner<B> {
    fn drop(&mut self) {
        self.lease.request_close();
        if !matches!(self.poll(), Phase::Ended(_)) {
            self.lease
                .0
                .phase
                .send_replace(Phase::Retained(Error::State));
            if let Some(scope) = &self.scope {
                scope.publish(Phase::Retained(Error::State));
            }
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

#[cfg(test)]
mod process_tests;
#[cfg(test)]
mod tests;
