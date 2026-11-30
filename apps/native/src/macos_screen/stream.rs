//! Private asynchronous ScreenCaptureKit owner and bounded preview copies.
//! The private native path requires a qualified retained SDK clock. Copied
//! preview frames remain lossy and are never automatically original frames.
use super::{Error, Result};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
mod clock;
mod color;
// Tests reuse the private owned-frame/clock fixtures, without adding a public
// unchecked frame constructor to the production screen/encoder boundary.
#[cfg(test)]
#[path = "../video_encoder/macos/screen/fixture.rs"]
pub(crate) mod codec_fixture;
mod frame;
mod image;
mod loss;
pub(crate) mod original;
mod status;
pub(crate) use clock::Stamp;
pub(crate) use color::{ChromaLocation, LiveConverter, LiveFrame};
pub(crate) use image::{Info, LiveCopy};
#[cfg(test)]
mod clock_tests;
pub(crate) use frame::{Color, Frame, Meta, Plan, Time};
#[cfg(target_os = "macos")]
mod ffi;
#[cfg(target_os = "macos")]
mod native;
#[cfg(target_os = "macos")]
mod native_clock;
#[cfg(target_os = "macos")]
pub(crate) use native::Capture;
#[cfg(test)]
#[path = "source/tests.rs"]
mod source_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod uhd_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Prepared,
    Starting,
    Running,
    Closing,
    Retained(Error),
    Ended(Result<()>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    None,
    Pending,
    Done(Result<()>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Wait,
    Stop,
    Remove,
    Fence,
    Done,
}
struct Life {
    stream: usize,
    registered: bool,
    start: Call,
    stop: Call,
    removal: Call,
    closing: bool,
    fence: bool,
    drained: bool,
    closed: bool,
    inflight: usize,
    fault: Option<Error>,
    needs_timing: bool,
    clock_ready: bool,
}
impl Life {
    fn new(stream: usize) -> Self {
        Self {
            stream,
            registered: false,
            start: Call::None,
            stop: Call::None,
            removal: Call::None,
            closing: false,
            fence: false,
            drained: false,
            closed: false,
            inflight: 0,
            fault: None,
            needs_timing: false,
            clock_ready: false,
        }
    }
    fn start(&mut self) -> Result<()> {
        if self.stream == 0
            || !self.registered
            || self.start != Call::None
            || self.closing
            || self.closed
        {
            return Err(Error::State);
        }
        self.start = Call::Pending;
        Ok(())
    }
    fn started(&mut self, result: Result<()>) {
        if self.start != Call::Pending {
            return;
        }
        self.start = Call::Done(result);
        if let Err(e) = result {
            self.fail(e);
        }
    }
    fn fail(&mut self, error: Error) {
        if !self.closed {
            self.fault.get_or_insert(error);
            self.closing = true;
        }
    }
    fn close(&mut self) {
        self.closing = true;
    }
    fn enter(&mut self, stream: usize, kind: isize) -> bool {
        if stream == 0 || stream != self.stream || self.closed {
            return false;
        }
        if kind != 0 {
            self.fail(Error::Changed);
            return false;
        }
        if !self.running() {
            return false;
        }
        let Some(n) = self.inflight.checked_add(1) else {
            self.fail(Error::Limit);
            return false;
        };
        self.inflight = n;
        true
    }
    fn running(&self) -> bool {
        self.start == Call::Done(Ok(()))
            && !self.closing
            && !self.closed
            && (!self.needs_timing || self.clock_ready)
    }
    fn needs_clock(&self) -> bool {
        self.needs_timing
            && !self.clock_ready
            && self.start == Call::Done(Ok(()))
            && !self.closing
            && !self.closed
    }
    fn bind_clock(&mut self) -> bool {
        if !self.needs_clock() {
            return false;
        }
        self.clock_ready = true;
        true
    }
    fn next(&mut self) -> Action {
        if self.closed {
            return Action::Done;
        }
        if !self.closing || self.start == Call::Pending {
            return Action::Wait;
        }
        // Even a failed start receives a real stop attempt. An error callback
        // or elapsed deadline alone never proves successful SDK retirement.
        if self.start != Call::None {
            match self.stop {
                Call::None => {
                    self.stop = Call::Pending;
                    return Action::Stop;
                }
                Call::Done(Ok(())) => {}
                _ => return Action::Wait,
            }
        }
        if self.registered {
            match self.removal {
                Call::None => {
                    self.removal = Call::Pending;
                    return Action::Remove;
                }
                Call::Done(Ok(())) => {}
                _ => return Action::Wait,
            }
        }
        if !self.fence {
            self.fence = true;
            return Action::Fence;
        }
        if !self.drained || self.inflight != 0 {
            return Action::Wait;
        }
        self.closed = true;
        Action::Done
    }
    fn stopped(&mut self, result: Result<()>) {
        if self.stop == Call::Pending {
            self.stop = Call::Done(result);
            if let Err(e) = result {
                self.fault.get_or_insert(e);
            }
        }
    }
    fn removed(&mut self, result: Result<()>) {
        if self.removal == Call::Pending {
            self.removal = Call::Done(result);
            if let Err(e) = result {
                self.fault.get_or_insert(e);
            }
        }
    }
    fn progress(&self) -> Progress {
        if self.closed {
            return Progress::Ended(self.fault.map_or(Ok(()), Err));
        }
        for call in [self.stop, self.removal] {
            if let Call::Done(Err(e)) = call {
                return Progress::Retained(e);
            }
        }
        if self.closing {
            return Progress::Closing;
        }
        match self.start {
            Call::None => Progress::Prepared,
            Call::Pending => Progress::Starting,
            Call::Done(Ok(())) if self.needs_timing && !self.clock_ready => Progress::Starting,
            Call::Done(Ok(())) => Progress::Running,
            Call::Done(Err(_)) => Progress::Closing,
        }
    }
}
// A notice carries Arc<Shared>, never a captured owner address. Only its main
// delivery reads the current pointer. Already queued notices see zero after
// retirement; they cannot dereference a previously freed owner twice.
#[derive(Default)]
struct Retirement {
    owner: AtomicUsize,
    queued: AtomicBool,
}
impl Retirement {
    fn attach(&self, raw: usize) -> Result<()> {
        if raw == 0 {
            return Err(Error::State);
        }
        self.owner
            .compare_exchange(0, raw, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| Error::State)
    }
    fn schedule(&self) -> bool {
        self.owner.load(Ordering::Acquire) != 0 && !self.queued.swap(true, Ordering::AcqRel)
    }
    fn delivered(&self) -> usize {
        self.queued.store(false, Ordering::Release);
        self.owner.load(Ordering::Acquire)
    }
    fn finish(&self, expected: usize) -> bool {
        expected != 0
            && self
                .owner
                .compare_exchange(expected, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
}
struct Shared {
    life: Mutex<Life>,
    pool: Arc<frame::Pool>,
    retirement: Retirement,
    notice: Mutex<Option<Wake>>,
    retired: AtomicBool,
}
type Wake = Arc<dyn Fn() + Send + Sync>;
// Only Rust state and owned byte leases cross threads. No SDK owner or clock.
#[derive(Clone)]
pub(crate) struct Reader(Arc<Shared>);
impl Reader {
    pub(crate) fn progress(&self) -> Progress {
        let progress = self.0.lock().progress();
        if matches!(progress, Progress::Ended(_)) && !self.0.retired.load(Ordering::Acquire) {
            Progress::Closing
        } else {
            progress
        }
    }
    pub(crate) fn take(&self) -> Option<Frame> {
        self.0.take()
    }
    pub(crate) fn dropped(&self) -> u64 {
        self.0.pool.dropped()
    }
    pub(crate) fn original_start_at(&self, at_us: u64) -> Result<()> {
        self.0.pool.original_start_at(at_us)
    }
    pub(crate) fn stop(&self) {
        self.0.close();
    }
    pub(crate) fn fail(&self, error: Error) {
        self.0.fail(error);
    }
    pub(crate) fn subscribe(&self, wake: Wake) -> Result<()> {
        let mut notice = self.0.notice.lock().map_err(|_| Error::State)?;
        if notice.is_some() || self.0.retired.load(Ordering::Acquire) || self.0.pool.ordered() {
            return Err(Error::State);
        }
        *notice = Some(wake);
        Ok(())
    }
}
// Last field of the SDK Owner, after its Selection. Its drop certifies actual
// field destruction, independently of lifecycle Done or a worker thread exit.
struct Retired(Arc<Shared>);
impl Drop for Retired {
    fn drop(&mut self) {
        self.0.mark_retired();
    }
}
impl Shared {
    #[cfg(test)]
    fn new(stream: usize, plan: Plan) -> Arc<Self> {
        Self::with_timing(stream, plan, false)
    }
    #[cfg(test)]
    fn timed(stream: usize, plan: Plan) -> Arc<Self> {
        Self::with_timing(stream, plan, true)
    }
    fn timed_at(stream: usize, plan: Plan, origin: std::time::Instant) -> Arc<Self> {
        Self::with_origin(stream, plan, true, Some(origin))
    }
    #[cfg(test)]
    fn with_timing(stream: usize, plan: Plan, timing: bool) -> Arc<Self> {
        Self::with_origin(stream, plan, timing, None)
    }
    fn with_origin(
        stream: usize,
        plan: Plan,
        timing: bool,
        origin: Option<std::time::Instant>,
    ) -> Arc<Self> {
        let mut life = Life::new(stream);
        life.needs_timing = timing;
        Arc::new(Self {
            life: Mutex::new(life),
            pool: frame::Pool::with_origin(plan, origin),
            retirement: Retirement::default(),
            notice: Mutex::new(None),
            retired: AtomicBool::new(false),
        })
    }
    fn changed(&self) {
        let wake = self
            .notice
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(wake) = wake {
            wake();
        }
    }
    fn mark_retired(&self) {
        self.retired.store(true, Ordering::Release);
        // Stable SDK guards keep Shared. Do not keep even a Weak source
        // allocation or wake an obsolete source after actual owner retirement.
        let wake = self.notice.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(wake) = wake {
            wake();
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Life> {
        self.life.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn fail(&self, error: Error) {
        self.lock().fail(error);
        self.pool.accept(false);
        self.changed();
    }
    fn close(&self) {
        self.lock().close();
        self.pool.accept(false);
        self.changed();
    }
    fn started(&self, result: Result<()>) {
        let mut life = self.lock();
        life.started(result);
        self.pool.accept(life.running());
        drop(life);
        self.changed();
    }
    fn bind_clock(&self) -> bool {
        let mut life = self.lock();
        let bound = life.bind_clock();
        self.pool.accept(life.running());
        drop(life);
        self.changed();
        bound
    }
    fn take(&self) -> Option<Frame> {
        let life = self.lock();
        if life.running() {
            self.pool.take()
        } else {
            None
        }
    }
    fn enter(self: &Arc<Self>, stream: usize, kind: isize) -> Option<Flight> {
        let mut life = self.lock();
        let entered = life.enter(stream, kind);
        if life.closing {
            self.pool.accept(false);
        }
        drop(life);
        entered.then(|| Flight(self.clone()))
    }
}
struct Flight(Arc<Shared>);
impl Flight {
    fn frame_status(&self, raw: i64) -> bool {
        match self.0.pool.frame_status(raw) {
            Ok(picture) => picture,
            Err(error) => {
                self.0.fail(error);
                false
            }
        }
    }
}
impl Drop for Flight {
    fn drop(&mut self) {
        let mut life = self.0.lock();
        life.inflight -= 1;
        drop(life);
        #[cfg(target_os = "macos")]
        native::notify(self.0.clone());
    }
}
