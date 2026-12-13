//! iOS adapter for the shared bounded AudioQueue engine. AVAudioSession stays
//! on main; only its volatile Rust grant is held by the existing worker Signal.
use super::*;
use crate::audio_source::MacQueuePermit;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use ffi::os::*;
use std::{mem::size_of, sync::OnceLock};

static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
struct Native {
    queue: *mut ffi::Queue,
    created: i32,
    buffers: [*mut ffi::QueueBuffer; BUFFERS],
    callback: Arc<Callback>,
    dispatch: DispatchRetained<DispatchQueue>,
    _block: RcBlock<OutputBlock>,
    _permit: MacQueuePermit,
}
fn status(code: i32, message: &'static str) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(message) }
}
impl Native {
    fn new(callback: Arc<Callback>, permit: MacQueuePermit) -> Self {
        let dispatch = DispatchQueue::new("dev.localtake.ios.audio.output", None);
        let state = callback.clone();
        let block = RcBlock::new(
            move |queue: *mut ffi::Queue, buffer: *mut ffi::QueueBuffer| {
                state.returned(queue, buffer)
            },
        );
        let mut queue = ptr::null_mut();
        // Claim/attempt happens before the first queue-creating FFI, even when
        // the SDK later returns an error together with a partial queue owner.
        let created = if callback.signal.active() && callback.signal.ios_queue_attempt().is_ok() {
            unsafe {
                AudioQueueNewOutputWithDispatchQueue(
                    &mut queue,
                    &format(),
                    0,
                    &dispatch,
                    RcBlock::as_ptr(&block),
                )
            }
        } else {
            -1
        };
        Self {
            queue,
            created,
            buffers: [ptr::null_mut(); BUFFERS],
            callback,
            dispatch,
            _block: block,
            _permit: permit,
        }
    }
}
impl Registration for Native {
    fn raw_queue(&self) -> *mut ffi::Queue {
        self.queue
    }
    fn prepare(&mut self) -> Result<()> {
        status(
            self.created,
            "iOS-Audioausgabe konnte nicht angelegt werden.",
        )?;
        if self.queue.is_null() {
            return Err("iOS-Audioausgabe fehlt.");
        }
        self.callback.token.bind(self.queue).map_err(|_| ROUTE)?;
        // iOS routing belongs to the main-owned AVAudioSession. CurrentDevice
        // is not selected or queried here; its route notifications retire grant.
        status(
            unsafe {
                AudioQueueAddPropertyListener(
                    self.queue,
                    ffi::STREAM_DESCRIPTION,
                    changed,
                    self.callback.token.context(),
                )
            },
            "iOS-Ausgabeformatbeobachtung fehlgeschlagen.",
        )?;
        let mut stream = ffi::StreamFormat::default();
        let mut bytes = size_of::<ffi::StreamFormat>() as u32;
        status(
            unsafe {
                AudioQueueGetProperty(
                    self.queue,
                    ffi::STREAM_DESCRIPTION,
                    ptr::from_mut(&mut stream).cast(),
                    &mut bytes,
                )
            },
            "iOS-Ausgabeformat nicht lesbar.",
        )?;
        // This is the 48kHz stereo client ASBD, not a claim about the device's
        // hardware rate/channels. The SDK owns conversion to the frozen route.
        if bytes as usize != size_of::<ffi::StreamFormat>() || stream != format() {
            return Err("iOS-Ausgabeformat nicht unterstützt.");
        }
        for index in 0..BUFFERS {
            if !self.callback.signal.active() {
                return Err(CANCELLED);
            }
            self.callback.check()?;
            status(
                unsafe {
                    AudioQueueAllocateBuffer(self.queue, BYTES as u32, &mut self.buffers[index])
                },
                "iOS-Ausgabepuffer nicht verfügbar.",
            )?;
        }
        Ok(())
    }
    fn buffer(&self, index: usize) -> *mut ffi::QueueBuffer {
        self.buffers[index]
    }
    fn enqueue(&mut self, index: usize) -> Result<()> {
        status(
            unsafe { AudioQueueEnqueueBuffer(self.queue, self.buffers[index], 0, ptr::null()) },
            "iOS-Ausgabepuffer konnte nicht eingereiht werden.",
        )
    }
    fn start(&mut self) -> Result<()> {
        if !self.callback.signal.active() {
            return Err(CANCELLED);
        }
        self.callback.check()?;
        status(
            unsafe { AudioQueueStart(self.queue, ptr::null()) },
            "iOS-Audioausgabe konnte nicht starten.",
        )
    }
    fn drain(&self) {
        self.dispatch.exec_sync(|| {});
    }
    fn stop(&mut self) -> Result<()> {
        status(
            unsafe { AudioQueueStop(self.queue, 1) },
            "iOS-Audioausgabe konnte nicht stoppen.",
        )
    }
    fn dispose(&mut self) -> Result<()> {
        if self.queue.is_null() {
            return Ok(());
        }
        status(unsafe { AudioQueueDispose(self.queue, 1) }, RELEASE)?;
        self.queue = ptr::null_mut();
        Ok(())
    }
    fn released(&self, confirmed: bool) {
        // Shared engine calls only after real Stop/Dispose and serial drain.
        // A false outcome is permanent; Worker::join remains a separate proof.
        self.callback.signal.ios_queue_disposed(confirmed);
    }
}
pub(super) fn open(signal: Arc<Signal>) -> Result<Box<dyn Output>> {
    if !signal.active() {
        return Err(CANCELLED);
    }
    let permit = MacQueuePermit::acquire(OCCUPIED.get_or_init(|| Arc::new(AtomicBool::new(false))))
        .map_err(|_| RELEASE)?;
    let token = EVENTS
        .reserve()
        .map_err(|_| "iOS-Ausgangsbeobachtung nicht verfügbar.")?;
    Ok(Box::new(Render::build(signal, token, move |callback| {
        Ok(Native::new(callback, permit))
    })?))
}
