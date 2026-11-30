//! A second, independently joined child of the same main-owned audio session.
//! These capabilities contain Rust state only; no SDK object crosses threads.
use super::*;

pub(crate) struct Route {
    pub uid: String,
    pub outputs: usize,
    pub sample_rate: f64,
    pub channels: isize,
    pub configured: bool,
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Snapshot {
    uid: Arc<str>,
    settings: Settings,
}
impl Route {
    pub(super) fn snapshot(self) -> Result<Snapshot> {
        if self.outputs != 1
            || self.uid.is_empty()
            || self.uid.contains('\0')
            || self.uid.encode_utf16().count() > 4096
            || !self.configured
            || !self.sample_rate.is_finite()
            || self.sample_rate.fract() != 0.0
            || !(8000.0..=192000.0).contains(&self.sample_rate)
            || !(1..=8).contains(&self.channels)
        {
            return Err(Error::Route);
        }
        let settings = Settings {
            sample_rate: self.sample_rate as u32,
            channels: self.channels as u16,
        };
        settings.validate().map_err(|_| Error::Route)?;
        Ok(Snapshot {
            uid: self.uid.into(),
            settings,
        })
    }
}
#[derive(Clone)]
pub(crate) struct Access {
    signal: Arc<Signal>,
    route: Snapshot,
    epoch: u64,
    generation: u64,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
}
impl Access {
    /// Explicit cancellation of the shared room/session, without SDK calls.
    pub(crate) fn retire(&self) {
        self.signal.retire();
    }
    pub(crate) fn failed_release(&self) {
        self.signal.uncertain.store(true, Ordering::Release);
        self.signal.retire();
    }
    pub(crate) fn check(&self) -> Result<()> {
        // A stale/completed output cannot revoke a newer source or output.
        if self.generation != self.signal.output_generation.load(Ordering::Acquire)
            || self.signal.output.load(Ordering::Acquire) >= JOINED
        {
            return Err(Error::Interrupted);
        }
        self.signal.ready(self.epoch)
    }
    pub(crate) fn settings(&self) -> Settings {
        self.route.settings
    }
    pub(crate) fn selected_uid(&self) -> &str {
        &self.route.uid
    }
    pub(crate) fn notify_on_join(mut self, notify: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.notify = Some(notify);
        self
    }
    pub(crate) fn claim(&self) -> Result<Ticket> {
        self.check()?;
        self.signal
            .output
            .compare_exchange(UNUSED, HELD, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Busy)?;
        if let Err(error) = self.check() {
            self.signal.output.store(UNUSED, Ordering::Release);
            return Err(error);
        }
        Ok(Ticket {
            signal: Some(self.signal.clone()),
            generation: self.generation,
            notify: self.notify.clone(),
        })
    }
}
pub(crate) struct Ticket {
    signal: Option<Arc<Signal>>,
    generation: u64,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
}
impl Ticket {
    fn settle(&mut self, released: bool) {
        let Some(signal) = self.signal.take() else {
            return;
        };
        if signal.output_generation.load(Ordering::Acquire) != self.generation
            || signal
                .output
                .compare_exchange(
                    HELD,
                    if released { JOINED } else { UNCERTAIN },
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
            || !released
        {
            signal.uncertain.store(true, Ordering::Release);
        }
        if signal.worker.load(Ordering::Acquire) != HELD || signal.uncertain.load(Ordering::Acquire)
        {
            signal.retire();
        }
        if let Some(notify) = self.notify.take() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| notify()));
        }
    }
    /// Only the existing Playback Worker calls this after actual thread.join.
    /// Queue shutdown alone or a discarded join future cannot settle it.
    pub(crate) fn joined(mut self, released: bool) {
        self.settle(released);
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        self.settle(false);
    }
}
impl<B: Backend> Owner<B> {
    pub(crate) fn input_unused(&self) -> bool {
        self.access.signal.worker.load(Ordering::Acquire) == UNUSED
    }
    pub(crate) fn output_pending(&self) -> bool {
        self.access.signal.output.load(Ordering::Acquire) == HELD
    }
    pub(crate) fn input_joined(&self) -> bool {
        self.access.signal.worker.load(Ordering::Acquire) == JOINED
    }
    fn validate_routes(&self) -> Result<()> {
        self.access.signal.ready(self.access.epoch)?;
        if !self.backend.supports_output() {
            return Err(Error::Route);
        }
        if self.capture {
            if !self.backend.authorized() {
                return Err(Error::Permission);
            }
            if self.backend.route()?.settings(&self.access.uid)? != self.access.settings {
                return Err(Error::Route);
            }
        }
        if let Some(previous) = &self.output_route {
            if self.backend.output_route()?.snapshot()? != *previous {
                return Err(Error::Route);
            }
        }
        self.access.signal.ready(self.access.epoch)
    }
    /// Reuse the same exact input/session while output continues. Every new
    /// source still needs its own fresh factory request and actual Source join.
    pub(crate) fn rearm_input(&mut self) -> Result<()> {
        if !self.capture {
            return Err(Error::Input);
        }
        if !self.input_joined() || !self.output_pending() {
            return Err(Error::Busy);
        }
        if let Err(error) = self.validate_routes() {
            self.access.signal.retire();
            return Err(error);
        }
        let generation = self
            .access
            .generation
            .checked_add(1)
            .filter(|v| *v != u64::MAX)
            .ok_or(Error::Interrupted)?;
        self.access
            .signal
            .input_generation
            .store(generation, Ordering::Release);
        self.access.signal.worker.store(UNUSED, Ordering::Release);
        self.access.generation = generation;
        self.access.signal.ready(self.access.epoch)
    }
    pub(crate) fn output_access(&mut self) -> Result<Access> {
        if self.closed.is_some() {
            return Err(Error::Interrupted);
        }
        if !self.backend.supports_output() {
            return Err(Error::Route);
        }
        if self.output_pending() {
            return Err(Error::Busy);
        }
        let result = (|| {
            self.validate_routes()?;
            let route = self.backend.output_route()?.snapshot()?;
            if self
                .output_route
                .as_ref()
                .is_some_and(|previous| *previous != route)
            {
                return Err(Error::Route);
            }
            self.access.signal.ready(self.access.epoch)?;
            let mut generation = self.access.signal.output_generation.load(Ordering::Acquire);
            if self.access.signal.output.load(Ordering::Acquire) == JOINED {
                generation = generation
                    .checked_add(1)
                    .filter(|v| *v != u64::MAX)
                    .ok_or(Error::Interrupted)?;
                self.access
                    .signal
                    .output_generation
                    .store(generation, Ordering::Release);
                self.access.signal.output.store(UNUSED, Ordering::Release);
            }
            self.output_route = Some(route.clone());
            Ok(Access {
                signal: self.access.signal.clone(),
                route,
                epoch: self.access.epoch,
                generation,
                notify: None,
            })
        })();
        if result.is_err() {
            self.access.signal.retire();
        }
        result
    }
}
