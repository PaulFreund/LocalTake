//! One fixed process slot for the already exclusive AudioQueue registration.
//! Property callbacks carry an opaque integer generation, never a Rust address.
//! They only latch atomics; no queue API, allocation, lock or executor work.
use super::{Error, Result, ffi};
use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
};

const CHANGED: usize = 1;
const CLOSED: usize = 2;
const MAX_TOKEN: usize = (i32::MAX as usize) & !3;
static EVENTS: Slot = Slot::new();

pub(crate) struct Slot {
    next: AtomicUsize,
    state: AtomicUsize,
    queue: AtomicPtr<ffi::Queue>,
}
#[derive(Clone, Copy)]
pub(crate) struct Token<'a> {
    slot: &'a Slot,
    value: usize,
}
impl Slot {
    pub(crate) const fn new() -> Self {
        Self {
            next: AtomicUsize::new(4),
            state: AtomicUsize::new(0),
            queue: AtomicPtr::new(ptr::null_mut()),
        }
    }
    // The existing native Permit must remain held from before reserve/bind
    // through acknowledged Dispose. A changed token does not release it.
    pub(crate) fn reserve(&self) -> Result<Token<'_>> {
        let prior = self.state.load(Ordering::Acquire);
        if prior != 0 && prior & 3 == 0 {
            return Err(Error::Unavailable);
        }
        let value = self.next.load(Ordering::Acquire);
        if value == 0 || value & 3 != 0 || value >= MAX_TOKEN {
            return Err(Error::Unavailable);
        }
        // One source owner under Permit; fail closed on unexpected contention
        // instead of a retry loop or a wrapping generation increment.
        self.next
            .compare_exchange(value, value + 4, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Unavailable)?;
        self.state
            .compare_exchange(prior, value, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Unavailable)?;
        self.queue.store(ptr::null_mut(), Ordering::Release);
        Ok(Token { slot: self, value })
    }
    pub(crate) fn notify(&self, context: *mut c_void, queue: *mut ffi::Queue, property: u32) {
        let value = context.addr();
        if value == 0
            || value > MAX_TOKEN
            || value & 3 != 0
            || queue.is_null()
            || !matches!(property, ffi::CURRENT_DEVICE | ffi::STREAM_DESCRIPTION)
            || self.queue.load(Ordering::Acquire) != queue
        {
            return;
        }
        // A delayed event cannot retire another generation, even if the OS
        // reuses the exact queue address. Changed stays sticky until close.
        let _ = self.state.compare_exchange(
            value,
            value | CHANGED,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}
impl Token<'_> {
    pub(crate) fn context(self) -> *mut c_void {
        // Only round-tripped as SDK custom data; never dereferenced by Rust.
        ptr::without_provenance_mut(self.value)
    }
    pub(crate) fn bind(self, queue: *mut ffi::Queue) -> Result<()> {
        if queue.is_null() || self.slot.state.load(Ordering::Acquire) != self.value {
            return Err(Error::State);
        }
        // Source owner binds once, before installing either listener. The
        // existing Permit excludes another reserve/bind through disposal.
        self.slot
            .queue
            .compare_exchange(ptr::null_mut(), queue, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::State)?;
        self.check()
    }
    pub(crate) fn check(self) -> Result<()> {
        match self.slot.state.load(Ordering::Acquire) {
            state if state == self.value || state == self.value | CLOSED => Ok(()),
            _ => Err(Error::Unavailable),
        }
    }
    pub(crate) fn admit(self, queue: *mut ffi::Queue) -> Result<()> {
        if queue.is_null() || self.slot.queue.load(Ordering::Acquire) != queue {
            return Err(Error::Input);
        }
        if self.slot.state.load(Ordering::Acquire) == self.value {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }
    pub(crate) fn close(self) {
        // Preserve CHANGED. Owner close cannot erase the failure before the
        // final event check or allow ordinary late callbacks to admit input.
        let _ = self.slot.state.compare_exchange(
            self.value,
            self.value | CLOSED,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}
pub(crate) fn reserve() -> Result<Token<'static>> {
    EVENTS.reserve()
}
pub(crate) extern "C" fn changed(context: *mut c_void, queue: *mut ffi::Queue, property: u32) {
    EVENTS.notify(context, queue, property);
}

#[cfg(test)]
mod tests;
