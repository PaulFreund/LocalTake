//! Three preallocated owned NV12 buffers. Native sample/pixel borrows never
//! escape their callback. No PTS is replaced by arrival or room time.
use super::{Color, Error, Phase, Result, Settings, Stamp, Wake};
use std::{
    cmp::Ordering,
    collections::VecDeque,
    sync::{
        Arc, Mutex, MutexGuard, TryLockError,
        atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering},
    },
    time::{Duration, Instant},
};
pub(super) const SLOTS: usize = 3;
pub(super) const MAX_NATIVE_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_STRIDE: usize = 8192;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Time {
    pub value: i64,
    pub scale: i32,
    pub flags: u32,
    pub epoch: i64,
}
impl Time {
    /// kCMTimeFlags_Valid, optionally HasBeenRounded (the MacBook camera
    /// rounds its timestamps; a rounded time is widened by one tick where it
    /// becomes an interval). Infinite or indefinite times stay invalid.
    pub(crate) fn valid(self) -> bool {
        (self.flags & !2) == 1 && self.epoch == 0 && self.scale > 0 && self.value >= 0
    }
    pub(crate) fn rounded(self) -> bool {
        self.flags & 2 != 0
    }
    pub(crate) fn bounds_ns(self) -> Option<(i128, i128)> {
        if !self.valid() {
            return None;
        }
        const NS: i128 = 1_000_000_000;
        let numerator = i128::from(self.value) * NS;
        let denominator = i128::from(self.scale);
        // A rounded time is only known to within one tick of its own scale.
        let tick = i128::from(self.rounded()) * ((NS + denominator - 1) / denominator);
        Some((
            numerator / denominator - tick,
            numerator / denominator + i128::from(numerator % denominator != 0) + tick,
        ))
    }
    pub(super) fn compare(self, other: Self) -> Result<Ordering> {
        if !self.valid() || !other.valid() {
            return Err(Error::Time);
        }
        Ok((i128::from(self.value) * i128::from(other.scale))
            .cmp(&(i128::from(other.value) * i128::from(self.scale))))
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub width: usize,
    pub height: usize,
    pub bytes: usize,
    pub period: Time,
}
impl Layout {
    pub(super) fn new(settings: Settings) -> Result<Self> {
        let bytes = settings.frame_bytes().map_err(|_| Error::Input)?;
        Ok(Self {
            width: settings.width as usize,
            height: settings.height as usize,
            bytes,
            period: Time {
                value: i64::from(settings.rate_den),
                scale: settings.rate_num as i32,
                flags: 1,
                epoch: 0,
            },
        })
    }
    pub(super) fn extents(
        self,
        size: usize,
        y_stride: usize,
        uv_stride: usize,
    ) -> Result<(usize, usize)> {
        if size > MAX_NATIVE_BYTES
            || y_stride < self.width
            || uv_stride < self.width
            || y_stride > MAX_STRIDE
            || uv_stride > MAX_STRIDE
        {
            return Err(Error::Format);
        }
        let extent =
            |stride: usize, rows: usize| stride.checked_mul(rows - 1)?.checked_add(self.width);
        let y = extent(y_stride, self.height).ok_or(Error::Format)?;
        let uv = extent(uv_stride, self.height / 2).ok_or(Error::Format)?;
        let total = y.checked_add(uv).ok_or(Error::Format)?;
        // Core Video reports a data size of zero for discontiguous planes.
        // Their individually validated plane heights and strides still bound reads.
        if total > MAX_NATIVE_BYTES || (size != 0 && total > size) {
            return Err(Error::Format);
        }
        Ok((y, uv))
    }
    pub(super) fn supported_by(self, min: Time, max: Time) -> bool {
        min.value > 0
            && max.value > 0
            && matches!(
                self.period.compare(min),
                Ok(Ordering::Equal | Ordering::Greater)
            )
            && matches!(
                self.period.compare(max),
                Ok(Ordering::Equal | Ordering::Less)
            )
    }
    pub(super) fn copy(
        self,
        y: &[u8],
        ys: usize,
        uv: &[u8],
        uvs: usize,
        output: &mut [u8],
    ) -> Result<()> {
        let (yn, uvn) = self.extents(MAX_NATIVE_BYTES, ys, uvs)?;
        if y.len() < yn || uv.len() < uvn || output.len() != self.bytes {
            return Err(Error::Format);
        }
        for row in 0..self.height {
            output[row * self.width..(row + 1) * self.width]
                .copy_from_slice(&y[row * ys..row * ys + self.width]);
        }
        let base = self.width * self.height;
        for row in 0..self.height / 2 {
            output[base + row * self.width..base + (row + 1) * self.width]
                .copy_from_slice(&uv[row * uvs..row * uvs + self.width]);
        }
        Ok(())
    }
}
struct Record {
    bytes: Vec<u8>,
    at: Time,
    color: Color,
    timing: Option<Stamp>,
    duration: Option<Time>,
    sequence: u64,
}
struct State {
    free: Vec<Vec<u8>>,
    ready: VecDeque<Record>,
    writing: bool,
    phase: Phase,
    closed: bool,
    draining: bool,
    fault: Option<Error>,
    previous: Option<Time>,
    previous_timing: Option<Stamp>,
    arrived: Option<Instant>,
    sequence: u64,
}
#[cfg(test)]
#[derive(Debug)]
struct LossDiagnostic {
    reason: &'static str,
    // free, ready, writing, last accepted sequence, phase (when available).
    state: Option<(usize, usize, bool, u64, Phase)>,
}
pub(super) struct Pool {
    layout: Layout,
    state: Mutex<State>,
    dropped: AtomicU64,
    wake: Option<Wake>,
    ordered: bool,
    accepting: AtomicBool,
    lost: AtomicBool,
    loss_watch: AtomicBool,
    #[cfg(test)]
    first_loss: std::sync::OnceLock<LossDiagnostic>,
}
impl Pool {
    pub(super) fn new(layout: Layout) -> Result<Arc<Self>> {
        Self::with_wake(layout, None)
    }
    pub(super) fn with_wake(layout: Layout, wake: Option<Wake>) -> Result<Arc<Self>> {
        Self::with_mode(layout, wake, false)
    }
    pub(super) fn with_mode(
        layout: Layout,
        wake: Option<Wake>,
        ordered: bool,
    ) -> Result<Arc<Self>> {
        let mut free = Vec::with_capacity(SLOTS);
        for _ in 0..SLOTS {
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(layout.bytes)
                .map_err(|_| Error::Input)?;
            bytes.resize(layout.bytes, 0);
            free.push(bytes);
        }
        Ok(Arc::new(Self {
            layout,
            state: Mutex::new(State {
                free,
                ready: VecDeque::with_capacity(SLOTS),
                writing: false,
                phase: Phase::Preparing,
                closed: false,
                draining: false,
                fault: None,
                previous: None,
                previous_timing: None,
                arrived: None,
                sequence: 0,
            }),
            dropped: AtomicU64::new(0),
            wake,
            ordered,
            accepting: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            loss_watch: AtomicBool::new(false),
            #[cfg(test)]
            first_loss: std::sync::OnceLock::new(),
        }))
    }
    pub(super) fn notify(&self) {
        if let Some(wake) = &self.wake {
            // A notification must never unwind through a SDK callback or a
            // thread-exit guard. The consumer still has a real event deadline.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| wake()));
        }
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(s) => s,
            Err(e) => {
                let mut s = e.into_inner();
                self.retire(&mut s, false);
                s.fault.get_or_insert(Error::State);
                s
            }
        }
    }
    fn retire(&self, s: &mut State, drain: bool) {
        self.accepting.store(false, AtomicOrdering::Release);
        if !s.closed {
            s.draining = drain && self.ordered;
        } else if !drain {
            s.draining = false;
        }
        s.closed = true;
        if !matches!(s.phase, Phase::Ended(_)) {
            s.phase = Phase::Closing;
        }
        if !self.ordered {
            s.ready.clear();
        }
        s.free.clear();
    }
    pub(super) fn close(&self) {
        self.retire(&mut self.lock(), false);
        self.notify();
    }
    pub(super) fn stop_admission(&self) {
        self.retire(&mut self.lock(), true);
        self.notify();
    }
    pub(super) fn fail(&self, error: Error) {
        let mut s = self.lock();
        s.fault.get_or_insert(error);
        self.retire(&mut s, false);
        drop(s);
        self.notify();
    }
    pub(super) fn prepare(&self) -> Result<()> {
        let mut s = self.lock();
        if let Some(e) = s.fault {
            return Err(e);
        }
        if s.closed || s.phase != Phase::Preparing {
            return Err(Error::State);
        }
        s.phase = Phase::Prepared;
        drop(s);
        self.notify();
        Ok(())
    }
    pub(super) fn arm(&self) -> Result<()> {
        let mut s = self.lock();
        if let Some(e) = s.fault {
            return Err(e);
        }
        if s.closed {
            return Err(Error::State);
        }
        s.phase = Phase::Running;
        drop(s);
        self.notify();
        Ok(())
    }
    pub(super) fn phase(&self) -> Phase {
        let phase = self.lock().phase;
        if self.lost.load(AtomicOrdering::Acquire) && !matches!(phase, Phase::Ended(_)) {
            return Phase::Closing;
        }
        phase
    }
    pub(super) fn end(&self, result: Result<()>) {
        let mut s = self.lock();
        self.retire(&mut s, false);
        s.phase = Phase::Ended(result);
        drop(s);
        self.notify();
    }
    pub(super) fn health(&self, started: Instant) -> Result<()> {
        if self.lost.load(AtomicOrdering::Acquire) {
            return Err(Error::Loss);
        }
        let s = self.lock();
        if let Some(e) = s.fault {
            return Err(e);
        }
        if !s.closed && s.arrived.unwrap_or(started).elapsed() > Duration::from_secs(2) {
            return Err(Error::Timeout);
        }
        Ok(())
    }
    pub(super) fn dropped(&self) {
        self.note_drop(self.accepting.load(AtomicOrdering::Acquire));
    }
    pub(super) fn reported_drop(&self) {
        // Stop/drain can report a pre-stop loss after admission closed. Keep
        // that evidence until the actual SDK queue has been drained.
        self.note_drop(self.loss_watch.load(AtomicOrdering::Acquire));
    }
    pub(super) fn quiesced(&self) {
        self.loss_watch.store(false, AtomicOrdering::Release);
    }
    fn note_drop(&self, active: bool) {
        let _ = self
            .dropped
            .fetch_update(AtomicOrdering::AcqRel, AtomicOrdering::Acquire, |n| {
                Some(n.saturating_add(1))
            });
        if self.ordered && active {
            self.lost.store(true, AtomicOrdering::Release);
            self.notify();
        }
    }
    #[cfg(test)]
    fn record_test_loss(&self, reason: &'static str, state: Option<&State>) {
        if self.ordered && self.accepting.load(AtomicOrdering::Acquire) {
            // Only record an already selected loss branch. No lock, retry,
            // wait or change to callback admission/production semantics.
            let _ = self.first_loss.set(LossDiagnostic {
                reason,
                state: state.map(|s| (s.free.len(), s.ready.len(), s.writing, s.sequence, s.phase)),
            });
        }
    }
    #[cfg(test)]
    pub(super) fn test_loss_diagnostic(&self) -> String {
        match self.first_loss.get() {
            Some(loss) => format!("first_loss={} state={:?}", loss.reason, loss.state),
            None => "first_loss=unrecorded".into(),
        }
    }
    pub(super) fn ordered(&self) -> bool {
        self.ordered
    }
    pub(super) fn begin(&self) -> Result<()> {
        let s = self.lock();
        if s.closed || s.phase != Phase::Prepared {
            return Err(Error::State);
        }
        self.accepting.store(true, AtomicOrdering::Release);
        self.loss_watch.store(self.ordered, AtomicOrdering::Release);
        Ok(())
    }
    pub(super) fn fill(
        self: &Arc<Self>,
        at: Time,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        self.fill_inner(at, None, None, copy)
    }
    pub(super) fn fill_timed(
        self: &Arc<Self>,
        at: Stamp,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        self.fill_inner(at.source(), Some(at), None, copy)
    }
    pub(super) fn fill_original(
        self: &Arc<Self>,
        at: Stamp,
        duration: Time,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        self.fill_inner(at.source(), Some(at), Some(duration), copy)
    }
    fn fill_inner(
        self: &Arc<Self>,
        at: Time,
        timing: Option<Stamp>,
        duration: Option<Time>,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        let s = match self.state.try_lock() {
            Ok(s) => s,
            Err(TryLockError::WouldBlock) => {
                #[cfg(test)]
                self.record_test_loss("callback mutex busy", None);
                self.dropped();
                return Ok(false);
            }
            Err(TryLockError::Poisoned(e)) => {
                let mut s = e.into_inner();
                self.retire(&mut s, false);
                s.fault = Some(Error::State);
                return Err(Error::State);
            }
        };
        self.fill_locked(s, at, timing, duration, copy)
    }
    #[cfg(test)]
    pub(super) fn synthetic_original(
        self: &Arc<Self>,
        at: Stamp,
        duration: Time,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        // Serialize fixture injection against health/consumer bookkeeping.
        // Real callbacks still use try_lock above; their pressure/loss tests
        // remain unchanged. This makes no SDK latency/throughput claim.
        self.fill_locked(self.lock(), at.source(), Some(at), Some(duration), copy)
    }
    fn fill_locked(
        self: &Arc<Self>,
        mut s: MutexGuard<'_, State>,
        at: Time,
        timing: Option<Stamp>,
        duration: Option<Time>,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        if s.closed || s.phase != Phase::Running {
            drop(s);
            self.dropped();
            return Ok(false);
        }
        if s.writing {
            drop(s);
            self.fail(Error::State);
            return Err(Error::State);
        }
        let fault = if !at.valid() {
            Some("ungültiger Bildzeitpunkt")
        } else if s.previous.is_some_and(|p| at.compare(p) != Ok(Ordering::Greater)) {
            Some("Bildzeitpunkt nicht steigend")
        } else if s.previous_timing.is_some_and(|p| timing.is_none_or(|t| !t.follows(p))) {
            Some("zugeordnete Bildzeit nicht steigend")
        } else {
            None
        };
        if let Some(reason) = fault {
            drop(s);
            crate::video_source::macos::note_time_fault(reason);
            self.fail(Error::Time);
            return Err(Error::Time);
        }
        s.previous = Some(at);
        s.previous_timing = timing;
        let Some(bytes) = s.free.pop().or_else(|| {
            if self.ordered {
                None
            } else {
                s.ready.pop_front().map(|r| r.bytes)
            }
        }) else {
            #[cfg(test)]
            self.record_test_loss("no free source buffer", Some(&s));
            drop(s);
            self.dropped();
            return Ok(false);
        };
        s.writing = true;
        drop(s);
        let mut writing = Write {
            bytes: Some(bytes),
            pool: self.clone(),
        };
        let color = match copy(writing.bytes.as_mut().unwrap()) {
            Ok(color) => color,
            Err(e) => {
                self.fail(e);
                return Err(e);
            }
        };
        let mut s = self.lock();
        if s.closed && !s.draining {
            return Ok(false);
        }
        if !self.ordered {
            if let Some(old) = s.ready.pop_front() {
                s.free.push(old.bytes);
                self.dropped();
            }
        }
        s.sequence = s.sequence.checked_add(1).ok_or(Error::State)?;
        let sequence = s.sequence;
        s.ready.push_back(Record {
            bytes: writing.bytes.take().unwrap(),
            at,
            color,
            timing,
            duration,
            sequence,
        });
        s.arrived = Some(Instant::now());
        s.writing = false;
        drop(s);
        self.notify();
        Ok(true)
    }
    pub(super) fn take(self: &Arc<Self>) -> Option<Read> {
        let mut s = self.lock();
        if s.closed && !self.ordered {
            return None;
        }
        s.ready.pop_front().map(|record| Read {
            record: Some(record),
            pool: self.clone(),
        })
    }
}
struct Write {
    bytes: Option<Vec<u8>>,
    pool: Arc<Pool>,
}
impl Drop for Write {
    fn drop(&mut self) {
        if let Some(bytes) = self.bytes.take() {
            let mut s = self.pool.lock();
            s.writing = false;
            if !s.closed {
                s.free.push(bytes);
            }
        }
    }
}
pub(crate) struct Read {
    record: Option<Record>,
    pool: Arc<Pool>,
}
impl Read {
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.record.as_ref().unwrap().bytes
    }
    pub(crate) fn timestamp(&self) -> Time {
        self.record.as_ref().unwrap().at
    }
    pub(crate) fn color(&self) -> Color {
        self.record.as_ref().unwrap().color
    }
    pub(crate) fn timing(&self) -> Option<Stamp> {
        self.record.as_ref().unwrap().timing
    }
    pub(crate) fn duration(&self) -> Option<Time> {
        self.record.as_ref().unwrap().duration
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.record.as_ref().unwrap().sequence
    }
    pub(crate) fn layout(&self) -> Layout {
        self.pool.layout
    }
}
impl Drop for Read {
    fn drop(&mut self) {
        if let Some(record) = self.record.take() {
            let mut s = self.pool.lock();
            if !s.closed {
                s.free.push(record.bytes);
            }
        }
    }
}
#[cfg(test)]
mod ordered_tests {
    use super::*;
    fn pool() -> Arc<Pool> {
        let settings = Settings {
            width: 16,
            height: 16,
            rate_num: 30,
            rate_den: 1,
            bitrate: 2_000_000,
        };
        let p = Pool::with_mode(Layout::new(settings).unwrap(), None, true).unwrap();
        p.prepare().unwrap();
        p.begin().unwrap();
        p.arm().unwrap();
        p
    }
    fn stamp(index: u64) -> Stamp {
        let origin = Instant::now() - Duration::from_secs(1);
        super::super::original_tests::fact(
            origin,
            100_000_000 + index * 1_000_000_000 / 30,
            Time {
                value: 60 + index as i64,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            0,
        )
    }
    fn duration() -> Time {
        Time {
            value: 1,
            scale: 30,
            flags: 1,
            epoch: 0,
        }
    }
    #[test]
    fn sdk_loss_reported_during_stop_is_terminal_until_actual_queue_drain() {
        let p = pool();
        p.stop_admission();
        p.reported_drop();
        assert_eq!(p.health(Instant::now()), Err(Error::Loss));
        let p = pool();
        p.stop_admission();
        p.quiesced();
        p.reported_drop();
        assert_eq!(p.health(Instant::now()), Ok(()));
    }
    #[test]
    fn orderly_stop_finishes_an_already_begun_copy_before_draining_the_prefix() {
        use std::sync::mpsc;
        let p = pool();
        let held = p.clone();
        let (tx, rx) = mpsc::channel();
        let (go, resume) = mpsc::channel();
        let stamp = stamp(0);
        let thread = std::thread::spawn(move || {
            held.fill_original(stamp, duration(), |b| {
                tx.send(()).unwrap();
                resume.recv_timeout(Duration::from_secs(2)).unwrap();
                b.fill(9);
                Ok(Color::Unknown)
            })
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        p.stop_admission();
        go.send(()).unwrap();
        assert!(thread.join().unwrap().unwrap());
        p.quiesced();
        p.end(Ok(()));
        let read = p.take().unwrap();
        assert!(read.bytes().iter().all(|b| *b == 9));
        assert!(p.take().is_none());
    }
    #[test]
    fn ordered_pool_keeps_three_pictures_and_retains_prefix_after_terminal_overflow_and_join() {
        let p = pool();
        for i in 0..3 {
            assert!(
                p.fill_original(stamp(i), duration(), |b| {
                    b.fill(i as u8);
                    Ok(Color::Unknown)
                })
                .unwrap()
            );
        }
        assert!(
            !p.fill_original(stamp(3), duration(), |_| panic!(
                "no free buffer: must not copy"
            ))
            .unwrap()
        );
        assert_eq!(p.health(Instant::now()), Err(Error::Loss));
        let loss = p.first_loss.get().unwrap();
        assert_eq!(loss.reason, "no free source buffer");
        assert_eq!(loss.state, Some((0, 3, false, 3, Phase::Running)));
        p.close();
        for i in 0..3 {
            let read = p.take().unwrap();
            assert_eq!(read.sequence(), i + 1);
            assert!(read.bytes().iter().all(|b| *b == i as u8));
        }
        assert!(p.take().is_none());
        p.end(Err(Error::Loss));
        p.dropped();
        assert_eq!(p.phase(), Phase::Ended(Err(Error::Loss)));
    }
    #[test]
    fn busy_callback_mutex_records_loss_without_waiting_or_replacing_a_picture() {
        let p = pool();
        let guard = p.state.lock().unwrap();
        let held = p.clone();
        let stamp = stamp(0);
        let thread = std::thread::spawn(move || {
            held.fill_original(stamp, duration(), |_| panic!("mutex busy: must not copy"))
        });
        assert!(!thread.join().unwrap().unwrap());
        drop(guard);
        assert_eq!(p.health(Instant::now()), Err(Error::Loss));
        let loss = p.first_loss.get().unwrap();
        assert_eq!(loss.reason, "callback mutex busy");
        assert_eq!(loss.state, None);
        assert!(p.take().is_none());
        assert_eq!(p.lock().free.len(), SLOTS);
    }
    #[test]
    fn closing_during_copy_retires_late_bytes_and_never_recycles_into_another_owner() {
        use std::sync::mpsc;
        let p = pool();
        let held = p.clone();
        let (tx, rx) = mpsc::channel();
        let (go, resume) = mpsc::channel();
        let stamp = stamp(0);
        let thread = std::thread::spawn(move || {
            held.fill_original(stamp, duration(), |b| {
                tx.send(()).unwrap();
                resume.recv_timeout(Duration::from_secs(2)).unwrap();
                b.fill(7);
                Ok(Color::Unknown)
            })
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        p.close();
        go.send(()).unwrap();
        assert!(!thread.join().unwrap().unwrap());
        assert!(p.take().is_none());
        assert!(p.lock().free.is_empty());
        assert_eq!(p.health(Instant::now()), Ok(()));
    }
}
