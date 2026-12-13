//! Shared Apple AudioQueue engine for the existing room-owned playback worker. The output
//! callback only returns one of three known buffer indices; worker copies PCM.
use super::{Output, Position, RATE, Result, Signal};
use crate::audio_source::{macos_queue_events as events, macos_queue_ffi as ffi};
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded};
use std::{
    ptr,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
#[path = "playback_macos/native.rs"]
mod native;
#[cfg(target_os = "macos")]
pub(super) fn open(
    signal: Arc<Signal>,
    chosen: Option<(String, String)>,
) -> Result<Box<dyn Output>> {
    native::open(signal, chosen)
}
#[cfg(target_os = "ios")]
#[path = "playback_macos/ios.rs"]
mod ios;
#[cfg(target_os = "ios")]
pub(super) fn open_ios(signal: Arc<Signal>) -> Result<Box<dyn Output>> {
    ios::open(signal)
}

const BUFFERS: usize = 3;
/// 13.3 ms per buffer. The worker refills a returned buffer at once, so the
/// queue stays full: three buffers are the live output delay (40 ms; 60 ms
/// with 20 ms buffers until 03.12.).
const FRAMES: usize = 640;
const BYTES: usize = FRAMES * 8;
const OWNED: u8 = 0;
const QUEUED: u8 = 1;
const FREE: u8 = 2;
const CANCELLED: &str = "Audioausgabe abgebrochen.";
const INVALID: &str = "Audioausgabepuffer ungültig.";
const ROUTE: &str = "Audioausgang geändert. Ausgang prüfen und bewusst erneut einschalten.";
const RELEASE: &str =
    "Audioausgabe nicht bestätigt freigegeben. Weitere Ausgabestarts sind gesperrt.";
static EVENTS: events::Slot = events::Slot::new();
extern "C" fn changed(context: *mut std::ffi::c_void, queue: *mut ffi::Queue, property: u32) {
    EVENTS.notify(context, queue, property);
}
fn format() -> ffi::StreamFormat {
    ffi::StreamFormat {
        sample_rate: f64::from(RATE),
        format: u32::from_be_bytes(*b"lpcm"),
        flags: 9,
        bytes_per_packet: 8,
        frames_per_packet: 1,
        bytes_per_frame: 8,
        channels: 2,
        bits: 32,
        reserved: 0,
    }
}
// SAFETY: only the worker may write an owned SDK buffer of this readable/writable
// extent. Callback code never dereferences a buffer or accesses its PCM.
unsafe fn fill(buffer: *mut ffi::QueueBuffer, mono: &[f32]) -> Result<()> {
    if mono.len() != FRAMES || mono.iter().any(|v| !v.is_finite()) {
        return Err(INVALID);
    }
    let buffer = unsafe { buffer.as_mut() }.ok_or(INVALID)?;
    if buffer.capacity as usize != BYTES
        || buffer.data.is_null()
        || !buffer.descriptions.is_null()
        || buffer.description_capacity != 0
        || buffer.description_count != 0
    {
        return Err(INVALID);
    }
    let bytes = unsafe { std::slice::from_raw_parts_mut(buffer.data.cast::<u8>(), BYTES) };
    for (out, sample) in bytes.chunks_exact_mut(8).zip(mono) {
        let value = sample.clamp(-1., 1.).to_le_bytes();
        out[..4].copy_from_slice(&value);
        out[4..].copy_from_slice(&value);
    }
    buffer.byte_size = BYTES as u32;
    Ok(())
}
struct Callback {
    signal: Arc<Signal>,
    token: events::Token<'static>,
    open: AtomicBool,
    error: AtomicU8,
    buffers: [AtomicPtr<ffi::QueueBuffer>; BUFFERS],
    state: [AtomicU8; BUFFERS],
    free: Sender<usize>,
    /// When the queue last returned a fully consumed buffer (since `origin`).
    origin: Instant,
    returned_us: AtomicU64,
}
impl Callback {
    fn new(signal: Arc<Signal>, token: events::Token<'static>) -> (Arc<Self>, Receiver<usize>) {
        let (free, receiver) = bounded(BUFFERS);
        (
            Arc::new(Self {
                signal,
                token,
                open: false.into(),
                error: 0.into(),
                buffers: std::array::from_fn(|_| AtomicPtr::new(ptr::null_mut())),
                state: std::array::from_fn(|_| AtomicU8::new(OWNED)),
                free,
                origin: Instant::now(),
                returned_us: AtomicU64::new(0),
            }),
            receiver,
        )
    }
    fn fail(&self, error: u8) {
        let _ = self
            .error
            .compare_exchange(0, error, Ordering::AcqRel, Ordering::Acquire);
        self.open.store(false, Ordering::Release);
    }
    fn check(&self) -> Result<()> {
        match self.error.load(Ordering::Acquire) {
            0 => (),
            2 => return Err(ROUTE),
            _ => return Err(INVALID),
        }
        self.token.check().map_err(|_| ROUTE)
    }
    fn returned(&self, queue: *mut ffi::Queue, buffer: *mut ffi::QueueBuffer) {
        if !self.open.load(Ordering::Acquire) || self.signal.stopped() {
            return;
        }
        if self.token.admit(queue).is_err() {
            self.fail(2);
            return;
        }
        let index = self
            .buffers
            .iter()
            .position(|b| !buffer.is_null() && b.load(Ordering::Acquire) == buffer);
        let Some(index) = index else {
            self.fail(1);
            return;
        };
        self.returned_us.store(
            self.origin.elapsed().as_micros() as u64,
            Ordering::Release,
        );
        if self.state[index]
            .compare_exchange(QUEUED, FREE, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
            || self.free.try_send(index).is_err()
        {
            self.fail(1);
        }
        // Wake the worker now instead of at its next 10 ms poll; a wake lost
        // between its check and its wait still ends at that poll.
        self.signal.notify();
    }
    fn close(&self) {
        self.open.store(false, Ordering::Release);
        self.token.close();
    }
}
trait Registration {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn raw_queue(&self) -> *mut ffi::Queue {
        ptr::null_mut()
    }
    // Even a constructor error with a partial queue must return an owner; report
    // that error from prepare so the common shutdown still disposes it.
    fn prepare(&mut self) -> Result<()>;
    fn buffer(&self, index: usize) -> *mut ffi::QueueBuffer;
    fn enqueue(&mut self, index: usize) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn drain(&self);
    fn stop(&mut self) -> Result<()>;
    fn dispose(&mut self) -> Result<()>;
    fn name(&self) -> Option<&str> {
        None
    }
    fn default_route_changed(&mut self, _after_error: bool) -> Result<bool> {
        Ok(false)
    }
    /// Report the actual stop/dispose/drain outcome before dropping or keeping
    /// the native registration. Only the iOS adapter owns a session receipt.
    fn released(&self, _confirmed: bool) {}
}
struct Render<R: Registration> {
    registration: Option<R>,
    callback: Arc<Callback>,
    free: Receiver<usize>,
    pending: Option<usize>,
    attempted_start: bool,
    closed: Option<Result<()>>,
    /// Frames handed to the queue, including the silent priming buffers.
    submitted: u64,
    position: Option<Position>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    clock: Option<QueueClock>,
}
impl<R: Registration> Render<R> {
    fn build(
        signal: Arc<Signal>,
        token: events::Token<'static>,
        create: impl FnOnce(Arc<Callback>) -> Result<R>,
    ) -> Result<Self> {
        if !signal.active() {
            token.close();
            return Err(CANCELLED);
        }
        let (callback, free) = Callback::new(signal, token);
        let registration = match create(callback.clone()) {
            Ok(r) => r,
            Err(e) => {
                callback.close();
                return Err(e);
            }
        };
        let mut render = Self {
            registration: Some(registration),
            callback,
            free,
            pending: None,
            attempted_start: false,
            closed: None,
            submitted: 0,
            position: None,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            clock: None,
        };
        if let Err(error) = render.prepare() {
            return render.close().and(Err(error));
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            render.clock = render
                .registration
                .as_ref()
                .and_then(|registration| QueueClock::new(registration.raw_queue()));
        }
        Ok(render)
    }
    fn active(&self) -> Result<()> {
        self.callback.check()?;
        if self.callback.signal.active() {
            Ok(())
        } else {
            Err(CANCELLED)
        }
    }
    fn prepare(&mut self) -> Result<()> {
        self.active()?;
        self.registration.as_mut().ok_or(INVALID)?.prepare()?;
        self.active()?;
        for index in 0..BUFFERS {
            let buffer = self.registration.as_ref().ok_or(INVALID)?.buffer(index);
            if buffer.is_null()
                || self.callback.buffers[..index]
                    .iter()
                    .any(|b| b.load(Ordering::Acquire) == buffer)
            {
                return Err(INVALID);
            }
            self.callback.buffers[index].store(buffer, Ordering::Release);
        }
        self.callback.open.store(true, Ordering::Release);
        for index in 0..BUFFERS {
            self.submit(index, &[0.; FRAMES])?;
        }
        self.active()?;
        self.attempted_start = true;
        self.registration.as_mut().ok_or(INVALID)?.start()?;
        self.active()
    }
    fn submit(&mut self, index: usize, mono: &[f32]) -> Result<()> {
        self.active()?;
        if self.callback.state[index].load(Ordering::Acquire) != OWNED {
            return Err(INVALID);
        }
        // Native buffer is owned, not queued. Checked extents are copied before
        // queueing; callbacks only mark the buffer available again.
        unsafe { fill(self.callback.buffers[index].load(Ordering::Acquire), mono) }?;
        self.active()?;
        self.callback.state[index].store(QUEUED, Ordering::Release);
        self.registration.as_mut().ok_or(INVALID)?.enqueue(index)?;
        self.submitted += FRAMES as u64;
        self.active()
    }
    fn close(&mut self) -> Result<()> {
        if let Some(result) = self.closed {
            return result;
        }
        self.callback.close();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        drop(self.clock.take());
        let mut registration = self.registration.take().ok_or(INVALID)?;
        registration.drain();
        let stopped = if self.attempted_start {
            registration.stop()
        } else {
            Ok(())
        };
        let result = match registration.dispose() {
            Ok(()) => {
                registration.drain();
                registration.released(stopped.is_ok());
                stopped.and(self.callback.check())
            }
            Err(_) => {
                registration.released(false);
                std::mem::forget(registration);
                Err(RELEASE)
            }
        };
        self.closed = Some(result);
        result
    }
}
impl<R: Registration> Output for Render<R> {
    fn name(&self) -> Option<&str> {
        self.registration.as_ref().and_then(Registration::name)
    }
    fn default_route_changed(&mut self, after_error: bool) -> Result<bool> {
        self.registration
            .as_mut()
            .ok_or(INVALID)?
            .default_route_changed(after_error)
    }
    fn capacity(&mut self) -> Result<Option<usize>> {
        if self.pending.is_some() || self.closed.is_some() {
            return Err(INVALID);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if !self.callback.signal.active() {
                return Ok(None);
            }
            self.callback.check()?;
            match self.free.try_recv() {
                Ok(index) => {
                    if self.callback.state[index]
                        .compare_exchange(FREE, OWNED, Ordering::AcqRel, Ordering::Acquire)
                        .is_err()
                    {
                        return Err(INVALID);
                    }
                    self.pending = Some(index);
                    self.position = self.read_position();
                    return Ok(Some(FRAMES));
                }
                Err(TryRecvError::Disconnected) => return Err(INVALID),
                Err(TryRecvError::Empty) => (),
            }
            if Instant::now() >= deadline {
                return Err("Audioausgabe liefert keine bestätigten Puffer zurück.");
            }
            self.callback.signal.wait(Duration::from_millis(10));
        }
    }
    fn write(&mut self, mono: &[f32]) -> Result<()> {
        let index = self.pending.take().ok_or(INVALID)?;
        let result = self.submit(index, mono);
        if let Err(error) = result {
            self.callback.fail(if error == ROUTE { 2 } else { 1 });
        }
        result
    }
    fn position(&self) -> Option<Position> {
        self.position
    }
}
impl<R: Registration> Render<R> {
    /// Frames still queued when the last buffer came back, minus what the
    /// queue consumed since. The timeline clock is sampled independently.
    fn read_position(&self) -> Option<Position> {
        let queued = self
            .callback
            .state
            .iter()
            .filter(|s| s.load(Ordering::Acquire) == QUEUED)
            .count()
            * FRAMES;
        let now = Instant::now();
        let returned = self.callback.returned_us.load(Ordering::Acquire);
        let since = (self.callback.origin.elapsed().as_micros() as u64).checked_sub(returned)?;
        let consumed = (since * u64::from(RATE) / 1_000_000) as usize;
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let device = match self.clock.as_ref().and_then(QueueClock::position) {
            Some(Ok(position)) => Some(position),
            Some(Err(())) => return None,
            None => None,
        };
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let device = None;
        Some(Position {
            device,
            submitted: self.submitted,
            queued: queued.saturating_sub(consumed),
            observed: now,
            // Over 10 ms (or before any return) the head rejects it.
            uncertainty: Duration::from_micros(since),
        })
    }
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
struct QueueClock {
    queue: *mut ffi::Queue,
    timeline: *mut std::ffi::c_void,
    timebase: ffi::os::MachTimebase,
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
impl QueueClock {
    fn new(queue: *mut ffi::Queue) -> Option<Self> {
        use ffi::os::*;
        let mut timebase = MachTimebase::default();
        let mut timeline = ptr::null_mut();
        if queue.is_null()
            || unsafe { mach_timebase_info(&mut timebase) } != 0
            || timebase.denominator == 0
            || unsafe { AudioQueueCreateTimeline(queue, &mut timeline) } != 0
            || timeline.is_null()
        {
            return None;
        }
        Some(Self {
            queue,
            timeline,
            timebase,
        })
    }

    fn position(&self) -> Option<std::result::Result<super::port::DevicePosition, ()>> {
        use ffi::os::*;
        let before = Instant::now();
        let mut timestamp = ffi::Timestamp::default();
        let mut discontinuity = 0;
        if unsafe {
            AudioQueueGetCurrentTime(
                self.queue,
                self.timeline,
                &mut timestamp,
                &mut discontinuity,
            )
        } != 0
        {
            return None;
        }
        if discontinuity != 0 {
            return Some(Err(()));
        }
        let host_now = unsafe { mach_absolute_time() };
        let now = Instant::now();
        if timestamp.flags & 3 != 3
            || !timestamp.sample_time.is_finite()
            || timestamp.sample_time < 0.
        {
            return None;
        }
        let to_nanos = |ticks| {
            u64::try_from(
                u128::from(ticks) * u128::from(self.timebase.numerator)
                    / u128::from(self.timebase.denominator),
            )
            .ok()
        };
        let age = Duration::from_nanos(to_nanos(host_now.checked_sub(timestamp.host_time)?)?);
        let position = super::port::DevicePosition {
            ticks: (timestamp.sample_time * 256.) as u64,
            frequency: u64::from(RATE) * 256,
            qpc: to_nanos(timestamp.host_time)? / 100,
            observed: now.checked_sub(age)?,
            uncertainty: now.duration_since(before),
        };
        position.fresh(now).then_some(Ok(position))
    }
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
impl Drop for QueueClock {
    fn drop(&mut self) {
        unsafe {
            ffi::os::AudioQueueDisposeTimeline(self.queue, self.timeline);
        }
    }
}
impl<R: Registration> Drop for Render<R> {
    fn drop(&mut self) {
        if let Err(error) = self.close() {
            self.callback.signal.failed(error);
        }
    }
}
#[cfg(test)]
#[path = "playback_macos/tests.rs"]
mod tests;
