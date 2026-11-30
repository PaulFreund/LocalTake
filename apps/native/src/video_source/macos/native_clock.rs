//! Only retained read-only CMClock objects cross to the SDK delegate. No
//! AVCaptureSession, device or mutable native owner is sent to that queue.
use super::{
    Error, Result, Stamp, Time,
    clock::{Anchor, Relation},
    ffi::*,
};
use objc2::{msg_send, runtime::Bool, sel};
use objc2_core_foundation::{CFGetTypeID, CFRetained, CFType};
use std::{
    ptr::{self, NonNull},
    sync::{Arc, Mutex, TryLockError},
    time::Instant,
};
pub(super) type Shared = Arc<Mutex<Option<Arc<Clock>>>>;
pub(crate) struct Clock {
    source: CFRetained<CFType>,
    host: CFRetained<CFType>,
    origin: Instant,
}
// SAFETY: Own +1 references to read-only CMClock synchronization objects, the
// same objects the SDK documents for conversion in sample delegate callbacks.
// Only CMClock/CMSync read functions and CF retain/release access them. The
// Objective-C capture session is still read exclusively on its source owner.
unsafe impl Send for Clock {}
unsafe impl Sync for Clock {}
fn session_clock(session: &AVCaptureSession) -> *mut ClockObject {
    // synchronizationClock was introduced in macOS12.3. Keep the declared12.0
    // minimum by selecting the legacy getter only when the selector is absent.
    let modern: Bool = unsafe { msg_send![session,respondsToSelector:sel!(synchronizationClock)] };
    unsafe {
        if modern.as_bool() {
            session.synchronizationClock()
        } else {
            #[cfg(target_os = "macos")]
            {
                session.masterClock()
            }
            #[cfg(target_os = "ios")]
            {
                ptr::null_mut()
            }
        }
    }
}
fn retain(raw: *mut ClockObject) -> Result<CFRetained<CFType>> {
    if raw.is_null()
        || CFGetTypeID(Some(unsafe { &*raw.cast::<CFType>() })) != unsafe { CMClockGetTypeID() }
    {
        return Err(Error::Time);
    }
    Ok(unsafe { CFRetained::retain(NonNull::new(raw.cast::<CFType>()).ok_or(Error::Time)?) })
}
fn raw(value: &CFRetained<CFType>) -> Handle {
    CFRetained::as_ptr(value).as_ptr().cast()
}
impl Clock {
    pub(super) fn new(session: &AVCaptureSession, origin: Instant) -> Result<Arc<Self>> {
        // SAFETY: The retained SDK session supplies a borrowed CMClock.
        unsafe { Self::from_sync_clock(session_clock(session), origin) }
    }
    /// The caller obtained this clock from its actual SDK source. No session,
    /// stream or media sample is retained or made Send by this constructor.
    /// # Safety
    /// A nonnull pointer must be a live borrowed CoreFoundation object from the
    /// SDK synchronization-clock getter. The caller keeps its source alive.
    pub(crate) unsafe fn from_sync_clock(
        clock: *mut ClockObject,
        origin: Instant,
    ) -> Result<Arc<Self>> {
        if Instant::now() < origin {
            return Err(Error::Time);
        }
        let source = retain(clock)?;
        let host = retain(unsafe { CMClockGetHostTimeClock() })?;
        Ok(Arc::new(Self {
            source,
            host,
            origin,
        }))
    }
    pub(super) fn check(&self, session: &AVCaptureSession) -> Result<()> {
        self.check_sync_clock(session_clock(session))
    }
    pub(crate) fn check_sync_clock(&self, clock: *mut ClockObject) -> Result<()> {
        if ptr::eq(clock.cast(), raw(&self.source))
            && ptr::eq(unsafe { CMClockGetHostTimeClock() }.cast(), raw(&self.host))
        {
            Ok(())
        } else {
            Err(Error::Changed)
        }
    }
    pub(crate) fn project(&self, source: Time) -> Result<Stamp> {
        if !source.valid() {
            crate::video_source::macos::note_time_fault("ungültiger Bildzeitpunkt der Kamera");
            return Err(Error::Time);
        }
        let before = Instant::now();
        let host_now = unsafe { CMClockGetTime(raw(&self.host).cast()) };
        let after = Instant::now();
        let anchor = Anchor::new(self.origin, before, host_now, after)?;
        let mut relation = Relation {
            rate: f64::NAN,
            source_anchor: Time::default(),
            host_anchor: Time::default(),
        };
        let status = unsafe {
            CMSyncGetRelativeRateAndAnchorTime(
                raw(&self.source),
                raw(&self.host),
                &mut relation.rate,
                &mut relation.source_anchor,
                &mut relation.host_anchor,
            )
        };
        if status != 0 {
            return Err(Error::Platform("Mac-Kamera-Uhrkorrelation", status));
        }
        anchor.map(source, relation, Instant::now())
    }
}
pub(super) fn read(shared: &Shared) -> Result<Option<Arc<Clock>>> {
    match shared.try_lock() {
        Ok(value) => Ok(value.clone()),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Poisoned(_)) => Err(Error::State),
    }
}
