use super::*;
use crate::macos_screen::Registry;
use std::{
    cell::RefCell,
    sync::{Arc, Barrier, Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};
fn proof() -> Retirement {
    Arc::new(Registry::default()).retirement()
}
fn wait(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn running_worker_reservation_precedes_spawn_and_survives_close() {
    let proof = proof();
    let (tx, rx) = mpsc::channel();
    let worker = Thread::spawn(Builder::new(), Some(&proof), move || {
        rx.recv().unwrap();
        Ok(())
    })
    .unwrap();
    proof.close();
    assert!(!proof.workers_joined());
    assert!(proof.retired());
    tx.send(()).unwrap();
    worker.join().unwrap().unwrap();
    assert!(proof.workers_joined());
}
#[test]
fn completed_main_function_is_not_an_actual_join() {
    let proof = proof();
    let worker = Thread::spawn(Builder::new(), Some(&proof), || Ok(())).unwrap();
    wait(|| worker.is_finished());
    proof.close();
    assert!(!proof.workers_joined());
    worker.join().unwrap().unwrap();
    assert!(proof.workers_joined());
}
#[test]
fn blocked_tls_destructor_stays_pending_until_the_real_join_returns() {
    #[derive(Default)]
    struct Gate {
        state: Mutex<(bool, bool)>,
        wake: Condvar,
    }
    struct Tls(Arc<Gate>);
    impl Drop for Tls {
        fn drop(&mut self) {
            let mut s = self.0.state.lock().unwrap();
            s.0 = true;
            self.0.wake.notify_all();
            let (s, t) = self
                .0
                .wake
                .wait_timeout_while(s, Duration::from_secs(4), |s| !s.1)
                .unwrap();
            assert!(s.1 && !t.timed_out());
        }
    }
    thread_local! {static HOLD:RefCell<Option<Tls>>=const{RefCell::new(None)};}
    let proof = proof();
    let gate = Arc::new(Gate::default());
    let hold = gate.clone();
    let worker = Thread::spawn(Builder::new(), Some(&proof), move || {
        HOLD.with(|v| *v.borrow_mut() = Some(Tls(hold)));
        Ok(())
    })
    .unwrap();
    wait(|| gate.state.lock().unwrap().0);
    proof.close();
    let joiner = thread::spawn(move || worker.join());
    assert!(!proof.workers_joined());
    gate.state.lock().unwrap().1 = true;
    gate.wake.notify_all();
    joiner.join().unwrap().unwrap().unwrap();
    assert!(proof.workers_joined());
}
#[test]
fn failed_worker_result_is_preserved_after_cleanup_join() {
    let proof = proof();
    let worker = Thread::spawn(Builder::new(), Some(&proof), || Err(Error::Color)).unwrap();
    proof.close();
    assert_eq!(worker.join().unwrap(), Err(Error::Color));
    assert!(proof.workers_joined());
}
#[test]
fn panicked_worker_is_joined_without_becoming_successful() {
    let proof = proof();
    let worker = Thread::spawn(Builder::new(), Some(&proof), || {
        panic!("synthetic worker panic")
    })
    .unwrap();
    proof.close();
    assert!(worker.join().is_err());
    assert!(proof.workers_joined());
}
#[test]
fn dropped_permission_cannot_turn_completed_worker_into_join_proof() {
    let proof = proof();
    let worker = Thread::spawn(Builder::new(), Some(&proof), || Ok(())).unwrap();
    wait(|| worker.is_finished());
    proof.close();
    drop(worker);
    assert!(!proof.workers_joined());
}
#[test]
fn confirmed_creation_failure_releases_only_its_reservation() {
    let proof = proof();
    let seal = proof.clone();
    let result = Thread::start(Some(&proof), move || {
        seal.close();
        Err(std::io::Error::other(
            "synthetic creation error;no thread created",
        ))
    });
    assert!(matches!(result, Err(Error::Worker)));
    assert!(proof.workers_joined());
}
#[test]
fn sealed_admission_rejects_creation_without_invoking_the_factory() {
    let proof = proof();
    proof.close();
    let called = std::cell::Cell::new(false);
    let result = Thread::start(Some(&proof), || {
        called.set(true);
        Ok(thread::spawn(|| Ok(())))
    });
    assert!(matches!(result, Err(Error::State)));
    assert!(!called.get());
    assert!(proof.workers_joined());
}
#[test]
fn unknown_creation_outcome_keeps_the_reservation_pending() {
    let proof = proof();
    let result = std::panic::catch_unwind(|| {
        let _ = Thread::start(Some(&proof), || {
            panic!("synthetic unknown creation outcome")
        });
    });
    assert!(result.is_err());
    proof.close();
    assert!(!proof.workers_joined());
}
#[test]
fn counter_overflow_rejects_creation_without_resetting_pending_work() {
    let proof = proof();
    proof.0.0.lock().unwrap().workers = usize::MAX;
    let called = std::cell::Cell::new(false);
    let result = Thread::start(Some(&proof), || {
        called.set(true);
        Ok(thread::spawn(|| Ok(())))
    });
    assert!(matches!(result, Err(Error::Limit)));
    assert!(!called.get());
    proof.close();
    assert!(!proof.workers_joined());
}
#[test]
fn two_independent_permissions_both_require_their_actual_join() {
    let proof = proof();
    let a = Thread::spawn(Builder::new(), Some(&proof), || Ok(())).unwrap();
    let b = Thread::spawn(Builder::new(), Some(&proof), || Ok(())).unwrap();
    proof.close();
    a.join().unwrap().unwrap();
    assert!(!proof.workers_joined());
    b.join().unwrap().unwrap();
    assert!(proof.workers_joined());
}
#[test]
fn concurrent_seal_and_reservation_cannot_miss_an_admitted_worker() {
    for _ in 0..16 {
        let proof = proof();
        let barrier = Arc::new(Barrier::new(2));
        let p = proof.clone();
        let start = barrier.clone();
        let creator = thread::spawn(move || {
            start.wait();
            Thread::spawn(Builder::new(), Some(&p), || Ok(()))
        });
        barrier.wait();
        proof.close();
        match creator.join().unwrap() {
            Ok(worker) => {
                assert!(!proof.workers_joined());
                worker.join().unwrap().unwrap();
            }
            Err(e) => assert_eq!(e, Error::State),
        }
        assert!(proof.workers_joined());
    }
}
#[test]
fn poisoned_registry_does_not_certify_even_a_completed_join() {
    let proof = proof();
    let worker = Thread::spawn(Builder::new(), Some(&proof), || Ok(())).unwrap();
    let poison = proof.clone();
    assert!(
        thread::spawn(move || {
            let _held = poison.0.0.lock().unwrap();
            panic!("synthetic proof poison");
        })
        .join()
        .is_err()
    );
    proof.close();
    worker.join().unwrap().unwrap();
    assert!(!proof.workers_joined());
}
