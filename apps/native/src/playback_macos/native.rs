use super::*;
use crate::{
    audio_source::{MacQueuePermit, verify_queue_uid},
    devices,
};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use ffi::os::*;
use objc2_core_foundation::{CFRetained, CFString};
use std::{mem::size_of, sync::OnceLock};
static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
const DEFAULT_RECHECK: Duration = Duration::from_millis(250);
const MISSING_DEFAULT: &str = "Mac-Systemausgang nicht verfügbar.";
struct Device {
    uid: String,
    name: Option<String>,
    /// The HAL object is retained as an identity only for the system choice.
    default: Option<u32>,
}
struct Native {
    queue: *mut ffi::Queue,
    created: i32,
    buffers: [*mut ffi::QueueBuffer; BUFFERS],
    callback: Arc<Callback>,
    dispatch: DispatchRetained<DispatchQueue>,
    device: Device,
    uid: CFRetained<CFString>,
    next_default_check: Instant,
    _block: RcBlock<OutputBlock>,
    _permit: MacQueuePermit,
}
fn status(code: i32, message: &'static str) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(message) }
}
impl Native {
    fn new(callback: Arc<Callback>, permit: MacQueuePermit, device: Device) -> Self {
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
        let uid = CFString::from_str(&device.uid);
        Self {
            queue,
            created,
            buffers: [ptr::null_mut(); BUFFERS],
            callback,
            dispatch,
            device,
            uid,
            next_default_check: Instant::now() + DEFAULT_RECHECK,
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
            "Mac-Audioausgabe konnte nicht angelegt werden.",
        )?;
        if self.queue.is_null() {
            return Err("Mac-Audioausgabe fehlt.");
        }
        self.callback.token.bind(self.queue).map_err(|_| ROUTE)?;
        // Pin even the resolved default until this owner has retired.
        let uid = CFRetained::as_ptr(&self.uid).as_ptr();
        status(
            unsafe {
                AudioQueueSetProperty(
                    self.queue,
                    ffi::CURRENT_DEVICE,
                    ptr::from_ref(&uid).cast(),
                    size_of::<*const CFString>() as u32,
                )
            },
            "Mac-Audioausgang nicht verfügbar. Geräteliste neu laden.",
        )?;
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
        unsafe { verify_queue_uid(self.queue, &self.device.uid) }.map_err(|_| ROUTE)?;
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
        )?;
        unsafe { verify_queue_uid(self.queue, &self.device.uid) }.map_err(|_| ROUTE)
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
    fn name(&self) -> Option<&str> {
        self.device.name.as_deref()
    }
    fn default_route_changed(&mut self, after_error: bool) -> Result<bool> {
        let Some(bound) = self.device.default else {
            return Ok(false);
        };
        let now = Instant::now();
        if !after_error && now < self.next_default_check {
            return Ok(false);
        }
        self.next_default_check = now + DEFAULT_RECHECK;
        Ok(devices::default_output().ok_or(MISSING_DEFAULT)? != bound)
    }
}
pub(super) fn open(
    signal: Arc<Signal>,
    chosen: Option<(String, String)>,
) -> Result<Box<dyn Output>> {
    if !signal.active() {
        return Err(CANCELLED);
    }
    let permit = MacQueuePermit::acquire(OCCUPIED.get_or_init(|| Arc::new(AtomicBool::new(false))))
        .map_err(|_| RELEASE)?;
    let device = if let Some((uid, name)) = chosen {
        Device {
            uid,
            name: Some(name),
            default: None,
        }
    } else {
        let default = devices::default_output().ok_or(MISSING_DEFAULT)?;
        let (uid, name) = devices::output_info(default).ok_or(MISSING_DEFAULT)?;
        Device {
            uid,
            name,
            default: Some(default),
        }
    };
    let token = EVENTS
        .reserve()
        .map_err(|_| "Mac-Ausgangsbeobachtung nicht verfügbar.")?;
    Ok(Box::new(Render::build(signal, token, move |callback| {
        Ok(Native::new(callback, permit, device))
    })?))
}
