//! Concrete iOS AudioToolbox registration. Only an explicitly prepared
//! AVAudioSession access can construct it. Normal microphone factories remain
//! disabled pending main-thread UI ownership and live/original handoff.
use super::super::super::{Control, Correlation, Source, State};
use super::super::{
    Error, Result, events,
    ffi::{self, Queue, os::*},
    input::{self, Timebase},
    queue::{self, Callback, Owned, Permit, Registration},
};
use super::{Api, Binding, InputCallback};
use crate::ios_audio::session::Access;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use std::{
    ptr,
    sync::{Arc, OnceLock, atomic::AtomicBool},
    time::Instant,
};
use tokio::sync::watch;

const BUFFERS: usize = 3;
static OCCUPIED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static API: Api = Api {
    get: AudioQueueGetProperty,
};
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
    _permit: Permit,
    binding: Binding,
    events: events::Token<'static>,
}
impl Native {
    fn check(&self, running: bool) -> Result<()> {
        self.check_event()?;
        self.binding.check(&API, self.queue, running)?;
        self.check_event()
    }
}
impl Registration for Native {
    fn preflight(&self) -> Result<()> {
        self.check(false)
    }
    fn authorized(&self) -> bool {
        self.binding.access.check().is_ok()
    }
    fn check_route(&self) -> Result<()> {
        self.check(true)
    }
    fn check_event(&self) -> Result<()> {
        self.binding.access.check()?;
        self.events.check()
    }
    fn start(&mut self) -> Result<()> {
        status("iOS-AudioQueue starten", unsafe {
            AudioQueueStart(self.queue, ptr::null())
        })?;
        // IsRunning can change after Start returns. Verify ASBD/access now,
        // then include running state in the existing periodic owner check.
        self.check(false)
    }
    fn drain_callbacks(&self) {
        self.dispatch.exec_sync(|| {});
    }
    fn stop(&mut self) -> Result<()> {
        status("iOS-AudioQueue stoppen", unsafe {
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
            return Err(Error::Release("iOS-AudioQueue entsorgen", code));
        }
        self.queue = ptr::null_mut();
        Ok(())
    }
}
fn prepare(
    access: Access,
    control: &Control,
) -> Result<Option<(Owned<Native>, input::Consumer, Timebase)>> {
    // Main-thread policy, explicit selected UID and native session objects
    // remain with the AVAudioSession owner. This worker receives only Rust data.
    access.check()?;
    if control.stopped() {
        return Ok(None);
    }
    let binding = Binding::new(access)?;
    let layout = input::Layout::new(binding.access.settings())?;
    let mut raw_timebase = MachTimebase::default();
    status("iOS-mach-Zeitbasis", unsafe {
        mach_timebase_info(&mut raw_timebase)
    })?;
    let timebase = Timebase::new(raw_timebase.numerator, raw_timebase.denominator)?;
    let (producer, consumer) = input::pool(binding.stream, timebase)?;
    let callback = Callback::new(producer);
    callback.notify_to(control.arrivals());
    let permit = Permit::acquire(OCCUPIED.get_or_init(|| Arc::new(AtomicBool::new(false))))?;
    let events = events::reserve()?;
    let dispatch = DispatchQueue::new("dev.localtake.ios.audio.input", None);
    let state = InputCallback {
        access: binding.access.clone(),
        data: callback.clone(),
        events,
    };
    let block = RcBlock::new(
        move |queue: *mut Queue,
              buffer: *mut ffi::QueueBuffer,
              at: *const ffi::Timestamp,
              count: u32,
              descriptions: *const ffi::PacketDescription| {
            // SDK extents stay valid until return; the shared pool copies before
            // this buffer is recycled. No session getter or native object crosses.
            unsafe {
                state.receive(queue, buffer, at, count, descriptions, || {
                    if buffer.is_null() {
                        return Err(Error::Input);
                    }
                    (*buffer).byte_size = 0;
                    status(
                        "iOS-AudioQueue-Puffer zurückgeben",
                        AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()),
                    )
                });
            }
        },
    );
    let mut raw = ptr::null_mut();
    if let Err(error) = binding.access.check() {
        events.close();
        return Err(error);
    }
    let created = unsafe {
        AudioQueueNewInputWithDispatchQueue(
            &mut raw,
            &binding.stream,
            0,
            &dispatch,
            RcBlock::as_ptr(&block),
        )
    };
    // Adopt partial handles and every callback resource before checking status.
    // Failed synchronous Dispose retains this whole registration and its permit.
    let mut owner = Owned::new(
        Native {
            queue: raw,
            dispatch,
            _block: block,
            _permit: permit,
            binding,
            events,
        },
        callback,
    );
    let result = (|| {
        status("iOS-AudioQueue anlegen", created)?;
        if raw.is_null() {
            return Err(Error::Unavailable);
        }
        let native = owner.registration_mut()?;
        native.events.bind(raw)?;
        status("iOS-AudioQueue-Formatbeobachtung", unsafe {
            AudioQueueAddPropertyListener(
                raw,
                ffi::STREAM_DESCRIPTION,
                events::changed,
                events.context(),
            )
        })?;
        native.check(false)?;
        for _ in 0..BUFFERS {
            native.check_event()?;
            let mut buffer = ptr::null_mut();
            status("iOS-AudioQueue-Puffer anlegen", unsafe {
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
            native.check_event()?;
            status("iOS-AudioQueue-Puffer einreihen", unsafe {
                AudioQueueEnqueueBuffer(raw, buffer, 0, ptr::null())
            })?;
        }
        native.check(false)
    })();
    if let Err(error) = result {
        return owner.shutdown().and(Err(error));
    }
    Ok(Some((owner, consumer, timebase)))
}
pub(crate) fn run(control: Control, access: Access) -> Result<()> {
    let Some((owner, consumer, timebase)) = prepare(access, &control)? else {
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
// Access attaches the existing Source's actual join ticket. A returned Rust
// thread result alone never proves native release: Error::Release quarantines
// both the queue registration and its still-active main-thread session owner.
pub(crate) fn spawn(
    access: Access,
    plan: localtake_native_core::PreparedTake,
) -> Result<(Source, watch::Receiver<State>)> {
    access.spawn_recording(plan, run)
}
pub(crate) fn spawn_live(
    access: Access,
    origin: Instant,
) -> Result<(Source, watch::Receiver<State>)> {
    access.spawn_live(origin, run)
}
