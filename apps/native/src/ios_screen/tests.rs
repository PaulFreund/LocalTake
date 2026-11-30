//! Exercise the real owner with an asynchronous synthetic SDK. No Apple API,
//! screen, camera, microphone, window, room or original store starts here.
use super::*;
use std::{
    sync::{Condvar, atomic::AtomicUsize},
    thread::{self, ThreadId},
    time::Duration,
};

#[derive(Default)]
struct Sdk {
    calls: Mutex<Vec<(&'static str, ThreadId)>>,
    callbacks: Mutex<Option<Callbacks>>,
    start_error: Mutex<Option<Error>>,
    check_error: Mutex<Option<Error>>,
    sync_start: AtomicBool,
    sync_stop: AtomicBool,
}
struct Fake(Arc<Sdk>);
impl Sdk {
    fn call(&self, name: &'static str) {
        self.calls
            .lock()
            .unwrap()
            .push((name, thread::current().id()));
    }
    fn names(&self) -> Vec<&'static str> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(name, _)| *name)
            .collect()
    }
    fn callbacks(&self) -> Callbacks {
        self.callbacks.lock().unwrap().as_ref().unwrap().clone()
    }
}
impl Backend for Fake {
    fn start(&mut self, callbacks: Callbacks) -> Result<()> {
        self.0.call("start");
        if let Some(error) = *self.0.start_error.lock().unwrap() {
            return Err(error);
        }
        *self.0.callbacks.lock().unwrap() = Some(callbacks.clone());
        if self.0.sync_start.load(Ordering::Acquire) {
            callbacks.started(Ok(()));
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        self.0.call("check");
        self.0.check_error.lock().unwrap().map_or(Ok(()), Err)
    }
    fn stop(&mut self, callbacks: Callbacks) {
        self.0.call("stop");
        if self.0.sync_stop.load(Ordering::Acquire) {
            callbacks.stopped(Ok(()));
        }
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.0.call("drop");
    }
}
struct Harness {
    lifecycle: Lifecycle,
    occupied: Arc<AtomicBool>,
    wakes: Arc<AtomicUsize>,
    sdk: Arc<Sdk>,
}
impl Harness {
    fn new() -> Self {
        Self {
            lifecycle: Lifecycle::default(),
            occupied: Default::default(),
            wakes: Default::default(),
            sdk: Default::default(),
        }
    }
    fn open(&self) -> Owner<Fake> {
        let wakes = self.wakes.clone();
        Owner::start(
            Consent::app_screen(self.lifecycle.clone()).unwrap(),
            self.occupied.clone(),
            Fake(self.sdk.clone()),
            Arc::new(move || {
                wakes.fetch_add(1, Ordering::AcqRel);
            }),
        )
        .unwrap()
    }
    fn finish(&self, mut owner: Owner<Fake>) {
        owner.shared.close(None);
        owner.poll();
        self.sdk.callbacks().stopped(Ok(()));
        assert!(matches!(owner.poll(), Phase::Ended(_)));
        assert!(!self.occupied.load(Ordering::Acquire));
    }
}

#[test]
fn consent_is_inert_and_a_short_interruption_invalidates_an_unconsumed_choice() {
    let h = Harness::new();
    let consent = Consent::app_screen(h.lifecycle.clone()).unwrap();
    assert!(h.sdk.names().is_empty());
    assert!(!h.occupied.load(Ordering::Acquire));
    h.lifecycle.suspend();
    h.lifecycle.resume();
    let result = Owner::start(
        consent,
        h.occupied.clone(),
        Fake(h.sdk.clone()),
        Arc::new(|| {}),
    );
    assert!(matches!(result, Err(Error::Interrupted)));
    assert_eq!(h.sdk.names(), ["drop"]); // No SDK start/check/stop.
    assert!(!h.occupied.load(Ordering::Acquire));
    let owner = h.open(); // A fresh explicit action is required.
    h.sdk.callbacks().started(Ok(()));
    h.finish(owner);
}

#[test]
fn initially_suspended_app_cannot_create_screen_consent() {
    let lifecycle = Lifecycle::initially_suspended();
    assert!(matches!(
        Consent::app_screen(lifecycle.clone()),
        Err(Error::Interrupted)
    ));
    lifecycle.resume();
    assert!(Consent::app_screen(lifecycle).is_ok());
}

#[test]
fn video_waits_for_start_ack_audio_is_never_touched_and_unknown_kind_closes() {
    let h = Harness::new();
    let mut owner = h.open();
    let cb = h.sdk.callbacks();
    assert_eq!(owner.poll(), Phase::Starting);
    assert!(!cb.sample(0, false, || panic!("pre-start video inspected")));
    cb.started(Ok(()));
    assert_eq!(owner.poll(), Phase::Running);
    for audio in [1, 2] {
        assert!(!cb.sample(audio, false, || panic!("audio inspected")));
    }
    assert!(cb.sample(0, false, || Ok(())));
    assert!(!cb.sample(3, false, || panic!("unknown sample inspected")));
    assert_eq!(owner.poll(), Phase::Closing);
    assert!(!cb.sample(0, false, || panic!("closing video inspected")));
    cb.stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Ended(Err(Error::Sample)));
    assert_eq!(h.sdk.names().iter().filter(|&&n| n == "stop").count(), 1);
}

#[test]
fn cancel_during_system_start_waits_for_late_ack_then_stops_exactly_once() {
    let h = Harness::new();
    let mut owner = h.open();
    let cb = h.sdk.callbacks();
    owner.shared.close(None);
    for _ in 0..5 {
        assert_eq!(owner.poll(), Phase::Closing);
    }
    assert_eq!(h.sdk.names(), ["start"]);
    assert!(h.occupied.load(Ordering::Acquire));
    cb.stopped(Ok(())); // Unsolicited/early stop reply is not an acknowledgement.
    assert_eq!(owner.poll(), Phase::Closing);
    cb.started(Ok(()));
    assert_eq!(owner.poll(), Phase::Closing);
    cb.started(Ok(()));
    owner.poll();
    assert_eq!(h.sdk.names(), ["start", "stop"]);
    assert!(!cb.sample(0, false, || panic!("cancelled start revived")));
    cb.stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Ended(Ok(())));
    assert_eq!(h.sdk.names(), ["start", "stop", "drop"]);
    cb.started(Ok(()));
    cb.stopped(Err(Error::Platform));
    assert_eq!(owner.poll(), Phase::Ended(Ok(())));
}

#[test]
fn synchronous_sdk_replies_do_not_run_under_the_shared_mutex() {
    let h = Harness::new();
    h.sdk.sync_start.store(true, Ordering::Release);
    h.sdk.sync_stop.store(true, Ordering::Release);
    let mut owner = h.open();
    assert_eq!(owner.poll(), Phase::Running);
    owner.shared.close(None);
    assert_eq!(owner.poll(), Phase::Ended(Ok(())));
    assert_eq!(h.sdk.names(), ["start", "check", "stop", "drop"]);
}

#[test]
fn failed_preflight_releases_without_issuing_stop_or_waiting_for_a_callback() {
    let h = Harness::new();
    *h.sdk.start_error.lock().unwrap() = Some(Error::Unavailable);
    let result = Owner::start(
        Consent::app_screen(h.lifecycle.clone()).unwrap(),
        h.occupied.clone(),
        Fake(h.sdk.clone()),
        Arc::new(|| {}),
    );
    assert!(matches!(result, Err(Error::Unavailable)));
    assert_eq!(h.sdk.names(), ["start", "drop"]);
    assert!(!h.occupied.load(Ordering::Acquire));
}

#[test]
fn asynchronous_start_failure_still_requires_sdk_retirement() {
    let h = Harness::new();
    let mut owner = h.open();
    let cb = h.sdk.callbacks();
    cb.started(Err(Error::Platform));
    assert_eq!(owner.poll(), Phase::Closing);
    assert_eq!(h.sdk.names(), ["start", "stop"]);
    assert!(h.occupied.load(Ordering::Acquire));
    cb.stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Ended(Err(Error::Platform)));
    assert!(!h.occupied.load(Ordering::Acquire));
}

#[test]
fn lifecycle_closes_without_samples_and_resume_does_not_rearm_the_old_callback() {
    let h = Harness::new();
    let mut owner = h.open();
    let cb = h.sdk.callbacks();
    cb.started(Ok(()));
    assert_eq!(owner.poll(), Phase::Running);
    h.lifecycle.suspend();
    h.lifecycle.resume();
    assert_eq!(owner.poll(), Phase::Closing);
    assert!(!cb.sample(0, false, || panic!("old generation copied")));
    cb.stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Ended(Err(Error::Interrupted)));
    let mut next = h.open();
    let fresh = h.sdk.callbacks();
    fresh.started(Ok(()));
    assert_eq!(next.poll(), Phase::Running);
    cb.started(Ok(()));
    cb.stopped(Ok(()));
    assert!(!cb.sample(0, false, || panic!("old callback reused new lease")));
    assert!(fresh.sample(0, false, || Ok(())));
    h.finish(next);
}

#[test]
fn recorder_state_loss_and_callback_error_both_close_the_gate() {
    for callback_error in [false, true] {
        let h = Harness::new();
        let mut owner = h.open();
        let cb = h.sdk.callbacks();
        cb.started(Ok(()));
        if callback_error {
            assert!(!cb.sample(0, true, || panic!("error sample inspected")));
        } else {
            *h.sdk.check_error.lock().unwrap() = Some(Error::Interrupted);
        }
        assert_eq!(owner.poll(), Phase::Closing);
        cb.stopped(Ok(()));
        assert_eq!(
            owner.poll(),
            Phase::Ended(Err(if callback_error {
                Error::Platform
            } else {
                Error::Interrupted
            }))
        );
    }
}

#[test]
fn a_panicking_or_failed_consumer_cannot_unwind_across_the_sdk_or_publish_more() {
    for panicking in [false, true] {
        let h = Harness::new();
        let mut owner = h.open();
        let cb = h.sdk.callbacks();
        cb.started(Ok(()));
        assert!(!cb.sample(0, false, || {
            if panicking {
                panic!("synthetic consumer failure");
            }
            Err(Error::Sample)
        }));
        assert_eq!(owner.shared.lock().inflight, 0);
        assert!(!cb.sample(0, false, || panic!("failed consumer reopened")));
        assert_eq!(owner.poll(), Phase::Closing);
        cb.stopped(Ok(()));
        assert_eq!(
            owner.poll(),
            Phase::Ended(Err(if panicking {
                Error::State
            } else {
                Error::Sample
            }))
        );
    }
}

#[test]
fn stop_ack_does_not_release_before_the_actual_inflight_callback_returns() {
    let h = Harness::new();
    let mut owner = h.open();
    let cb = h.sdk.callbacks();
    cb.started(Ok(()));
    let barrier = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let gate = barrier.clone();
    let remote = cb.clone();
    let worker = thread::spawn(move || {
        remote.sample(0, false, || {
            let (lock, changed) = &*gate;
            let mut state = lock.lock().unwrap();
            state.0 = true;
            changed.notify_all();
            let (state, wait) = changed
                .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
                .unwrap();
            assert!(!wait.timed_out() && state.1, "test gate was not released");
            Ok(())
        })
    });
    let (lock, changed) = &*barrier;
    let (state, wait) = changed
        .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(5), |s| !s.0)
        .unwrap();
    assert!(!wait.timed_out() && state.0, "video callback did not enter");
    drop(state);
    assert!(!cb.sample(0, false, || panic!("parallel unbounded copy admitted")));
    owner.shared.close(None);
    assert_eq!(owner.poll(), Phase::Closing);
    cb.stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Closing);
    assert!(h.occupied.load(Ordering::Acquire));
    assert!(!h.sdk.names().contains(&"drop"));
    {
        let mut state = lock.lock().unwrap();
        state.1 = true;
        changed.notify_all();
    }
    assert!(!worker.join().unwrap());
    assert_eq!(owner.poll(), Phase::Ended(Ok(())));
    assert!(!h.occupied.load(Ordering::Acquire));
    let owning_thread = thread::current().id();
    assert!(
        h.sdk
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|(_, id)| *id == owning_thread)
    );
}

#[test]
fn duplicate_start_cannot_take_a_live_or_pending_retirement_permit() {
    let h = Harness::new();
    let mut owner = h.open();
    let cb = h.sdk.callbacks();
    cb.started(Ok(()));
    for closing in [false, true] {
        if closing {
            owner.shared.close(None);
            owner.poll();
        }
        let other = Arc::new(Sdk::default());
        let result = Owner::start(
            Consent::app_screen(h.lifecycle.clone()).unwrap(),
            h.occupied.clone(),
            Fake(other.clone()),
            Arc::new(|| {}),
        );
        assert!(matches!(result, Err(Error::Busy)));
        assert_eq!(other.names(), ["drop"]);
    }
    cb.stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Ended(Ok(())));
    h.finish({
        let next = h.open();
        h.sdk.callbacks().started(Ok(()));
        next
    });
}

#[test]
fn failed_stop_or_exceptional_owner_drop_never_releases_an_unknown_sdk_owner() {
    for stop_error in [false, true] {
        let h = Harness::new();
        let mut owner = h.open();
        let cb = h.sdk.callbacks();
        cb.started(Ok(()));
        owner.shared.close(None);
        owner.poll();
        if stop_error {
            cb.stopped(Err(Error::Platform));
            assert_eq!(owner.poll(), Phase::Retained(Error::Platform));
            cb.stopped(Ok(())); // A second completion cannot rewrite the first.
            assert_eq!(owner.poll(), Phase::Retained(Error::Platform));
        }
        drop(owner);
        assert!(h.occupied.load(Ordering::Acquire));
        assert!(!h.sdk.names().contains(&"drop"));
        assert!(!cb.sample(0, false, || panic!("abandoned owner copied")));
    }
}
