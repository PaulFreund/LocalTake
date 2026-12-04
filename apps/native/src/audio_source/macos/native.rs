//! AudioToolbox registration behind an explicit one-room input admission.
//! Queue UID/ASBD readback is checked after bind/start and during capture.
//! Real Mac route/loss and live/original handoff still need device acceptance;
//! native reads are not atomic with hardware changes.
use super::super::{Control, Correlation, Source, State};
use super::{
    Error, Result, Settings, events,
    ffi::{self, CURRENT_DEVICE, Queue, os::*},
    input::{self, Timebase},
    queue::{self, Callback, Owned, Permit, Registration},
    route,
    selection::{Admission, Guarded},
};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2_core_foundation::{CFRetained, CFString};
use std::{
    mem::size_of,
    ptr,
    sync::{Arc, OnceLock, atomic::AtomicBool},
    time::Instant,
};
use tokio::sync::watch;

const BUFFERS: usize = 3;
static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
fn status(step: &'static str, value: i32) -> Result<()> {
    if value == 0 {
        Ok(())
    } else {
        Err(Error::Platform(step, value))
    }
}

struct Native {
    queue: *mut Queue,
    dispatch: DispatchRetained<DispatchQueue>,
    _block: RcBlock<InputBlock>,
    _uid: CFRetained<CFString>,
    _permit: Permit,
    route: Option<route::Route>,
    events: events::Token<'static>,
}
impl Registration for Native {
    fn preflight(&self) -> Result<()> {
        permission()?;
        self.route(false)
    }
    fn authorized(&self) -> bool {
        crate::macos_microphone::capture_authorized()
    }
    fn check_route(&self) -> Result<()> {
        self.route(true)
    }
    fn check_event(&self) -> Result<()> {
        self.events.check()
    }
    fn start(&mut self) -> Result<()> {
        status("AudioQueue starten", unsafe {
            AudioQueueStart(self.queue, ptr::null())
        })?;
        // No copied packet reaches Delivery until this post-Start check passes.
        self.route(false)
    }
    fn drain_callbacks(&self) {
        // Only the source owner invokes this; never its serial callback queue.
        self.dispatch.exec_sync(|| {});
    }
    fn stop(&mut self) -> Result<()> {
        status("AudioQueue stoppen", unsafe {
            AudioQueueStop(self.queue, 1)
        })
    }
    fn dispose(&mut self) -> Result<()> {
        self.events.close();
        if self.queue.is_null() {
            return Ok(());
        }
        let code = unsafe { AudioQueueDispose(self.queue, 1) };
        if code != 0 {
            return Err(Error::Release("AudioQueue entsorgen", code));
        }
        self.queue = ptr::null_mut();
        Ok(())
    }
}
impl Native {
    fn route(&self, running: bool) -> Result<()> {
        self.events.check()?;
        self.route
            .as_ref()
            .ok_or(Error::State)?
            .check(&route::API, self.queue, running)?;
        self.events.check()
    }
}

fn permission() -> Result<()> {
    if crate::macos_microphone::capture_preflight() {
        Ok(())
    } else {
        Err(Error::Permission)
    }
}

fn prepare(
    id: &str,
    settings: Settings,
    control: &Control,
    admission: Admission,
) -> Result<Option<(Owned<Guarded<Native>>, input::Consumer, Timebase)>> {
    if id.is_empty() || id.contains('\0') || id.encode_utf16().count() > 4096 {
        return Err(Error::Input);
    }
    // Before the permit, dispatch/block, buffer pool or AudioQueue constructor.
    // Never let queue construction become an implicit TCC prompt.
    admission.check()?;
    if let Err(error) = permission() {
        admission.revoke();
        return Err(error);
    }
    admission.check()?;
    if control.stopped() {
        return Ok(None);
    }
    let layout = input::Layout::new(settings)?;
    let stream = ffi::StreamFormat {
        sample_rate: f64::from(settings.sample_rate),
        format: u32::from_be_bytes(*b"lpcm"),
        flags: 9,
        bytes_per_packet: u32::from(settings.channels) * 4,
        frames_per_packet: 1,
        bytes_per_frame: u32::from(settings.channels) * 4,
        channels: u32::from(settings.channels),
        bits: 32,
        reserved: 0,
    };
    let mut raw_timebase = MachTimebase::default();
    status("mach-Zeitbasis", unsafe {
        mach_timebase_info(&mut raw_timebase)
    })?;
    let timebase = Timebase::new(raw_timebase.numerator, raw_timebase.denominator)?;
    let (producer, consumer) = input::pool(stream, timebase)?;
    let callback = Callback::new(producer);
    callback.notify_to(control.arrivals());
    let permit = Permit::acquire(OCCUPIED.get_or_init(|| Arc::new(AtomicBool::new(false))))?;
    let events = events::reserve()?;
    let uid = CFString::from_str(id);
    let dispatch = DispatchQueue::new("dev.localtake.audio.input", None);
    let state = callback.clone();
    let block = RcBlock::new(
        move |queue: *mut Queue,
              buffer: *mut ffi::QueueBuffer,
              at: *const ffi::Timestamp,
              count: u32,
              descriptions: *const ffi::PacketDescription| {
            if !state.admit(events, queue) {
                return;
            }
            // SAFETY: The SDK keeps its callback extents valid until return. Only
            // the owned bridge receives them; it copies before re-enqueue/reuse.
            unsafe {
                state.complete(buffer, at, count, descriptions.cast(), || {
                    if buffer.is_null() {
                        return Err(Error::Input);
                    }
                    (*buffer).byte_size = 0;
                    status(
                        "AudioQueue-Puffer zurückgeben",
                        AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()),
                    )
                });
            }
        },
    );
    let mut raw = ptr::null_mut();
    let created = unsafe {
        AudioQueueNewInputWithDispatchQueue(
            &mut raw,
            &stream,
            0,
            &dispatch,
            RcBlock::as_ptr(&block),
        )
    };
    // Own callback/block/dispatch/UID/permit as soon as any handle is returned,
    // including a failing constructor with a nonnull partial result.
    let mut owner = Owned::new(
        Guarded {
            inner: Native {
                queue: raw,
                dispatch,
                _block: block,
                _uid: uid,
                _permit: permit,
                route: None,
                events,
            },
            admission,
        },
        callback,
    );
    let result = (|| {
        status("AudioQueue anlegen", created)?;
        if raw.is_null() {
            return Err(Error::Unavailable);
        }
        let native = &mut owner.registration_mut()?.inner;
        native.events.bind(raw)?;
        let uid = CFRetained::as_ptr(&native._uid).as_ptr();
        // Borrow OUR created CFString for SetProperty and retain it for the
        // registration lifetime. The separate getter output is documented +1
        // and adopted/released by Route; never release this borrowed setter UID.
        status("AudioQueue-Gerätekennung binden", unsafe {
            AudioQueueSetProperty(
                raw,
                CURRENT_DEVICE,
                ptr::from_ref(&uid).cast(),
                size_of::<*const CFString>() as u32,
            )
        })?;
        // Register after our explicit setter, before readback. A reported
        // change is fatal even when UID/format returns to its former value.
        // No raw Rust address is registered and Remove is not used as a join.
        for property in [ffi::CURRENT_DEVICE, ffi::STREAM_DESCRIPTION] {
            status("AudioQueue-Änderungsbeobachtung", unsafe {
                AudioQueueAddPropertyListener(raw, property, events::changed, events.context())
            })?;
        }
        native.route = Some(route::Route::bind(&route::API, raw, id, stream)?);
        native.events.check()?;
        // Fixed total: three native 20-ms buffers plus the eight owned bridge
        // blocks. All partial native allocations belong to AudioQueueDispose.
        for _ in 0..BUFFERS {
            let mut buffer = ptr::null_mut();
            status("AudioQueue-Puffer anlegen", unsafe {
                AudioQueueAllocateBuffer(raw, layout.bytes as u32, &mut buffer)
            })?;
            let value = unsafe { buffer.as_mut() }.ok_or(Error::Input)?;
            if value.capacity as usize != layout.bytes
                || value.data.is_null()
                || value.description_capacity != 0
                || !value.descriptions.is_null()
                || value.description_count != 0
            {
                return Err(Error::Input);
            }
            value.byte_size = 0;
            status("AudioQueue-Puffer einreihen", unsafe {
                AudioQueueEnqueueBuffer(raw, buffer, 0, ptr::null())
            })?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        return owner.shutdown().and(Err(error));
    }
    Ok(Some((owner, consumer, timebase)))
}

fn run(id: &str, settings: Settings, control: Control, admission: Admission) -> Result<()> {
    if control.stopped() {
        return Ok(());
    }
    let Some((owner, consumer, timebase)) = prepare(id, settings, &control, admission)? else {
        return Ok(());
    };
    let origin = control.plan.origin();
    queue::run(owner, consumer, control, move || {
        let before = Instant::now();
        let ticks = unsafe { mach_absolute_time() };
        let after = Instant::now();
        Correlation::new(origin, before, timebase.hns(ticks)?, after)
    })
}

// Only the scoped input builder supplies admission to these owned workers.
// Generic Microphone factories still do not call them.
pub(super) fn spawn(
    plan: localtake_native_core::PreparedTake,
    id: String,
    settings: Settings,
    admission: Admission,
) -> Result<(Source, watch::Receiver<State>)> {
    Source::spawn(plan, move |control| run(&id, settings, control, admission))
}
pub(super) fn spawn_live(
    origin: Instant,
    id: String,
    settings: Settings,
    admission: Admission,
) -> Result<(Source, watch::Receiver<State>)> {
    Source::spawn_live(origin, move |control| {
        run(&id, settings, control, admission)
    })
}
