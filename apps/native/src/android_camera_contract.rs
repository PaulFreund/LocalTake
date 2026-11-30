//! Shared policy for the Android JNI boundary. No OS, identifiers or media here.
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

struct Owner<T> {
    wake: i64,
    activity: i64,
    capture: i64,
    notify: T,
}

/// A single process owner, with positive, never-reused callback tokens. This
/// slot is retained through a failed/late join, not retired by a stop request.
pub(crate) struct Registry<T> {
    last: i64,
    owner: Option<Owner<T>>,
}
impl<T: Clone> Registry<T> {
    pub(crate) const fn new() -> Self {
        Self {
            last: 0,
            owner: None,
        }
    }
    pub(crate) fn claim(&mut self, activity: i64, notify: T) -> Option<i64> {
        if activity <= 0 || self.owner.is_some() {
            return None;
        }
        let wake = self.last.checked_add(1)?;
        self.last = wake;
        self.owner = Some(Owner {
            wake,
            activity,
            capture: 0,
            notify,
        });
        Some(wake)
    }
    pub(crate) fn bind(&mut self, wake: i64, activity: i64, capture: i64) -> bool {
        let Some(owner) = &mut self.owner else {
            return false;
        };
        if wake <= 0
            || capture <= 0
            || owner.wake != wake
            || owner.activity != activity
            || (owner.capture != 0 && owner.capture != capture)
        {
            return false;
        }
        owner.capture = capture;
        true
    }
    pub(crate) fn changed(&mut self, wake: i64, activity: i64, capture: i64) -> Option<T> {
        // A callback may precede the factory return. Its exact positive tuple
        // may wake the worker but cannot replace the factory's later binding.
        if !self.bind(wake, activity, capture) {
            return None;
        }
        Some(self.owner.as_ref()?.notify.clone())
    }
    pub(crate) fn retire(&mut self, wake: i64) -> bool {
        if self.owner.as_ref().is_none_or(|owner| owner.wake != wake) {
            return false;
        }
        self.owner = None;
        true
    }
}

/// Release runs once after success, error or Rust unwind. JNI callers clear
/// pending exceptions inside release before making any further Java call.
/// The first processing error/panic stays primary if release also fails.
pub(crate) fn with_release<C, T, E>(
    context: &mut C,
    use_packet: impl FnOnce(&mut C) -> Result<T, E>,
    release: impl FnOnce(&mut C) -> Result<(), E>,
) -> Result<T, E> {
    let result = catch_unwind(AssertUnwindSafe(|| use_packet(context)));
    let released = catch_unwind(AssertUnwindSafe(|| release(context)));
    match result {
        Err(panic) => resume_unwind(panic),
        Ok(Err(error)) => Err(error),
        Ok(Ok(value)) => match released {
            Err(panic) => resume_unwind(panic),
            Ok(result) => result.map(|()| value),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callbacks_cannot_replace_an_owner_or_retire_a_new_generation() {
        let mut r = Registry::new();
        assert_eq!(r.claim(0, 10), None);
        let first = r.claim(1, 10).unwrap();
        assert_eq!(r.changed(first, 1, 7), Some(10)); // callback before factory return
        assert!(!r.bind(first, 1, 8));
        assert!(r.bind(first, 1, 7));
        for tuple in [
            (0, 1, 7),
            (first, 0, 7),
            (first, 1, 0),
            (first, 2, 7),
            (first, 1, 8),
            (first + 1, 1, 7),
        ] {
            assert_eq!(r.changed(tuple.0, tuple.1, tuple.2), None);
        }
        assert_eq!(r.claim(2, 20), None); // stop/timeout does not remove the slot
        assert!(!r.retire(first + 1));
        assert!(r.retire(first));
        let second = r.claim(2, 20).unwrap();
        assert!(second > first && !r.retire(first));
        assert_eq!(r.changed(first, 1, 7), None);
        assert_eq!(r.changed(second, 2, 9), Some(20));
    }
    #[test]
    fn exhausted_tokens_never_wrap_or_reuse() {
        let mut r = Registry {
            last: i64::MAX - 1,
            owner: None,
        };
        assert_eq!(r.claim(1, ()), Some(i64::MAX));
        assert!(r.retire(i64::MAX));
        assert_eq!(r.claim(2, ()), None);
    }
    #[test]
    fn packet_release_is_exactly_once_including_errors_and_unwind() {
        for fail in [false, true] {
            let mut releases = 0;
            let result = with_release(
                &mut releases,
                |_| if fail { Err(7) } else { Ok(5) },
                |n| {
                    *n += 1;
                    Ok(())
                },
            );
            assert_eq!(result, if fail { Err(7) } else { Ok(5) });
            assert_eq!(releases, 1);
        }
        let mut releases = 0;
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _: Result<(), ()> = with_release(
                &mut releases,
                |_| panic!("consumer"),
                |n| {
                    *n += 1;
                    Ok(())
                },
            );
        }));
        assert!(result.is_err());
        assert_eq!(releases, 1);
        assert_eq!(
            with_release(&mut (), |_| Err::<(), _>(7), |_| Err(9)),
            Err(7)
        );
        assert_eq!(
            with_release(&mut (), |_| Ok::<_, i32>(5), |_| Err(9)),
            Err(9)
        );
    }
}
