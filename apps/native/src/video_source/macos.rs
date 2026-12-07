//! Private AVFoundation camera owner and explicitly marked original route.
//! Normal factories remain disabled pending actual Mac/SDK acceptance.
use super::Color;
use crate::video_encoder::Settings;
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
/// Diagnosis only: which timing check last rejected a camera frame. Shown
/// with the generic timing error; never changes a decision.
static TIME_FAULT: std::sync::Mutex<&'static str> = std::sync::Mutex::new("");
pub(crate) fn note_time_fault(reason: &'static str) {
    if let Ok(mut last) = TIME_FAULT.lock() {
        *last = reason;
    }
}
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn last_time_fault() -> &'static str {
    TIME_FAULT.lock().map(|l| *l).unwrap_or("")
}
#[path = "macos/clock.rs"]
mod clock;
#[path = "macos/color.rs"]
mod color;
#[cfg(test)]
#[path = "macos/color_tests.rs"]
mod color_tests;
pub(crate) use clock::{Stamp, time_bounds_ns};
#[cfg(test)]
#[path = "macos/clock_tests.rs"]
mod clock_tests;
#[path = "macos/frame.rs"]
mod frame;
#[cfg(test)]
#[path = "macos/managed_test_source.rs"]
pub(crate) mod managed_test_source;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "macos/native_clock.rs"]
mod native_clock;
#[cfg(target_os = "ios")]
pub(crate) use native_clock::Clock as SyncClock;
#[cfg(target_os = "ios")]
pub(crate) use ffi::ClockObject as SyncClockObject;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[path = "macos/original.rs"]
mod original;
#[cfg(test)]
#[path = "macos/original_tests.rs"]
pub(crate) mod original_tests;
#[path = "macos/scoped.rs"]
#[cfg(any(target_os = "macos", test))]
mod scoped;
#[path = "macos/source.rs"]
mod source;
#[cfg(test)]
#[path = "macos/source_tests.rs"]
mod source_tests;
use frame::Pool;
pub(crate) use frame::{Layout, Read, Time};
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "macos/ffi.rs"]
mod ffi;
#[cfg(target_os = "ios")]
#[path = "macos/ios.rs"]
mod ios;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "macos/native.rs"]
mod native;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    Permission,
    Busy,
    Format,
    Time,
    Changed,
    Timeout,
    State,
    Thread,
    Loss,
    Platform(&'static str, i32),
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Preparing,
    Prepared,
    Running,
    Closing,
    Ended(Result<()>),
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.encode_utf16().count() <= 4096 && !id.chars().any(char::is_control)
}
struct Permit(Arc<AtomicBool>);
impl Permit {
    fn acquire(occupied: Arc<AtomicBool>) -> Result<Self> {
        occupied
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Busy)?;
        Ok(Self(occupied))
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
pub(super) struct Callback(Arc<Pool>, Option<Admission>);
pub(super) type Admission = Arc<dyn Fn() -> Result<()> + Send + Sync>;
impl Callback {
    pub(super) fn with_admission(mut self, admission: Admission) -> Self {
        self.1 = Some(admission);
        self
    }
    fn admitted(&self) -> Result<()> {
        self.1.as_ref().map_or(Ok(()), |check| check())
    }
    fn copy(&self, out: &mut [u8], copy: impl FnOnce(&mut [u8]) -> Result<Color>) -> Result<Color> {
        self.admitted()?;
        let color = copy(out)?;
        self.admitted()?;
        Ok(color)
    }
    fn original(&self) -> bool {
        self.0.ordered()
    }
    #[cfg(test)]
    pub(super) fn original_running(&self) -> bool {
        self.original() && self.0.phase() == Phase::Running
    }
    #[cfg(test)]
    pub(super) fn diagnostic_phase(&self) -> Phase {
        self.0.phase()
    }
    pub(super) fn fill_original(
        &self,
        at: Stamp,
        duration: Time,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        self.admitted()?;
        self.0
            .fill_original(at, duration, |out| self.copy(out, copy))
    }
    fn fill(&self, at: Time, copy: impl FnOnce(&mut [u8]) -> Result<Color>) -> Result<bool> {
        self.admitted()?;
        self.0.fill(at, |out| self.copy(out, copy))
    }
    pub(super) fn fill_timed(
        &self,
        at: Stamp,
        copy: impl FnOnce(&mut [u8]) -> Result<Color>,
    ) -> Result<bool> {
        self.admitted()?;
        self.0.fill_timed(at, |out| self.copy(out, copy))
    }
    pub(super) fn fail(&self, error: Error) {
        self.0.fail(error);
    }
    fn dropped(&self) {
        if let Err(error) = self.admitted() {
            self.0.fail(error);
        } else {
            self.0.reported_drop();
        }
    }
}

// Native objects are constructed and retired on the owned source thread.
// Only Callback/owned Rust frame leases may cross to the serial SDK queue.
pub(super) trait Registration: 'static {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()>;
    fn check(&mut self) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn detach_and_drain(&mut self) -> Result<()>;
}
struct Registered<B: Registration> {
    native: Option<B>,
    pool: Arc<Pool>,
}
impl<B: Registration> Registered<B> {
    fn retire(&mut self) -> Result<()> {
        self.pool.stop_admission();
        let Some(native) = self.native.take() else {
            return Ok(());
        };
        let mut native = std::mem::ManuallyDrop::new(native);
        if let Err(error) = native.stop().and_then(|_| native.detach_and_drain()) {
            // No proof of quiescence: retain the exact native registration and
            // delegate forever. Owner keeps the process permit after its join.
            return Err(error);
        }
        self.pool.quiesced();
        drop(std::mem::ManuallyDrop::into_inner(native));
        Ok(())
    }
}
impl<B: Registration> Drop for Registered<B> {
    fn drop(&mut self) {
        let _ = self.retire();
    }
}
type Wake = Arc<dyn Fn() + Send + Sync>;
#[derive(Default)]
struct Gate {
    stopped: bool,
    started: bool,
}
#[derive(Default)]
struct Stop {
    requested: Mutex<Gate>,
    wake: Condvar,
}
impl Stop {
    fn request(&self) {
        self.requested
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stopped = true;
        self.wake.notify_all();
    }
    fn requested(&self) -> bool {
        self.requested
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stopped
    }
    fn start(&self) -> Result<()> {
        let mut gate = self.requested.lock().map_err(|_| Error::State)?;
        if gate.stopped || gate.started {
            return Err(Error::State);
        }
        gate.started = true;
        self.wake.notify_all();
        Ok(())
    }
    fn wait_start(&self) -> bool {
        let mut gate = self.requested.lock().unwrap_or_else(|e| e.into_inner());
        while !gate.stopped && !gate.started {
            gate = self.wake.wait(gate).unwrap_or_else(|e| e.into_inner());
        }
        !gate.stopped
    }
    fn wait(&self) {
        let guard = self.requested.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.stopped {
            drop(
                self.wake
                    .wait_timeout(guard, Duration::from_millis(50))
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    }
}
struct Completion {
    result: Result<()>,
    quiesced: bool,
}
fn run<B: Registration>(
    native: B,
    id: &str,
    layout: Layout,
    pool: Arc<Pool>,
    stop: Arc<Stop>,
    deferred: bool,
) -> Completion {
    let mut registration = Registered {
        native: Some(native),
        pool: pool.clone(),
    };
    let result = (|| {
        if stop.requested() {
            return Ok(());
        }
        let native = registration.native.as_mut().ok_or(Error::State)?;
        native.prepare(id, layout, Callback(pool.clone(), None))?;
        if stop.requested() {
            return Ok(());
        }
        native.check()?;
        if let Err(error) = pool.prepare() {
            return if stop.requested() { Ok(()) } else { Err(error) };
        }
        if !stop.wait_start() {
            return pool.health(Instant::now());
        }
        // No prepared polling timer. Re-read exact device/format/permission
        // after the user's start command before calling the SDK start method.
        if deferred {
            native.check()?;
        }
        if stop.requested() {
            return Ok(());
        }
        if let Err(error) = pool.begin() {
            return if stop.requested() { Ok(()) } else { Err(error) };
        }
        native.start()?;
        native.check()?;
        if stop.requested() {
            return Ok(());
        }
        if let Err(error) = pool.arm() {
            return if stop.requested() { Ok(()) } else { Err(error) };
        }
        let started = Instant::now();
        while !stop.requested() {
            native.check()?;
            pool.health(started)?;
            stop.wait();
        }
        Ok(())
    })();
    if let Err(error) = result {
        pool.fail(error);
    }
    let retired = registration.retire();
    // A consumer may request join as soon as a callback closes the pool,
    // before this thread's next health check. Preserve that observed fault
    // after stop/drain instead of turning it into a successful retirement.
    let result = result.and_then(|()| pool.health(Instant::now()));
    Completion {
        result: retired.and(result),
        quiesced: retired.is_ok(),
    }
}

pub(crate) struct Owner {
    thread: Option<JoinHandle<Completion>>,
    stop: Arc<Stop>,
    pool: Arc<Pool>,
    permit: Option<Permit>,
}
impl Owner {
    #[cfg(test)]
    fn spawn_with<B: Registration>(
        id: String,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        create: impl FnOnce() -> B + Send + 'static,
    ) -> Result<Self> {
        Self::spawn_inner(id, settings, occupied, create, true, None, false)
    }
    fn prepare_with<B: Registration>(
        id: String,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        create: impl FnOnce() -> B + Send + 'static,
        wake: Wake,
    ) -> Result<Self> {
        Self::spawn_inner(id, settings, occupied, create, false, Some(wake), false)
    }
    fn prepare_original_with<B: Registration>(
        id: String,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        create: impl FnOnce() -> B + Send + 'static,
        wake: Wake,
    ) -> Result<Self> {
        Self::spawn_inner(id, settings, occupied, create, false, Some(wake), true)
    }
    fn spawn_inner<B: Registration>(
        id: String,
        settings: Settings,
        occupied: Arc<AtomicBool>,
        create: impl FnOnce() -> B + Send + 'static,
        immediate: bool,
        wake: Option<Wake>,
        ordered: bool,
    ) -> Result<Self> {
        if !valid_id(&id) {
            return Err(Error::Input);
        }
        let layout = Layout::new(settings)?;
        let permit = Permit::acquire(occupied)?;
        let pool = Pool::with_mode(layout, wake, ordered)?;
        let stop = Arc::new(Stop::default());
        if immediate {
            stop.start()?;
        }
        let (worker_pool, worker_stop) = (pool.clone(), stop.clone());
        let thread = thread::Builder::new()
            .name(
                if cfg!(target_os = "ios") {
                    "localtake-ios-camera"
                } else {
                    "localtake-mac-camera"
                }
                .into(),
            )
            .spawn(move || {
                struct Finished(Arc<Pool>);
                impl Drop for Finished {
                    fn drop(&mut self) {
                        self.0.notify();
                    }
                }
                let _finished = Finished(worker_pool.clone());
                run(create(), &id, layout, worker_pool, worker_stop, !immediate)
            })
            .map_err(|_| Error::Thread)?;
        Ok(Self {
            thread: Some(thread),
            stop,
            pool,
            permit: Some(permit),
        })
    }
    pub(crate) fn latest(&self) -> Option<Read> {
        self.pool.take()
    }
    pub(crate) fn start(&self) -> Result<()> {
        if self.pool.phase() != Phase::Prepared {
            return Err(Error::State);
        }
        self.stop.start()
    }
    pub(crate) fn phase(&self) -> Phase {
        self.pool.phase()
    }
    pub(crate) fn request_stop(&self) {
        self.stop.request();
        self.pool.stop_admission();
    }
    pub(crate) fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub(crate) fn join(&mut self) -> Result<()> {
        self.request_stop();
        let Some(thread) = self.thread.take() else {
            return match self.pool.phase() {
                Phase::Ended(result) => result,
                _ => Err(Error::State),
            };
        };
        let completion = thread.join().unwrap_or(Completion {
            result: Err(Error::Thread),
            quiesced: false,
        });
        if completion.quiesced {
            self.permit.take();
        } else if let Some(permit) = self.permit.take() {
            std::mem::forget(permit);
        }
        self.pool.end(completion.result);
        completion.result
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.join();
    }
}

#[cfg(target_os = "macos")]
fn prepare(
    id: String,
    settings: Settings,
    origin: Instant,
    wake: Wake,
    ordered: bool,
    consent: Option<crate::video_source::admission::Admission>,
) -> Result<Owner> {
    use std::sync::OnceLock;
    static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    // Source-only entry, deliberately not called by Camera::factory/live_factory.
    if !crate::macos_microphone::camera_capture_preflight() {
        return Err(Error::Permission);
    }
    if Instant::now().checked_duration_since(origin).is_none() {
        return Err(Error::Time);
    }
    if let Some(consent) = &consent {
        consent.check().map_err(|_| Error::Changed)?;
    }
    let create = move || scoped::Registration::new(native::Native::new(origin), consent);
    let occupied = OCCUPIED
        .get_or_init(|| Arc::new(AtomicBool::new(false)))
        .clone();
    if ordered {
        return Owner::prepare_original_with(id, settings, occupied, create, wake);
    }
    Owner::prepare_with(id, settings, occupied, create, wake)
}
#[cfg(target_os = "macos")]
pub(crate) fn spawn_live(
    id: String,
    origin: Instant,
    settings: Settings,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    spawn_live_inner(id, origin, settings, None)
}
#[cfg(target_os = "macos")]
pub(crate) fn spawn_live_scoped(
    id: String,
    origin: Instant,
    settings: Settings,
    consent: crate::video_source::admission::Admission,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    spawn_live_inner(id, origin, settings, Some(consent))
}
#[cfg(target_os = "macos")]
fn spawn_live_inner(
    id: String,
    origin: Instant,
    settings: Settings,
    consent: Option<crate::video_source::admission::Admission>,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    if !valid_id(&id) {
        return Err(super::Error::Input);
    }
    if let Some(consent) = &consent {
        consent.check()?;
    }
    super::Source::spawn_live(origin, settings, move |control| {
        let _stop_guard = consent.as_ref().map(|a| a.watch_source(&control));
        if let Some(consent) = &consent {
            consent.check()?;
        }
        source::run(control, move |wake| {
            prepare(id, settings, origin, wake, false, consent)
        })
    })
}
#[cfg(target_os = "macos")]
pub(crate) fn spawn(
    id: String,
    plan: localtake_native_core::PreparedTake,
    settings: Settings,
    frames: crate::video_worker::Input,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    if !valid_id(&id) {
        return Err(super::Error::Input);
    }
    spawn_inner(id, plan, settings, frames, None)
}
#[cfg(target_os = "macos")]
pub(crate) fn spawn_scoped(
    id: String,
    plan: localtake_native_core::PreparedTake,
    settings: Settings,
    frames: crate::video_worker::Input,
    consent: crate::video_source::admission::Admission,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    spawn_inner(id, plan, settings, frames, Some(consent))
}
#[cfg(target_os = "macos")]
fn spawn_inner(
    id: String,
    plan: localtake_native_core::PreparedTake,
    settings: Settings,
    frames: crate::video_worker::Input,
    consent: Option<crate::video_source::admission::Admission>,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    if !valid_id(&id) {
        return Err(super::Error::Input);
    }
    if let Some(consent) = &consent {
        consent.check()?;
    }
    frames.validate_macos_camera_binding(&plan, settings)?;
    let origin = plan.origin();
    super::Source::spawn(plan, settings, frames, move |control| {
        let _stop_guard = consent.as_ref().map(|a| a.watch_source(&control));
        if let Some(consent) = &consent {
            consent.check()?;
        }
        original::run(control, move |wake| {
            prepare(id, settings, origin, wake, true, consent)
        })
    })
}
/// Reuses the existing Source adapter and bounded owner; creates the native
/// registration on that owner, never on the UI or SDK callback queue.
pub(super) fn spawn_live_with<B: Registration>(
    id: String,
    origin: Instant,
    settings: Settings,
    occupied: Arc<AtomicBool>,
    create: impl FnOnce() -> B + Send + 'static,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    if !valid_id(&id) {
        return Err(super::Error::Input);
    }
    super::Source::spawn_live(origin, settings, move |control| {
        source::run(control, move |wake| {
            Owner::prepare_with(id, settings, occupied, create, wake)
        })
    })
}
/// Ordered camera path shared by the private Apple adapters. The worker must
/// already be prepared for this exact take, settings and clock origin.
pub(super) fn spawn_original_with<B: Registration>(
    id: String,
    plan: localtake_native_core::PreparedTake,
    settings: Settings,
    frames: crate::video_worker::Input,
    occupied: Arc<AtomicBool>,
    create: impl FnOnce() -> B + Send + 'static,
) -> super::Result<(super::Source, tokio::sync::watch::Receiver<super::State>)> {
    if !valid_id(&id) {
        return Err(super::Error::Input);
    }
    frames.validate_macos_camera_binding(&plan, settings)?;
    super::Source::spawn(plan, settings, frames, move |control| {
        original::run(control, move |wake| {
            Owner::prepare_original_with(id, settings, occupied, create, wake)
        })
    })
}
#[cfg(target_os = "ios")]
pub(super) fn ios_registration(
    origin: Instant,
    orientation: super::ios::orientation::Orientation,
) -> impl Registration {
    native::Native::new_ios(origin, orientation)
}
#[cfg(test)]
#[path = "macos/tests.rs"]
mod tests;
