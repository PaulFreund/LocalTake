use super::*;
use crate::audio_source::MacQueuePermit;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use ffi::os::*;
use objc2_core_foundation::{CFRetained, CFString};
use std::{mem::size_of, sync::OnceLock};
static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
struct Native {
    queue: *mut ffi::Queue,
    created: i32,
    buffers: [*mut ffi::QueueBuffer; BUFFERS],
    callback: Arc<Callback>,
    dispatch: DispatchRetained<DispatchQueue>,
    /// Chosen output device UID, retained for the queue's lifetime; None
    /// plays on the system output (Paul, 04.12.).
    device: Option<CFRetained<CFString>>,
    _block: RcBlock<OutputBlock>,
    _permit: MacQueuePermit,
}
fn status(code: i32, message: &'static str) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(message) }
}
impl Native {
    fn new(callback: Arc<Callback>, permit: MacQueuePermit, device: Option<String>) -> Self {
        let dispatch = DispatchQueue::new("dev.localtake.audio.output", None);
        let state = callback.clone();
        let block = RcBlock::new(
            move |queue: *mut ffi::Queue, buffer: *mut ffi::QueueBuffer| {
                state.returned(queue, buffer)
            },
        );
        let mut queue = ptr::null_mut();
        let created = if callback.signal.active() {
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
            device: device.map(|uid| CFString::from_str(&uid)),
            _block: block,
            _permit: permit,
        }
    }
}
impl Registration for Native {
    fn prepare(&mut self) -> Result<()> {
        status(
            self.created,
            "Mac-Audioausgabe konnte nicht angelegt werden.",
        )?;
        if self.queue.is_null() {
            return Err("Mac-Audioausgabe fehlt.");
        }
        self.callback.token.bind(self.queue).map_err(|_| ROUTE)?;
        // Bind the chosen device before the change listeners: only a later,
        // external route change is reported as one.
        if let Some(uid) = &self.device {
            let uid = CFRetained::as_ptr(uid).as_ptr();
            status(
                unsafe {
                    AudioQueueSetProperty(
                        self.queue,
                        ffi::CURRENT_DEVICE,
                        ptr::from_ref(&uid).cast(),
                        size_of::<*const CFString>() as u32,
                    )
                },
                "Gewählter Mac-Audioausgang nicht verfügbar. Geräteliste neu laden oder Systemausgang wählen.",
            )?;
        }
        for property in [ffi::CURRENT_DEVICE, ffi::STREAM_DESCRIPTION] {
            status(
                unsafe {
                    AudioQueueAddPropertyListener(
                        self.queue,
                        property,
                        changed,
                        self.callback.token.context(),
                    )
                },
                "Mac-Ausgangsbeobachtung fehlgeschlagen.",
            )?;
        }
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
            "Mac-Ausgabeformat nicht lesbar.",
        )?;
        if bytes as usize != size_of::<ffi::StreamFormat>() || stream != format() {
            return Err("Mac-Ausgabeformat nicht unterstützt.");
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
                "Mac-Ausgabepuffer nicht verfügbar.",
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
            "Mac-Ausgabepuffer konnte nicht eingereiht werden.",
        )
    }
    fn start(&mut self) -> Result<()> {
        if !self.callback.signal.active() {
            return Err(CANCELLED);
        }
        self.callback.check()?;
        status(
            unsafe { AudioQueueStart(self.queue, ptr::null()) },
            "Mac-Audioausgabe konnte nicht starten.",
        )
    }
    fn drain(&self) {
        self.dispatch.exec_sync(|| {});
    }
    fn stop(&mut self) -> Result<()> {
        status(
            unsafe { AudioQueueStop(self.queue, 1) },
            "Mac-Audioausgabe konnte nicht stoppen.",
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
}
pub(super) fn open(signal: Arc<Signal>, chosen: Option<String>) -> Result<Box<dyn Output>> {
    if !signal.active() {
        return Err(CANCELLED);
    }
    let permit = MacQueuePermit::acquire(OCCUPIED.get_or_init(|| Arc::new(AtomicBool::new(false))))
        .map_err(|_| RELEASE)?;
    let token = EVENTS
        .reserve()
        .map_err(|_| "Mac-Ausgangsbeobachtung nicht verfügbar.")?;
    Ok(Box::new(Render::build(signal, token, move |callback| {
        Ok(Native::new(callback, permit, chosen))
    })?))
}
