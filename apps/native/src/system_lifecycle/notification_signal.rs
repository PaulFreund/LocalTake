//! Owned admission for copied OS blocks. Retirement is not a callback join.
use super::Lifecycle;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy)]
pub(super) enum PowerEvent {
    Sleep,
    Wake,
}

struct State {
    retired: AtomicBool,
    signal: Lifecycle,
}

pub(super) struct Notifications(Arc<State>);
#[derive(Clone)]
pub(super) struct Callback(Arc<State>);

impl Notifications {
    pub(super) fn new(signal: Lifecycle) -> Self {
        Self(Arc::new(State {
            retired: AtomicBool::new(false),
            signal,
        }))
    }
    pub(super) fn callback(&self) -> Callback {
        Callback(self.0.clone())
    }
    pub(super) fn retire(&self) {
        self.0.retired.store(true, Ordering::Release);
    }
}
impl Drop for Notifications {
    fn drop(&mut self) {
        self.retire();
    }
}
impl Callback {
    fn admit(&self) -> Option<&Lifecycle> {
        (!self.0.retired.load(Ordering::Acquire)).then_some(&self.0.signal)
    }
    pub(super) fn publish(&self, event: PowerEvent) {
        // An already admitted call may finish during retirement. Its block owns
        // this Arc, so it can only touch its own still-live, old Lifecycle.
        // No user/UI pointer, queue, worker, OS call or join is captured here.
        if let Some(signal) = self.admit() {
            match event {
                PowerEvent::Sleep => signal.suspend(),
                PowerEvent::Wake => signal.resume(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_coalesce_duplicates_and_latch_a_quick_sleep_wake() {
        let signal = Lifecycle::default();
        let owner = Notifications::new(signal.clone());
        let callback = owner.callback();
        callback.publish(PowerEvent::Wake);
        assert_eq!(signal.interruption_count(), 0);
        for _ in 0..100 {
            callback.publish(PowerEvent::Sleep);
        }
        assert!(signal.is_suspended());
        assert_eq!(signal.interruption_count(), 1);
        callback.publish(PowerEvent::Wake);
        callback.publish(PowerEvent::Wake);
        assert!(!signal.is_suspended());
        assert_eq!(signal.interruption_count(), 1);
        callback.publish(PowerEvent::Sleep);
        assert_eq!(signal.interruption_count(), 2);
    }

    #[test]
    fn retirement_blocks_late_sleep_and_wake_and_is_idempotent() {
        let signal = Lifecycle::default();
        let owner = Notifications::new(signal.clone());
        let callback = owner.callback();
        callback.publish(PowerEvent::Sleep);
        owner.retire();
        owner.retire();
        callback.publish(PowerEvent::Wake);
        assert!(signal.is_suspended());
        signal.resume();
        drop(owner);
        callback.publish(PowerEvent::Sleep);
        assert!(!signal.is_suspended());
        assert_eq!(signal.interruption_count(), 1);
    }

    #[test]
    fn old_callbacks_cannot_affect_a_new_monitor() {
        let old_signal = Lifecycle::default();
        let old = Notifications::new(old_signal.clone());
        let callback = old.callback();
        drop(old);
        let signal = Lifecycle::default();
        let owner = Notifications::new(signal.clone());
        let fresh = owner.callback();
        callback.publish(PowerEvent::Sleep);
        fresh.publish(PowerEvent::Sleep);
        callback.publish(PowerEvent::Wake);
        assert_eq!(old_signal.interruption_count(), 0);
        assert_eq!(signal.interruption_count(), 1);
        assert!(signal.is_suspended());
    }

    #[test]
    fn partial_registration_unwind_retires_copied_callbacks() {
        let signal = Lifecycle::default();
        let owner = Notifications::new(signal.clone());
        let callback = owner.callback();
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let _registration = owner;
                panic!("synthetic registration failure");
            }))
            .is_err()
        );
        callback.publish(PowerEvent::Sleep);
        assert_eq!(signal.interruption_count(), 0);
    }

    #[test]
    fn admitted_callback_owns_old_state_until_its_actual_join() {
        let signal = Lifecycle::default();
        let owner = Notifications::new(signal.clone());
        let weak = Arc::downgrade(&owner.0);
        let callback = owner.callback();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (finish_tx, finish_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let admitted = callback.admit().unwrap();
            entered_tx.send(()).unwrap();
            finish_rx.recv().unwrap(); // Test-only pause after actual admission.
            admitted.suspend();
            callback.publish(PowerEvent::Wake); // Retired: must be ignored.
        });
        entered_rx.recv().unwrap();
        drop(owner);
        assert!(weak.upgrade().is_some());
        finish_tx.send(()).unwrap();
        worker.join().unwrap();
        assert!(signal.is_suspended());
        assert_eq!(signal.interruption_count(), 1);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn concurrent_duplicate_callbacks_use_the_same_bounded_signal() {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<Callback>();
        let signal = Lifecycle::default();
        let owner = Notifications::new(signal.clone());
        for event in [PowerEvent::Sleep, PowerEvent::Wake] {
            let workers: Vec<_> = (0..2)
                .map(|_| {
                    let callback = owner.callback();
                    std::thread::spawn(move || {
                        for _ in 0..100 {
                            callback.publish(event);
                        }
                    })
                })
                .collect();
            for worker in workers {
                worker.join().unwrap();
            }
        }
        assert_eq!(signal.interruption_count(), 1);
        assert!(!signal.is_suspended());
    }
}
