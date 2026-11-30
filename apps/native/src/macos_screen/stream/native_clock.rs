//! Retained, immutable CMClock objects only; no SCStream owner is sent.
use super::ffi::*;
use super::{
    Error, Result, Stamp, Time,
    clock::{self, Binding, Observation, Relation},
};
use crate::video_encoder::macos::{ffi::CFRetain, native::Retained};
use objc2::{msg_send, runtime::AnyObject};
use std::{
    sync::{Arc, Mutex, TryLockError},
    time::Instant,
};
pub(super) type Slot = Arc<Mutex<Option<Arc<Clock>>>>;
pub(super) struct Clock {
    source: Retained,
    host: Retained,
    binding: Binding,
    origin: Instant,
}
// SAFETY: Own +1 immutable CoreMedia synchronization clocks. Only documented
// CMClock/CMSync read functions and CF retain/release cross to the sample queue.
// The SDK provides a callback borrow of SCStream for its read-only clock getter;
// no retained/mutable stream, picker or owner is stored or sent with this object.
unsafe impl Send for Clock {}
unsafe impl Sync for Clock {}
fn actual(stream: &AnyObject) -> *mut ClockObject {
    unsafe { msg_send![stream, synchronizationClock] }
}
fn retain(raw: *mut ClockObject) -> Result<Retained> {
    if raw.is_null() || unsafe { CFGetTypeID(raw.cast()) } != unsafe { CMClockGetTypeID() } {
        return Err(Error::Time);
    }
    unsafe { Retained::adopt(CFRetain(raw.cast()).cast_mut()) }.ok_or(Error::Time)
}
impl Clock {
    pub(super) fn new(stream: &AnyObject, origin: Instant) -> Result<Arc<Self>> {
        if Instant::now() < origin {
            return Err(Error::Time);
        }
        let source = retain(actual(stream))?;
        let host = retain(unsafe { CMClockGetHostTimeClock() })?;
        let binding = Binding::new(source.raw() as usize, true, host.raw() as usize, true)?;
        Ok(Arc::new(Self {
            source,
            host,
            binding,
            origin,
        }))
    }
    pub(super) fn check(&self, stream: &AnyObject) -> Result<()> {
        self.binding.check(
            actual(stream) as usize,
            unsafe { CMClockGetHostTimeClock() } as usize,
        )
    }
    pub(super) fn project(&self, stream: &AnyObject, source: Time) -> Result<Stamp> {
        self.check(stream)?;
        let before = Instant::now();
        let host = unsafe { CMClockGetTime(self.host.raw().cast()) };
        let after = Instant::now();
        let mut relation = Relation {
            rate: f64::NAN,
            source_anchor: Time::default(),
            host_anchor: Time::default(),
        };
        let status = unsafe {
            CMSyncGetRelativeRateAndAnchorTime(
                self.source.raw(),
                self.host.raw(),
                &mut relation.rate,
                &mut relation.source_anchor,
                &mut relation.host_anchor,
            )
        };
        // A clock change observed during this measurement is terminal as well.
        // These separate getter/SDK reads still do not constitute an atomic
        // capture-clock snapshot or a physical accuracy guarantee.
        if status == 0 {
            self.check(stream)?;
        }
        clock::project(
            self.origin,
            source,
            Observation {
                status,
                before,
                host,
                after,
                relation,
                checked: Instant::now(),
            },
        )
    }
}
pub(super) fn read(slot: &Slot) -> Result<Option<Arc<Clock>>> {
    match slot.try_lock() {
        Ok(value) => value.clone().map(Some).ok_or(Error::Time),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Poisoned(_)) => Err(Error::State),
    }
}
