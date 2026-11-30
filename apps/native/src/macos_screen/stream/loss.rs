//! First terminal ingress cause, without logging or allocation on the callback.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Reason {
    CallbackSkipped = 1,
    MutexBusy,
    Capacity,
    ClosedCopy,
    AbandonedCopy,
    ClockUnavailable,
    SequenceGap,
}
impl Reason {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::CallbackSkipped => "callback-skipped",
            Self::MutexBusy => "ingress-mutex-busy",
            Self::Capacity => "ingress-capacity",
            Self::ClosedCopy => "closed-during-copy",
            Self::AbandonedCopy => "abandoned-during-copy",
            Self::ClockUnavailable => "source-clock-unavailable",
            Self::SequenceGap => "sequence-gap",
        }
    }
}

#[derive(Default)]
pub(super) struct First(AtomicU8);
impl First {
    pub(super) fn note(&self, reason: Reason) {
        let _ = self
            .0
            .compare_exchange(0, reason as u8, Ordering::Release, Ordering::Relaxed);
    }
    pub(super) fn get(&self) -> Option<Reason> {
        match self.0.load(Ordering::Acquire) {
            0 => None,
            1 => Some(Reason::CallbackSkipped),
            2 => Some(Reason::MutexBusy),
            3 => Some(Reason::Capacity),
            4 => Some(Reason::ClosedCopy),
            5 => Some(Reason::AbandonedCopy),
            6 => Some(Reason::ClockUnavailable),
            7 => Some(Reason::SequenceGap),
            _ => unreachable!("only Reason discriminants are stored"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn later_concurrent_failures_cannot_replace_the_first_cause() {
        let first = std::sync::Arc::new(First::default());
        assert_eq!(first.get(), None);
        first.note(Reason::MutexBusy);
        let threads = (0..8)
            .map(|_| {
                let first = first.clone();
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        first.note(Reason::Capacity);
                        assert_eq!(first.get(), Some(Reason::MutexBusy));
                    }
                })
            })
            .collect::<Vec<_>>();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(first.get(), Some(Reason::MutexBusy));
    }
}
