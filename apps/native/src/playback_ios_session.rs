//! Session lifetime hook on the existing Playback Worker. No second worker,
//! native object, queue constructor or assumed acknowledgement is introduced.
use super::*;
use crate::ios_audio::session::{OutputAccess, OutputTicket};
use std::sync::atomic::{AtomicU8, Ordering};

pub(super) struct Reservation {
    access: OutputAccess,
    ticket: Mutex<Option<OutputTicket>>,
    // 0: no native creation attempted, 1: possibly live, 2: proven disposed,
    // 3: unconfirmed release, permanent for this worker.
    native: AtomicU8,
}
impl Signal {
    pub(crate) fn bind_ios_session(&self, access: OutputAccess) -> Result<()> {
        if self.stopped() || self.ios_session.get().is_some() {
            return Err("iOS-Ausgabeauftrag nicht mehr verfügbar.");
        }
        let ticket = access
            .claim()
            .map_err(|_| "iOS-Audiosession für Ausgabe nicht bereit.")?;
        self.ios_session
            .set(Reservation {
                access,
                ticket: Mutex::new(Some(ticket)),
                native: AtomicU8::new(0),
            })
            .map_err(|_| "iOS-Ausgabeauftrag bereits gebunden.")
    }
    pub(super) fn ios_current(&self) -> bool {
        self.ios_session
            .get()
            .is_none_or(|r| r.access.check().is_ok())
    }
    /// A native provider must call this BEFORE the first queue-creating FFI.
    /// An error must leave it without starting or creating native IO.
    pub(crate) fn ios_queue_attempt(&self) -> Result<()> {
        let r = self.ios_session.get().ok_or("iOS-Ausgabeauftrag fehlt.")?;
        r.access
            .check()
            .map_err(|_| "iOS-Ausgabeauftrag unterbrochen.")?;
        r.native
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| "iOS-Ausgabe bereits angelegt.")
    }
    /// Called after synchronous Stop/drain/Dispose acknowledgement, including
    /// partial constructor failure. False is permanent; never infer release.
    pub(crate) fn ios_queue_disposed(&self, released: bool) {
        if let Some(r) = self.ios_session.get() {
            if released {
                let _ = r
                    .native
                    .compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire);
            } else {
                r.native.store(3, Ordering::Release);
                r.access.failed_release();
            }
        }
    }
    pub(super) fn ios_joined(&self, thread_joined: bool) -> bool {
        let Some(r) = self.ios_session.get() else {
            return thread_joined;
        };
        let (ticket, poisoned) = {
            let (mut guard, poisoned) = match r.ticket.lock() {
                Ok(ticket) => (ticket, false),
                Err(poisoned) => (poisoned.into_inner(), true),
            };
            (guard.take(), poisoned)
        };
        let released =
            thread_joined && !poisoned && matches!(r.native.load(Ordering::Acquire), 0 | 2);
        if let Some(ticket) = ticket {
            ticket.joined(released);
        }
        released
    }
}
#[cfg(test)]
#[path = "playback_ios_session_tests.rs"]
mod tests;
