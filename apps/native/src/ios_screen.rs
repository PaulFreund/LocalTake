//! One explicit, volatile app-screen consent. The SDK owner's stop completion
//! and returning sample callbacks, rather than cancellation, release its lease.
//! No permission cache, media queue, original route or automatic resume.
use localtake_native_core::Lifecycle;
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};

#[cfg(target_os = "ios")]
mod native;
#[cfg(target_os = "ios")]
mod native_pixel;
#[cfg(target_os = "ios")]
pub(crate) use native::Capture;
mod borrowed;
pub(crate) mod frames;
pub(crate) mod live;
pub(crate) mod normal;
mod original;
mod sample_kind;
pub(crate) use original::input::Sample as OriginalSample;
pub(crate) use original::picture::Picture as OriginalPicture;
mod process;
pub(crate) mod room;
pub(crate) mod sck;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Busy,
    Interrupted,
    Unavailable,
    Platform,
    State,
    Thread,
    Sample,
    Format,
    Time,
    Loss,
    PixelStatus(i32),
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Starting,
    Running,
    Closing,
    // An SDK error cannot prove retirement. Keep this exact owner and lease.
    Retained(Error),
    Ended(Result<()>),
}

/// Construct only from an explicit app-screen action; construction is Rust-only.
/// Consumed by start, never cloned, serialized, restored or rebound on resume.
pub(crate) struct Consent {
    lifecycle: Lifecycle,
    generation: u64,
}
impl Consent {
    pub(crate) fn app_screen(lifecycle: Lifecycle) -> Result<Self> {
        let consent = Self {
            generation: lifecycle.interruption_count(),
            lifecycle,
        };
        consent.check()?;
        Ok(consent)
    }
    fn check(&self) -> Result<()> {
        if self.generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
        {
            Ok(())
        } else {
            Err(Error::Interrupted)
        }
    }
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reply {
    Pending,
    Done(Result<()>),
}
struct Life {
    start: Reply,
    stop: Option<Reply>,
    closing: bool,
    ended: bool,
    inflight: usize,
    original_copy: original::CopyState,
    fault: Option<Error>,
}
impl Life {
    fn close(&mut self, error: Option<Error>) {
        if self.ended {
            return;
        }
        self.closing = true;
        if let Some(error) = error {
            self.fault.get_or_insert(error);
        }
    }
    fn phase(&self) -> Phase {
        if self.ended {
            Phase::Ended(self.fault.map_or(Ok(()), Err))
        } else if let Some(Reply::Done(Err(error))) = self.stop {
            Phase::Retained(error)
        } else if self.closing {
            Phase::Closing
        } else if self.start == Reply::Done(Ok(())) {
            Phase::Running
        } else {
            Phase::Starting
        }
    }
}
type Wake = Arc<dyn Fn() + Send + Sync>;
struct Shared {
    consent: Consent,
    life: Mutex<Life>,
    wake: Wake,
    ordered: Option<Arc<frames::ordered::Port>>,
    room_closing: Option<Arc<AtomicBool>>,
}
impl Shared {
    fn active(&self) -> bool {
        self.check();
        self.lock().phase() == Phase::Running
    }
    fn lock(&self) -> MutexGuard<'_, Life> {
        match self.life.lock() {
            Ok(life) => life,
            Err(poisoned) => {
                let mut life = poisoned.into_inner();
                life.close(Some(Error::State));
                life
            }
        }
    }
    fn check(&self) {
        if self.room_is_closing() {
            self.close_life(None);
        }
        if let Err(error) = self.consent.check() {
            self.close_life(Some(error));
        }
        self.ordered_check();
    }
    fn room_is_closing(&self) -> bool {
        self.room_closing
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }
    fn close(&self, error: Option<Error>) {
        self.close_life(error);
        self.ordered_check();
        (self.wake)();
    }
}
#[derive(Clone)]
pub(super) struct Callbacks(Arc<Shared>);
impl Callbacks {
    fn started(&self, result: Result<()>) {
        {
            let mut life = self.0.lock();
            if life.start != Reply::Pending || life.ended {
                return;
            }
            life.start = Reply::Done(result);
            if let Err(error) = result {
                life.close(Some(error));
            }
            if let Some(port) = &self.0.ordered {
                port.set_video_admission(life.phase() == Phase::Running);
            }
        }
        self.0.check();
        (self.0.wake)();
    }
    fn stopped(&self, result: Result<()>) {
        {
            let mut life = self.0.lock();
            if life.stop != Some(Reply::Pending) || life.ended {
                return;
            }
            life.stop = Some(Reply::Done(result));
            if let Err(error) = result {
                life.close(Some(error));
            }
        }
        (self.0.wake)();
    }
    /// The closure is called only for an admitted video callback. Audio and
    /// unknown kinds never reach borrowed sample data. At most one video copy
    /// can be in flight; concurrent callbacks are lossy live input, not originals.
    fn sample(&self, kind: isize, failed: bool, video: impl FnOnce() -> Result<()>) -> bool {
        if self.0.ordered.is_some() {
            return self.sample_ordered(kind, failed, video);
        }
        if failed {
            self.0.close(Some(Error::Platform));
            return false;
        }
        match kind {
            1 | 2 => return false, // ReplayKit app audio and microphone audio.
            0 => {}
            _ => {
                self.0.close(Some(Error::Sample));
                return false;
            }
        }
        self.0.check();
        {
            let mut life = self.0.lock();
            if life.phase() != Phase::Running || life.inflight != 0 {
                return false;
            }
            life.inflight = 1;
        }
        struct Flight(Arc<Shared>);
        impl Drop for Flight {
            fn drop(&mut self) {
                self.0.lock().inflight -= 1;
                (self.0.wake)();
            }
        }
        let _flight = Flight(self.0.clone());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(video));
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => self.0.close(Some(error)),
            Err(_) => self.0.close(Some(Error::State)),
        }
        self.0.check();
        self.0.lock().phase() == Phase::Running
    }
}

/// All methods and destruction run on the same owning thread. start/stop may
/// invoke their Rust callbacks synchronously; no shared mutex is held then.
trait Backend {
    fn start(&mut self, callbacks: Callbacks) -> Result<()>;
    fn ordered_port(&self) -> Option<Arc<frames::ordered::Port>> {
        None
    }
    fn start_ordered(
        &mut self,
        callbacks: Callbacks,
        _port: &Arc<frames::ordered::Port>,
        _sdk: &Permit,
        _media: Option<&Permit>,
    ) -> Result<()> {
        self.start(callbacks)
    }
    fn pump(&mut self) -> Result<()> {
        Ok(())
    }
    /// SCK closes its port only after its own admitted callbacks return.
    fn owns_ordered_drain(&self) -> bool {
        false
    }
    fn check(&self) -> Result<()>;
    fn stop(&mut self, callbacks: Callbacks);
}
struct Owner<B: Backend> {
    backend: Option<B>,
    shared: Arc<Shared>,
    permit: Option<Permit>,
}
impl<B: Backend> Owner<B> {
    fn start(consent: Consent, occupied: Arc<AtomicBool>, backend: B, wake: Wake) -> Result<Self> {
        Self::start_with(consent, occupied, backend, wake, None, None, None)
    }
    fn start_with(
        consent: Consent,
        occupied: Arc<AtomicBool>,
        backend: B,
        wake: Wake,
        ordered: Option<Arc<frames::ordered::Port>>,
        room_closing: Option<Arc<AtomicBool>>,
        media: Option<&Permit>,
    ) -> Result<Self> {
        consent.check()?;
        let permit = Permit::acquire(occupied)?;
        let shared = Arc::new(Shared {
            consent,
            wake,
            ordered,
            room_closing,
            life: Mutex::new(Life {
                start: Reply::Pending,
                stop: None,
                closing: false,
                ended: false,
                inflight: 0,
                original_copy: original::CopyState::Empty,
                fault: None,
            }),
        });
        let mut owner = Self {
            backend: Some(backend),
            shared,
            permit: Some(permit),
        };
        // Err promises that the SDK start was never invoked, hence no SDK
        // retirement is owed. A reported asynchronous failure still needs stop.
        let callbacks = Callbacks(owner.shared.clone());
        let started = if let Some(port) = &owner.shared.ordered {
            owner.backend.as_mut().unwrap().start_ordered(
                callbacks,
                port,
                owner.permit.as_ref().unwrap(),
                media,
            )
        } else {
            owner.backend.as_mut().unwrap().start(callbacks)
        };
        if let Err(error) = started {
            owner.shared.lock().ended = true;
            return Err(error);
        }
        Ok(owner)
    }
    fn poll(&mut self) -> Phase {
        let ended = {
            let life = self.shared.lock();
            life.ended.then(|| life.phase())
        };
        if let Some(phase) = ended {
            return phase;
        }
        if let Err(error) = self.backend.as_mut().unwrap().pump() {
            self.shared.close(Some(error));
        }
        self.shared.check();
        let running = self.shared.lock().phase() == Phase::Running;
        if running && let Err(error) = self.backend.as_ref().unwrap().check() {
            self.shared.close(Some(error));
        }
        let stop = {
            let mut life = self.shared.lock();
            if life.closing && life.start != Reply::Pending && life.stop.is_none() {
                life.stop = Some(Reply::Pending);
                true
            } else {
                false
            }
        };
        if stop {
            self.backend
                .as_mut()
                .unwrap()
                .stop(Callbacks(self.shared.clone()));
        }
        let drained = self.ordered_drained();
        let ended = {
            let mut life = self.shared.lock();
            if life.stop == Some(Reply::Done(Ok(()))) && life.inflight == 0 && drained {
                life.ended = true;
            }
            life.ended
        };
        if ended {
            // Native destruction precedes releasing the process-wide permit.
            self.backend.take();
            self.permit.take();
        }
        self.shared.lock().phase()
    }
}
impl<B: Backend> Drop for Owner<B> {
    fn drop(&mut self) {
        self.shared.close(None);
        // The native registry keeps normal pending retirement alive. If that
        // registry is destroyed exceptionally, do not free an unretired SDK
        // owner or admit another recorder. Late closures own only Arc state.
        if !self.shared.lock().ended {
            if let Some(backend) = self.backend.take() {
                std::mem::forget(backend);
            }
            if let Some(permit) = self.permit.take() {
                std::mem::forget(permit);
            }
        }
    }
}

#[cfg(test)]
mod tests;
