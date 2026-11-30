use super::*;
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn until(mut check: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn early_close_waits_for_attachment_and_actual_worker_exit() {
    let (stop, mut stopped) = oneshot::channel();
    let retired = Rc::new(Cell::new(0));
    let proof = retired.clone();
    let exited = Arc::new(AtomicBool::new(false));
    let done = exited.clone();
    let mut owner = SessionClose::new(stop, move || {
        assert!(done.load(Ordering::Acquire));
        proof.set(proof.get() + 1);
        Ok(())
    });
    owner.request();
    owner.request();
    assert_eq!(stopped.try_recv(), Ok(()));
    assert!(!owner.poll());
    assert_eq!(retired.get(), 0);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    struct Release(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap() = true;
            self.0.1.notify_all();
        }
    }
    let _release = Release(gate.clone());
    let worker = std::thread::spawn(move || {
        let mut open = held.0.lock().unwrap();
        while !*open {
            open = held.1.wait(open).unwrap();
        }
        exited.store(true, Ordering::Release);
        Ok(())
    });
    owner.attach(worker);
    assert!(!owner.poll());
    assert!(!owner.evidence().worker_joined);
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    until(|| owner.poll());
    assert!(owner.evidence().worker_joined && owner.evidence().selections_retired);
    owner.request();
    assert!(owner.poll());
    assert_eq!(retired.get(), 1);
    assert_eq!(owner.result(), Ok(()));
}

#[test]
fn joined_worker_does_not_release_queue_until_selection_retirement_succeeds() {
    let (stop, stopped) = oneshot::channel();
    let release = Rc::new(Cell::new(false));
    let ready = release.clone();
    let mut owner = SessionClose::new(stop, move || {
        if ready.get() {
            Ok(())
        } else {
            Err("Consent still held".into())
        }
    });
    owner.attach(std::thread::spawn(move || {
        stopped.blocking_recv().unwrap();
        Ok(())
    }));
    owner.request();
    until(|| {
        owner.poll();
        owner.evidence().worker_joined
    });
    assert!(!owner.poll());
    assert_eq!(
        owner.evidence().retirement_error.as_deref(),
        Some("Consent still held")
    );
    release.set(true);
    assert!(owner.poll());
    assert!(owner.evidence().retirement_error.is_none());
}

#[test]
fn io_failure_and_panic_remain_visible_after_actual_join_and_retirement() {
    for panic in [false, true] {
        let (stop, stopped) = oneshot::channel();
        let mut owner = SessionClose::new(stop, || Ok(()));
        owner.attach(std::thread::spawn(move || {
            let _ = stopped.blocking_recv();
            if panic {
                panic!("synthetic held worker failure");
            }
            Err(std::io::Error::other("synthetic worker I/O failure"))
        }));
        owner.request();
        until(|| owner.poll());
        let error = owner.result().unwrap_err();
        assert!(error.contains(if panic {
            "Native session thread failed"
        } else {
            "synthetic worker I/O failure"
        }));
        assert!(owner.evidence().worker_joined && owner.evidence().selections_retired);
        assert_eq!(owner.result(), Err(error));
    }
}

#[test]
fn drop_sends_stop_and_really_joins_its_worker() {
    let (stop, stopped) = oneshot::channel();
    let joined = Arc::new(AtomicBool::new(false));
    let exited = joined.clone();
    let mut owner = SessionClose::new(stop, || Ok(()));
    owner.attach(std::thread::spawn(move || {
        stopped.blocking_recv().unwrap();
        exited.store(true, Ordering::Release);
        Ok(())
    }));
    drop(owner);
    assert!(joined.load(Ordering::Acquire));
}

#[test]
fn setup_failure_with_no_worker_can_retire_without_waiting_for_attachment() {
    let (stop, _stopped) = oneshot::channel();
    let retired = Rc::new(Cell::new(false));
    let done = retired.clone();
    let mut owner = SessionClose::new(stop, move || {
        done.set(true);
        Ok(())
    });
    owner.request();
    assert!(!owner.poll());
    owner.cancel_before_attach();
    assert!(owner.poll());
    assert!(retired.get());
}
