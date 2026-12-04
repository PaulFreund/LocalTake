//! One source-thread owner, shared by the Mac registration and synthetic tests.
//! Callback admission retires before draining its serial executor and before
//! Stop/Dispose. A failed Dispose retains the entire registration, never a
//! dangling callback context. The native permit bounds that quarantine to one.
use super::super::Control;
use super::{CaptureStart, Correlation, Delivery, Error, Format, Result, audio_worker, ffi, input};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) struct Permit(Arc<AtomicBool>);
impl Permit {
    pub(crate) fn acquire(slot: &Arc<AtomicBool>) -> Result<Self> {
        slot.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self(slot.clone()))
            .map_err(|_| Error::Unavailable)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(super) struct Callback {
    input: input::Producer,
    armed: AtomicBool,
    /// Wakes the source thread's drain on every delivered buffer.
    arrivals: std::sync::OnceLock<super::super::Arrivals>,
}
impl Callback {
    pub(super) fn new(input: input::Producer) -> Arc<Self> {
        Arc::new(Self {
            input,
            armed: AtomicBool::new(false),
            arrivals: std::sync::OnceLock::new(),
        })
    }
    pub(super) fn notify_to(&self, arrivals: super::super::Arrivals) {
        let _ = self.arrivals.set(arrivals);
    }
    pub(super) fn fail(&self, error: Error) {
        self.input.fail(error);
    }
    pub(super) fn admit(&self, event: super::events::Token<'_>, queue: *mut ffi::Queue) -> bool {
        if !self.armed.load(Ordering::Acquire) || !self.input.is_open() {
            return false;
        }
        if let Err(error) = event.admit(queue) {
            self.fail(error);
            return false;
        }
        true
    }
    /// # Safety
    /// While admitted, all arguments must be valid SDK callback extents. The
    /// enqueue closure may use them only until this call returns.
    pub(super) unsafe fn complete(
        &self,
        buffer: *const ffi::QueueBuffer,
        stamp: *const ffi::Timestamp,
        packets: u32,
        descriptions: *const std::ffi::c_void,
        enqueue: impl FnOnce() -> Result<()>,
    ) {
        if !self.armed.load(Ordering::Acquire) || !self.input.is_open() {
            return;
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            unsafe { self.input.receive(buffer, stamp, packets, descriptions) }?;
            // Empty input buffers still need recycling. A concurrent retire
            // may admit one final enqueue; the executor drain precedes Stop.
            if self.input.is_open() {
                enqueue()?;
            }
            Ok(())
        }))
        .unwrap_or(Err(Error::Thread));
        if let Err(error) = result {
            self.fail(error);
        } else if let Some(arrivals) = self.arrivals.get() {
            arrivals.notify();
        }
    }
}

// This private seam models only the one AudioQueue registration. dispose must
// acknowledge no further callbacks on success; drain_callbacks joins earlier
// executor work from the source thread, never from that callback executor.
pub(super) trait Registration {
    // Full read-only app policy at the explicit start boundary; current TCC
    // status only during capture. Both run on the existing source owner thread.
    fn preflight(&self) -> Result<()>;
    fn authorized(&self) -> bool;
    fn check_route(&self) -> Result<()>;
    // Atomic event latch only; never a native getter on the packet path.
    fn check_event(&self) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn drain_callbacks(&self);
    fn stop(&mut self) -> Result<()>;
    fn dispose(&mut self) -> Result<()>;
}
pub(super) struct Owned<R: Registration> {
    registration: Option<R>,
    callback: Arc<Callback>,
    attempted_start: bool,
    closed: Option<Result<()>>,
}
impl<R: Registration> Owned<R> {
    pub(super) fn new(registration: R, callback: Arc<Callback>) -> Self {
        Self {
            registration: Some(registration),
            callback,
            attempted_start: false,
            closed: None,
        }
    }
    pub(super) fn registration_mut(&mut self) -> Result<&mut R> {
        self.registration.as_mut().ok_or(Error::State)
    }
    fn start(&mut self, active: impl FnOnce() -> bool) -> Result<bool> {
        if self.attempted_start || self.closed.is_some() || !self.callback.input.is_open() {
            return Err(Error::State);
        }
        self.check_event()?;
        if let Err(error) = self.registration.as_ref().ok_or(Error::State)?.preflight() {
            self.callback.input.close();
            return Err(error);
        }
        self.check_event()?;
        // The full policy can block. Honor a close that arrived during it
        // before arming callbacks or attempting the native Start.
        if !active() {
            self.callback.input.close();
            return Ok(false);
        }
        self.attempted_start = true;
        self.callback.armed.store(true, Ordering::Release);
        self.registration.as_mut().ok_or(Error::State)?.start()?;
        Ok(true)
    }
    fn check_authorization(&self) -> Result<()> {
        if self.closed.is_some()
            || !self.attempted_start
            || !self.callback.armed.load(Ordering::Acquire)
        {
            return Err(Error::State);
        }
        if !self.registration.as_ref().ok_or(Error::State)?.authorized() {
            // Retire packet admission before any native drain/Stop/Dispose.
            // Do not drain buffered packets or reopen on a later re-grant.
            self.callback.armed.store(false, Ordering::Release);
            self.callback.input.close();
            return Err(Error::Permission);
        }
        Ok(())
    }
    fn check_route(&self) -> Result<()> {
        let result = self
            .registration
            .as_ref()
            .ok_or(Error::State)?
            .check_route();
        if result.is_err() {
            self.callback.armed.store(false, Ordering::Release);
            self.callback.input.close();
        }
        result
    }
    fn check_event(&self) -> Result<()> {
        let result = self
            .registration
            .as_ref()
            .ok_or(Error::State)?
            .check_event();
        if result.is_err() {
            self.callback.armed.store(false, Ordering::Release);
            self.callback.input.close();
        }
        result
    }
    pub(super) fn shutdown(&mut self) -> Result<()> {
        if let Some(result) = self.closed {
            return result;
        }
        self.callback.input.close();
        let mut registration = self.registration.take().ok_or(Error::State)?;
        registration.drain_callbacks();
        let stopped = if self.attempted_start {
            registration.stop()
        } else {
            Ok(())
        };
        let disposed = registration.dispose();
        let result = match disposed {
            Ok(()) => {
                registration.drain_callbacks();
                // Native close preserves an earlier property event. Do not
                // publish buffered tail after an event during Stop/Dispose.
                stopped.and(registration.check_event())
            }
            Err(error) => {
                // No retry or fabricated join after an uncertain native
                // disposal. Native registration retains its permit as well.
                std::mem::forget(registration);
                Err(error)
            }
        };
        self.closed = Some(result);
        result
    }
}
impl<R: Registration> Drop for Owned<R> {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

enum FailureSink {
    Recording(audio_worker::Input),
    Live(Arc<dyn super::super::Observer>),
}
impl FailureSink {
    fn from_start(start: &CaptureStart) -> Self {
        match start {
            CaptureStart::Recording(start) => Self::Recording(start.samples.clone()),
            CaptureStart::Live(observer) => Self::Live(observer.clone()),
        }
    }
    fn fail(&self, error: Error) {
        match self {
            Self::Recording(samples) => samples.fail(match error {
                Error::Worker(e) => e,
                Error::Timestamp => audio_worker::Error::Clock,
                Error::Input => audio_worker::Error::Input,
                _ => audio_worker::Error::Interrupted,
            }),
            Self::Live(observer) => observer.close(),
        }
    }
}

// Source::spawn/spawn_live owns this entire invocation and joins it. No new
// production worker or timer is introduced by the queue registration itself.
pub(super) fn run<R: Registration>(
    mut owner: Owned<R>,
    mut input: input::Consumer,
    control: Control,
    clock: impl Fn() -> Result<Correlation>,
) -> Result<()> {
    // Audio before video (Paul, 04.12.): keep the capture drain on time.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    crate::audio_qos::interactive();
    let format = Format::float(input.settings())?;
    let mut sink = None;
    let mut delivery = None;
    let result = (|| {
        owner.check_event()?;
        if !control.prepared(format)? {
            return Ok(());
        }
        let Some(start) = control.wait_capture() else {
            return Ok(());
        };
        sink = Some(FailureSink::from_start(&start));
        if let CaptureStart::Recording(start) = &start {
            let at = control
                .plan
                .origin()
                .checked_add(Duration::from_secs_f64(
                    start.take.local_start_ms() / 1000.0,
                ))
                .ok_or(Error::Timestamp)?;
            if !control.wait_until(at) {
                return Ok(());
            }
        }
        delivery = Some(Delivery::new(
            start,
            format,
            clock()?,
            control.plan.origin(),
        )?);
        if control.stopped() {
            return Ok(());
        }
        if !owner.start(|| !control.stopped())? {
            return Ok(());
        }
        if !control.running()? {
            return Ok(());
        }
        let mut last = Instant::now();
        let mut permission_at = last + Duration::from_millis(250);
        while !control.stopped() {
            let mut now = Instant::now();
            if now >= permission_at {
                owner.check_authorization()?;
                owner.check_route()?;
                now = Instant::now();
                // Schedule from completion, so a slow read cannot cause a
                // burst. No full bundle/security scan on this 10-ms loop.
                permission_at = now + Duration::from_millis(250);
            }
            if delivery
                .as_mut()
                .ok_or(Error::State)?
                .drain(&mut input, now, || owner.check_event())?
                > 0
            {
                last = now;
            } else if now.saturating_duration_since(last) >= Duration::from_secs(2) {
                return Err(Error::Timeout);
            }
            // Woken by the next delivered buffer; 10 ms remains the bound.
            if !control.wait_for_input(now + Duration::from_millis(10)) {
                break;
            }
        }
        Ok(())
    })();
    // Disposal failure takes priority, since a successful Source join must not
    // be confused with a confirmed release of native resources.
    let result = owner.shutdown().and(result).and_then(|()| {
        if let Some(delivery) = &mut delivery {
            // shutdown checked the preserved event after synchronous Dispose;
            // native callbacks are now retired and no registration remains.
            delivery.drain(&mut input, Instant::now(), || Ok(()))?;
        }
        Ok(())
    });
    if let (Err(error), Some(sink)) = (result, sink) {
        sink.fail(error);
    }
    result
}

#[cfg(test)]
mod tests;
