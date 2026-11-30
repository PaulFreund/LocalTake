//! One Android projection worker survives consumer gaps. SDK objects are created,
//! used and dropped on that worker; consumer retirement is not a thread join.
//! Explicit qualified consumers require a matching render-completion fact;
//! no encoder, room publication, original timeline or UI activation here.
use super::Frame;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicU8, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Capture(super::Error),
    Busy,
    Preparing,
    Released,
    Stopped,
    Full,
    Generation,
    Thread,
}
type Result<T> = std::result::Result<T, Error>;

/// At most one owned BGRA frame in the handover, apart from the worker's current
/// copy and the frame already taken by its consumer. Neither mode proves that
/// the OS captured/delivered every source frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    Latest,
    FailOnReplace,
    /// A local thumbnail: at most five acquisition/copy attempts per second.
    Preview,
    /// Explicit internal consumer modes; ordinary UI preview never requests
    /// fence reads or inherits their timeline qualification.
    QualifiedLatest,
    QualifiedOrdered,
}
impl Delivery {
    fn qualified(self) -> bool {
        matches!(self, Self::QualifiedLatest | Self::QualifiedOrdered)
    }
    fn ordered(self) -> bool {
        matches!(self, Self::FailOnReplace | Self::QualifiedOrdered)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Retirement {
    /// Exact worker completed pause/drain (or never started this consumer).
    Paused,
    /// Exact worker dropped its SDK owner. The Java registry/service retains
    /// authority until service.onDestroy; thread join is still separate.
    OwnerEnded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Completion {
    pub(crate) end: Result<()>,
    pub(crate) actual_owner_thread_joined: bool,
    pub(crate) replaced: u64,
}

// A private seam for executing this production driver with synthetic devices.
// The real Android Capture is !Send and is constructed inside the worker.
trait Device {
    fn size(&self) -> (u32, u32);
    fn check(&mut self) -> super::Result<()>;
    fn start(&mut self) -> super::Result<()>;
    fn start_qualified(&mut self) -> super::Result<()> {
        Err(super::Error::Clock)
    }
    fn pause(&mut self) -> super::Result<()>;
    fn next(&mut self, timeout_ms: u32) -> super::Result<Option<Frame>>;
    fn next_qualified(&mut self, _timeout_ms: u32) -> super::Result<Option<Frame>> {
        Err(super::Error::Clock)
    }
    fn preview(&mut self, timeout_ms: u32) -> super::Result<Option<Frame>> {
        self.next(timeout_ms)
    }
}
#[cfg(target_os = "android")]
impl Device for super::projection::Capture {
    fn size(&self) -> (u32, u32) {
        self.size()
    }
    fn check(&mut self) -> super::Result<()> {
        self.check()
    }
    fn start(&mut self) -> super::Result<()> {
        self.start()
    }
    fn start_qualified(&mut self) -> super::Result<()> {
        self.start_qualified()
    }
    fn pause(&mut self) -> super::Result<()> {
        self.pause()
    }
    fn next(&mut self, timeout_ms: u32) -> super::Result<Option<Frame>> {
        self.next(timeout_ms)
    }
    fn next_qualified(&mut self, timeout_ms: u32) -> super::Result<Option<Frame>> {
        self.next_qualified(timeout_ms)
    }
    fn preview(&mut self, timeout_ms: u32) -> super::Result<Option<Frame>> {
        self.preview(timeout_ms)
    }
}

#[cfg(all(target_os = "android", debug_assertions))]
#[derive(Default)]
struct Pressure {
    published: u64,
    taken: u64,
    pending_at: Option<Instant>,
    taken_at: Option<Instant>,
    max_acquire_us: u128,
}
struct Slot {
    id: u64,
    delivery: Delivery,
    active: bool,
    closing: bool,
    frame: Option<Frame>,
    retired: Arc<AtomicU8>,
    #[cfg(all(target_os = "android", debug_assertions))]
    pressure: Pressure,
}
struct State {
    size: Option<(u32, u32)>,
    next: Option<u64>,
    slot: Option<Slot>,
    stopping: bool,
    ended: bool,
    error: Option<Error>,
    replaced: u64,
}
struct Shared(Mutex<State>, Condvar);
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn stop(&self) {
        let mut s = self.lock();
        s.stopping = true;
        if let Some(slot) = &mut s.slot {
            slot.frame.take();
        }
        self.1.notify_all();
    }
    fn fail(&self, error: Error) -> Error {
        let mut s = self.lock();
        if s.error.is_none() {
            super::debug_trace(|| {
                format!(
                    "owner-first-failure error={error:?} stopping={} replaced={} consumer={:?}",
                    s.stopping,
                    s.replaced,
                    s.slot
                        .as_ref()
                        .map(|slot| (slot.id, slot.delivery, slot.active, slot.closing))
                )
            });
        }
        let first = *s.error.get_or_insert(error);
        if let Some(slot) = &mut s.slot {
            slot.frame.take();
        }
        self.1.notify_all();
        first
    }
    fn retire(s: &mut State, retirement: Retirement) {
        if let Some(slot) = s.slot.take() {
            slot.retired.store(
                match retirement {
                    Retirement::Paused => 1,
                    Retirement::OwnerEnded => 2,
                },
                Ordering::Release,
            );
        }
    }
}
#[derive(Clone)]
pub(crate) struct Stop(Arc<Shared>);
impl Stop {
    pub(crate) fn request(&self) {
        self.0.stop();
    }
}

/// Retain at selection/session scope, independently of any preview or recorder
/// consumer. UI joins only a finished worker. Java retains service authority
/// independently of the native SDK join. There is no timed resource release.
pub(crate) struct Owner {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Completion>>,
    completion: Option<Completion>,
}
impl Owner {
    #[cfg(target_os = "android")]
    pub(crate) fn claim(grant: super::projection::Grant) -> Result<Self> {
        Self::spawn(move || super::projection::Capture::claim(grant))
    }
    fn spawn<D: Device + 'static>(
        factory: impl FnOnce() -> super::Result<D> + Send + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Shared(
            Mutex::new(State {
                size: None,
                next: Some(1),
                slot: None,
                stopping: false,
                ended: false,
                error: None,
                replaced: 0,
            }),
            Condvar::new(),
        ));
        let context = shared.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-android-screen".into())
            .spawn(move || {
                // The device (including Drop's exact SDK cleanup acknowledgement)
                // lives inside this scope. No ended/retirement proof escapes first.
                let end = catch_unwind(AssertUnwindSafe(|| {
                    let mut device = factory().map_err(|e| context.fail(Error::Capture(e)))?;
                    let result = drive(&context, &mut device);
                    drop(device);
                    result
                }))
                .unwrap_or_else(|_| Err(context.fail(Error::Thread)));
                let mut s = context.lock();
                s.ended = true;
                Shared::retire(&mut s, Retirement::OwnerEnded);
                context.1.notify_all();
                Completion {
                    end,
                    actual_owner_thread_joined: false,
                    replaced: s.replaced,
                }
            })
            .map_err(|_| Error::Thread)?;
        Ok(Self {
            shared,
            thread: Some(thread),
            completion: None,
        })
    }
    pub(crate) fn stop_control(&self) -> Stop {
        Stop(self.shared.clone())
    }
    pub(crate) fn wait_prepared(&self, deadline: Instant) -> Result<Option<(u32, u32)>> {
        let mut s = self.shared.lock();
        loop {
            if let Some(error) = s.error {
                return Err(error);
            }
            if s.stopping || s.ended {
                return Err(Error::Stopped);
            }
            if let Some(size) = s.size {
                return Ok(Some(size));
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return Ok(None);
            };
            s = self
                .shared
                .1
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
    pub(crate) fn acquire(&self, delivery: Delivery) -> Result<Consumer> {
        self.lease(delivery, true)
    }
    pub(crate) fn reserve(&self, delivery: Delivery) -> Result<Consumer> {
        self.lease(delivery, false)
    }
    fn lease(&self, delivery: Delivery, active: bool) -> Result<Consumer> {
        let mut s = self.shared.lock();
        if let Some(error) = s.error {
            return Err(error);
        }
        if s.stopping || s.ended {
            return Err(Error::Stopped);
        }
        if s.size.is_none() {
            return Err(Error::Preparing);
        }
        if s.slot.is_some() {
            return Err(Error::Busy);
        }
        let id = s.next.ok_or(Error::Generation)?;
        s.next = id.checked_add(1);
        let retired = Arc::new(AtomicU8::new(0));
        s.slot = Some(Slot {
            id,
            delivery,
            active,
            closing: false,
            frame: None,
            retired: retired.clone(),
            #[cfg(all(target_os = "android", debug_assertions))]
            pressure: Pressure::default(),
        });
        self.shared.1.notify_all();
        Ok(Consumer {
            shared: self.shared.clone(),
            id,
            retired,
        })
    }
    pub(crate) fn request_close(&self) {
        self.shared.stop();
    }
    pub(crate) fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub(crate) fn join(&mut self) -> Completion {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            let mut out = thread.join().unwrap_or_else(|_| Completion {
                end: Err(self.shared.fail(Error::Thread)),
                actual_owner_thread_joined: false,
                replaced: self.shared.lock().replaced,
            });
            // Even a panicked thread has actually been joined at this point.
            out.actual_owner_thread_joined = true;
            let mut s = self.shared.lock();
            s.ended = true;
            Shared::retire(&mut s, Retirement::OwnerEnded);
            self.shared.1.notify_all();
            self.completion = Some(out);
        }
        self.completion
            .expect("Owner always retains its join result")
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.join();
    }
}

/// Not Clone: one exact consumer lease. Dropping requests retirement; the slot
/// remains busy until the worker's pause/drain or complete SDK cleanup returns.
pub(crate) struct Consumer {
    shared: Arc<Shared>,
    id: u64,
    retired: Arc<AtomicU8>,
}
impl Consumer {
    /// The existing consumer wait wakes for cancellation. Reserving a lease
    /// does not start capture; only reaching the scheduled Start activates it.
    pub(crate) fn begin_at(&mut self, start: Instant, deadline: Instant) -> Result<bool> {
        let mut s = self.shared.lock();
        loop {
            if let Some(error) = s.error {
                return Err(error);
            }
            if s.stopping || s.ended {
                return Err(Error::Stopped);
            }
            let slot = s
                .slot
                .as_mut()
                .filter(|slot| slot.id == self.id && !slot.closing)
                .ok_or(Error::Released)?;
            if slot.active {
                return Ok(true);
            }
            let now = Instant::now();
            if now >= start {
                slot.active = true;
                self.shared.1.notify_all();
                return Ok(true);
            }
            let Some(left) = deadline.min(start).checked_duration_since(now) else {
                return Ok(false);
            };
            s = self
                .shared
                .1
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
    pub(crate) fn next(&mut self, deadline: Instant) -> Result<Option<Frame>> {
        let mut s = self.shared.lock();
        loop {
            if let Some(error) = s.error {
                return Err(error);
            }
            if s.stopping || s.ended {
                return Err(Error::Stopped);
            }
            let slot = s
                .slot
                .as_mut()
                .filter(|slot| slot.id == self.id && !slot.closing)
                .ok_or(Error::Released)?;
            if let Some(frame) = slot.frame.take() {
                #[cfg(all(target_os = "android", debug_assertions))]
                {
                    slot.pressure.taken = slot.pressure.taken.saturating_add(1);
                    slot.pressure.taken_at = Some(Instant::now());
                    slot.pressure.pending_at = None;
                }
                return Ok(Some(frame));
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return Ok(None);
            };
            s = self
                .shared
                .1
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
    pub(crate) fn request_close(&self) {
        let mut s = self.shared.lock();
        if let Some(slot) = s.slot.as_mut().filter(|slot| slot.id == self.id) {
            slot.closing = true;
            slot.frame.take();
            self.shared.1.notify_all();
        }
    }
    pub(crate) fn retirement(&self) -> Option<Retirement> {
        match self.retired.load(Ordering::Acquire) {
            1 => Some(Retirement::Paused),
            2 => Some(Retirement::OwnerEnded),
            _ => None,
        }
    }
    pub(crate) fn retired_cleanly(&self) -> bool {
        self.retirement().is_some() && self.shared.lock().error.is_none()
    }
    /// A timeout is only a wait result, never permission to replace the owner.
    pub(crate) fn wait_retired(&self, deadline: Instant) -> Option<Retirement> {
        let mut s = self.shared.lock();
        loop {
            if let Some(proof) = self.retirement() {
                return Some(proof);
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            s = self
                .shared
                .1
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}
impl Drop for Consumer {
    fn drop(&mut self) {
        self.request_close();
    }
}

fn drive(shared: &Shared, device: &mut impl Device) -> Result<()> {
    {
        let mut s = shared.lock();
        s.size = Some(device.size());
        shared.1.notify_all();
    }
    let mut running = None;
    let mut preview_at: Option<Instant> = None;
    let result = (|| {
        loop {
            let desired = {
                let s = shared.lock();
                if s.stopping {
                    return Ok(());
                }
                s.slot
                    .as_ref()
                    .filter(|slot| !slot.closing && slot.active)
                    .map(|slot| slot.id)
            };
            if running != desired {
                if let Some(old) = running.take() {
                    device.pause().map_err(Error::Capture)?;
                    let mut s = shared.lock();
                    if s.slot.as_ref().is_some_and(|slot| slot.id == old) {
                        Shared::retire(&mut s, Retirement::Paused);
                        shared.1.notify_all();
                    }
                    // Re-read commands after the SDK call; never act on an old
                    // desired consumer while a stop/release raced the pause.
                    continue;
                }
                if let Some(id) = desired {
                    let qualified = shared
                        .lock()
                        .slot
                        .as_ref()
                        .is_some_and(|slot| slot.id == id && slot.delivery.qualified());
                    if qualified {
                        device.start_qualified()
                    } else {
                        device.start()
                    }
                    .map_err(Error::Capture)?;
                    running = Some(id);
                    continue;
                }
            }
            if let Some(id) = running {
                let delivery = {
                    let s = shared.lock();
                    if s.stopping
                        || s.slot
                            .as_ref()
                            .is_none_or(|slot| slot.id != id || slot.closing)
                    {
                        continue;
                    }
                    let preview = s
                        .slot
                        .as_ref()
                        .is_some_and(|slot| slot.delivery == Delivery::Preview);
                    if preview {
                        if let Some(left) =
                            preview_at.and_then(|at| at.checked_duration_since(Instant::now()))
                        {
                            drop(
                                shared
                                    .1
                                    .wait_timeout(s, left)
                                    .unwrap_or_else(|e| e.into_inner()),
                            );
                            continue;
                        }
                    }
                    s.slot.as_ref().unwrap().delivery
                };
                // Java holds at most one Image; next returns only after the
                // existing Rust Image read/close and exact Java acknowledgement.
                #[cfg(all(target_os = "android", debug_assertions))]
                let acquire_at = Instant::now();
                let frame = if delivery == Delivery::Preview {
                    let frame = device.preview(50);
                    preview_at = Some(Instant::now() + Duration::from_millis(200));
                    frame
                } else if delivery.qualified() {
                    device.next_qualified(50)
                } else {
                    device.next(50)
                }
                .map_err(Error::Capture)?;
                #[cfg(all(target_os = "android", debug_assertions))]
                let acquire_us = acquire_at.elapsed().as_micros();
                if let Some(frame) = frame {
                    if delivery.qualified()
                        && frame
                            .ready
                            .is_none_or(|stamp| stamp.raw_image_ns() != frame.timestamp_ns)
                    {
                        return Err(Error::Capture(super::Error::Clock));
                    }
                    let mut s = shared.lock();
                    if s.stopping {
                        continue;
                    }
                    let Some(slot) = s
                        .slot
                        .as_mut()
                        .filter(|slot| slot.id == id && !slot.closing)
                    else {
                        continue;
                    };
                    let replaced = slot.frame.is_some();
                    #[cfg(all(target_os = "android", debug_assertions))]
                    {
                        slot.pressure.max_acquire_us = slot.pressure.max_acquire_us.max(acquire_us);
                    }
                    if replaced && slot.delivery.ordered() {
                        #[cfg(all(target_os = "android", debug_assertions))]
                        super::debug_trace(|| {
                            let now = Instant::now();
                            format!(
                                "owner-pressure published={} taken={} pending_us={:?} since_take_us={:?} acquire_us={} max_acquire_us={}",
                                slot.pressure.published,
                                slot.pressure.taken,
                                slot.pressure
                                    .pending_at
                                    .map(|at| now.duration_since(at).as_micros()),
                                slot.pressure
                                    .taken_at
                                    .map(|at| now.duration_since(at).as_micros()),
                                acquire_us,
                                slot.pressure.max_acquire_us
                            )
                        });
                        return Err(Error::Full);
                    }
                    slot.frame = Some(frame);
                    #[cfg(all(target_os = "android", debug_assertions))]
                    {
                        slot.pressure.published = slot.pressure.published.saturating_add(1);
                        slot.pressure.pending_at = Some(Instant::now());
                    }
                    if replaced {
                        s.replaced = s.replaced.saturating_add(1);
                    }
                    shared.1.notify_all();
                }
            } else {
                device.check().map_err(Error::Capture)?;
                let mut s = shared.lock();
                // A consumer canceled before start needs no SDK pause, but only
                // this worker may acknowledge and vacate its exact slot.
                if s.slot.as_ref().is_some_and(|slot| slot.closing) {
                    Shared::retire(&mut s, Retirement::Paused);
                    shared.1.notify_all();
                }
                if !s.stopping && s.slot.as_ref().is_none_or(|slot| !slot.active) {
                    // Main callbacks fence Java state, not this Condvar. Poll
                    // only that state while detached; commands wake immediately.
                    drop(
                        shared
                            .1
                            .wait_timeout(s, Duration::from_millis(250))
                            .unwrap_or_else(|e| e.into_inner()),
                    );
                }
            }
        }
    })();
    result.map_err(|error| shared.fail(error))
}

#[cfg(test)]
#[path = "../../../../../tests/android-projection/owner_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "owner/ui_fixture.rs"]
pub(crate) mod ui_fixture;
