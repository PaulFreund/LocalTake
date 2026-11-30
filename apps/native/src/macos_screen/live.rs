//! Private live-only adapter. Source Sink copies into three reusable qualified
//! buffers. Native codec is created, used and destroyed only on its own thread.
use super::{
    Error, Result,
    retirement::{Retirement, joins::Thread},
    source::Sink,
    stream::{Info, LiveCopy, LiveFrame, Meta, Progress, Stamp},
};
use crate::video_encoder::{
    Settings,
    macos::{Session, screen::Screen as Codec},
};
use localtake_native_core::live::{Screen, Stop};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::SyncSender,
    },
    time::{Duration, Instant},
};
pub(crate) mod policy;
mod retire;
mod worker;
const BUFFERS: usize = 3;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Presentation {
    pub(crate) kind: policy::Kind,
    pub(crate) at_us: u64,
    pub(crate) capture_us: u64,
    pub(crate) duration_us: u32,
    pub(crate) meta: Meta,
    pub(crate) timing: Stamp,
    pub(crate) sequence: u64,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Stats {
    pub(crate) admitted: u64,
    pub(crate) replaced: u64,
    pub(crate) pressure_drops: u64,
    pub(crate) packets: u64,
    pub(crate) held: u64,
    pub(crate) gap_resets: u64,
    pub(crate) epochs: u64,
    pub(crate) last: Option<Presentation>,
}
struct Frame {
    image: LiveCopy,
    at: u64,
    kind: policy::Kind,
}
struct State {
    free: Vec<LiveCopy>,
    latest: Option<Frame>,
    last: Option<Info>,
    stop: Option<Stop>,
    closed: bool,
    running: bool,
    error: Option<Error>,
    joined: Option<Result<()>>,
    retained: bool,
    stats: Stats,
}
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    screen: Screen,
    revision: u64,
    origin: Instant,
    settings: Settings,
}
impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn now(&self) -> Result<u64> {
        let now = Instant::now();
        if now < self.origin {
            return Err(Error::Time);
        }
        u64::try_from(now.duration_since(self.origin).as_micros())
            .ok()
            .filter(|n| *n <= policy::MAX_TIME)
            .ok_or(Error::Time)
    }
    fn current(&self) -> bool {
        self.screen.capture_revision() == Some(self.revision)
    }
    fn close(&self) {
        let stop = {
            let mut q = self.lock();
            q.closed = true;
            q.latest = None;
            self.wake.notify_all();
            q.stop.take()
        };
        if let Some(stop) = stop {
            stop.close();
        }
    }
    fn fail(&self, error: Error) {
        {
            let mut q = self.lock();
            if q.joined.is_some() {
                return;
            }
            q.error.get_or_insert(error);
        }
        self.close();
        // Report through this owner's progress. A revision-scoped Video.failed
        // could erase a newer publisher on the same consent revision. Stop is
        // source-id scoped; stale copies cannot retire a replacement source.
    }
    fn joined(&self, result: Result<()>) {
        if let Err(error) = result {
            self.fail(error);
        }
        let mut q = self.lock();
        q.joined = Some(q.error.map_or(result, Err));
        self.wake.notify_all();
    }
    fn progress(&self) -> Progress {
        let q = self.lock();
        if q.retained {
            Progress::Retained(q.error.unwrap_or(Error::Worker))
        } else if let Some(result) = q.joined {
            Progress::Ended(result)
        } else if q.closed {
            Progress::Closing
        } else if q.running {
            Progress::Running
        } else {
            Progress::Prepared
        }
    }
    fn recycle(&self, mut image: LiveCopy) {
        image.clear();
        let mut q = self.lock();
        if !q.closed {
            debug_assert!(q.free.len() < BUFFERS);
            q.free.push(image);
        }
    }
    fn fresh(&self, info: &Info) -> Result<()> {
        let (low, high) = info.timing().local_bounds_ns();
        let now = Instant::now();
        if now < self.origin {
            return Err(Error::Time);
        }
        let now = now.duration_since(self.origin).as_nanos();
        if now > u128::from(policy::MAX_TIME) * 1000 {
            return Err(Error::Time);
        }
        if info.timing().source() != info.meta().pts
            || u128::from(low) + 1_000_000_000 < now
            || u128::from(high) > now + 5_000_000
        {
            return Err(Error::Time);
        }
        Ok(())
    }
    fn submit(&self, at: u64, frame: &LiveFrame<'_>) -> Result<()> {
        if frame.settings() != self.settings {
            return Err(Error::Format);
        }
        let info = Info::from_frame(frame);
        if at != info.presentation_us() {
            return Err(Error::Time);
        }
        self.fresh(&info)?;
        // Short data synchronization must not silently lose the first static
        // image. No worker holds this mutex across SDK/encode/destruction.
        let mut q = self.lock();
        if q.closed {
            return Err(q.error.unwrap_or(Error::State));
        }
        if !self.current() {
            return Err(Error::State);
        }
        if let Some(last) = &q.last {
            info.follows(last)?;
        }
        let mut image = if let Some(previous) = q.latest.take() {
            q.stats.replaced = q.stats.replaced.saturating_add(1);
            previous.image
        } else if let Some(image) = q.free.pop() {
            image
        } else {
            q.stats.pressure_drops = q.stats.pressure_drops.saturating_add(1);
            return Ok(());
        };
        // Bounded copy under the data mutex: no capacity wait, allocation, SDK or
        // external callback while this mutex is held. Worker uses other slots.
        image.copy_from(frame)?;
        self.fresh(&info)?;
        if !self.current() {
            return Err(Error::State);
        }
        q.last = Some(info);
        q.latest = Some(Frame {
            image,
            at,
            kind: policy::Kind::Captured,
        });
        q.stats.admitted = q.stats.admitted.saturating_add(1);
        self.wake.notify_one();
        Ok(())
    }
    fn event(&self, deadline: Option<u64>) -> Result<Option<Frame>> {
        let mut q = self.lock();
        loop {
            if q.closed || !self.current() {
                return Ok(None);
            }
            if let Some(frame) = q.latest.take() {
                return Ok(Some(frame));
            }
            let now = self.now()?;
            if deadline.is_some_and(|at| at <= now) {
                return Ok(None);
            }
            let wait = Duration::from_micros(
                deadline.map_or(policy::HOLD_US, |at| (at - now).min(policy::HOLD_US)),
            );
            q = self
                .wake
                .wait_timeout(q, wait)
                .unwrap_or_else(|e| e.into_inner())
                .0;
            if deadline.is_none() && q.latest.is_none() {
                return Ok(None);
            }
        }
    }
}
#[derive(Clone)]
pub(crate) struct Input(Arc<Shared>);
impl Input {
    pub(crate) fn progress(&self) -> Progress {
        self.0.progress()
    }
    pub(crate) fn stats(&self) -> Stats {
        self.0.lock().stats.clone()
    }
    #[cfg(test)]
    pub(crate) fn with_state_for_test(&self, f: impl FnOnce()) {
        let _q = self.0.lock();
        f();
    }
    pub(crate) fn request_close(&self) {
        self.0.close();
    }
}
impl Sink for Input {
    fn frame(&self, at_us: u64, frame: &LiveFrame<'_>) -> Result<()> {
        let result = self.0.submit(at_us, frame);
        if let Err(error) = result {
            if !self.0.lock().closed {
                self.0.fail(error);
            }
        }
        result
    }
    fn close(&self) {
        self.request_close();
    }
}
pub(crate) struct Worker {
    shared: Arc<Shared>,
    thread: Option<Thread>,
    reaper: SyncSender<retire::Job>,
}
impl Worker {
    #[cfg(target_os = "macos")]
    pub(crate) fn spawn(
        screen: Screen,
        settings: Settings,
        origin: Instant,
    ) -> Result<(Self, Input)> {
        static BUDGET: AtomicUsize = AtomicUsize::new(0);
        Self::spawn_observed(
            screen,
            settings,
            origin,
            &BUDGET,
            move || Codec::new_live(settings).map_err(Error::Codec),
            &super::Picker::retirement(),
        )
    }
    #[cfg(test)]
    pub(crate) fn spawn_with<
        S: Session + 'static,
        F: FnMut() -> Result<Codec<S>> + Send + 'static,
    >(
        screen: Screen,
        settings: Settings,
        origin: Instant,
        budget: &AtomicUsize,
        factory: F,
    ) -> Result<(Self, Input)> {
        Self::spawn_inner(screen, settings, origin, budget, factory, None)
    }
    pub(super) fn spawn_observed<
        S: Session + 'static,
        F: FnMut() -> Result<Codec<S>> + Send + 'static,
    >(
        screen: Screen,
        settings: Settings,
        origin: Instant,
        budget: &AtomicUsize,
        factory: F,
        retirement: &Retirement,
    ) -> Result<(Self, Input)> {
        Self::spawn_inner(screen, settings, origin, budget, factory, Some(retirement))
    }
    fn spawn_inner<S: Session + 'static, F: FnMut() -> Result<Codec<S>> + Send + 'static>(
        screen: Screen,
        settings: Settings,
        origin: Instant,
        budget: &AtomicUsize,
        factory: F,
        retirement: Option<&Retirement>,
    ) -> Result<(Self, Input)> {
        if origin > Instant::now() {
            return Err(Error::Time);
        }
        let revision = screen.capture_revision().ok_or(Error::State)?;
        let mut free = Vec::with_capacity(BUFFERS);
        for _ in 0..BUFFERS {
            free.push(LiveCopy::new(settings)?);
        }
        let reaper = retire::sender()?;
        let mut count = budget.load(Ordering::Acquire);
        loop {
            if count >= super::MAX_GUARDS {
                return Err(Error::Limit);
            }
            match budget.compare_exchange(count, count + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => break,
                Err(current) => count = current,
            }
        }
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                free,
                latest: None,
                last: None,
                stop: None,
                closed: false,
                running: false,
                error: None,
                joined: None,
                retained: false,
                stats: Stats::default(),
            }),
            wake: Condvar::new(),
            screen,
            revision,
            origin,
            settings,
        });
        let owner = shared.clone();
        // F is Send; S is deliberately not required to be Send. Only this
        // thread calls F, and no codec value crosses its boundary in either way.
        let thread = Thread::spawn(
            std::thread::Builder::new().name("localtake-mac-screen-encode".into()),
            retirement,
            move || worker::run(owner, factory),
        )?;
        Ok((
            Self {
                shared: shared.clone(),
                thread: Some(thread),
                reaper,
            },
            Input(shared),
        ))
    }
    pub(crate) fn request_close(&self) {
        self.shared.close();
    }
    pub(crate) fn progress(&mut self) -> Progress {
        if self.thread.as_ref().is_some_and(Thread::is_finished) {
            if let Some(thread) = self.thread.take() {
                retire::enqueue(
                    &self.reaper,
                    retire::Job {
                        thread,
                        shared: self.shared.clone(),
                    },
                );
            }
        }
        self.shared.progress()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            retire::enqueue(
                &self.reaper,
                retire::Job {
                    thread,
                    shared: self.shared.clone(),
                },
            );
        }
    }
}
