use super::*;
use crate::macos_screen::{Availability, Error, Kind, Pending};
use std::sync::{
    Barrier,
    atomic::{AtomicUsize, Ordering},
};
use std::thread;
fn pending(registry: &Arc<Registry>) -> Pending<()> {
    registry
        .begin(
            Availability {
                major: 14,
                framework: true,
                classes: true,
                protocol: true,
                selectors: true,
                main_thread: true,
            },
            Kind::Window,
            99,
            false,
        )
        .unwrap()
}
#[test]
fn observer_construction_does_not_seal_idle_admission() {
    let registry = Arc::new(Registry::default());
    let proof = registry.retirement();
    assert!(!proof.retired());
    let p = pending(&registry);
    drop(p);
    assert!(!proof.retired());
    assert!(!registry.0.lock().unwrap().closed);
}
#[test]
fn explicit_empty_seal_is_idempotent_and_permanent() {
    let registry = Arc::new(Registry::default());
    let proof = registry.retirement();
    proof.close();
    proof.close();
    assert!(proof.retired());
    assert!(matches!(
        registry.begin::<()>(
            Availability {
                major: 14,
                framework: true,
                classes: true,
                protocol: true,
                selectors: true,
                main_thread: true
            },
            Kind::Window,
            99,
            false
        ),
        Err(Error::State)
    ));
}
#[test]
fn closing_or_consuming_gate_does_not_release_actual_pending_lease() {
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    assert!(p.gate.claim(99, false));
    assert!(p.gate.complete(Ok(())));
    assert_eq!(p.gate.take().unwrap(), Some(()));
    proof.close();
    p.gate.close();
    assert!(!proof.retired());
    drop(p);
    assert!(proof.retired());
}
#[test]
fn queued_delivery_outlives_pending_and_releases_only_after_payload_drop() {
    struct Payload {
        proof: Retirement,
        drops: Arc<AtomicUsize>,
    }
    impl Drop for Payload {
        fn drop(&mut self) {
            assert!(!self.proof.retired());
            self.drops.fetch_add(1, Ordering::AcqRel);
        }
    }
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    let delivery = p.gate.delivery(99, false).unwrap();
    proof.close();
    drop(p);
    assert!(!proof.retired());
    let drops = Arc::new(AtomicUsize::new(0));
    let payload = Payload {
        proof: proof.clone(),
        drops: drops.clone(),
    };
    delivery.run(move || drop(payload));
    assert_eq!(drops.load(Ordering::Acquire), 1);
    assert!(proof.retired());
}
#[test]
fn discarded_delivery_keeps_retirement_unconfirmed() {
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    let delivery = p.gate.delivery(99, false).unwrap();
    proof.close();
    drop(p);
    drop(delivery);
    assert!(!proof.retired());
    assert_eq!(registry.0.lock().unwrap().deliveries, 1);
}
#[test]
fn unwound_delivery_body_cannot_supply_completion_proof() {
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    let delivery = p.gate.delivery(99, false).unwrap();
    proof.close();
    drop(p);
    assert!(
        std::panic::catch_unwind(|| delivery.run(|| panic!("synthetic delivery abort"))).is_err()
    );
    assert!(!proof.retired());
}
#[test]
fn seal_prevents_late_callback_admission_before_a_retain() {
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    proof.close();
    assert!(p.gate.delivery(99, false).is_none());
    assert_eq!(registry.0.lock().unwrap().deliveries, 0);
    drop(p);
    assert!(proof.retired());
}
#[test]
fn foreign_callbacks_and_callback_storm_reserve_only_one_delivery() {
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    assert!(p.gate.delivery(100, false).is_none());
    assert!(p.gate.delivery(99, true).is_none());
    let workers = (0..16)
        .map(|_| {
            let gate = p.gate.clone();
            thread::spawn(move || gate.delivery(99, false))
        })
        .collect::<Vec<_>>();
    let mut deliveries = workers
        .into_iter()
        .filter_map(|w| w.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(deliveries.len(), 1);
    proof.close();
    drop(p);
    assert!(!proof.retired());
    deliveries.pop().unwrap().run(|| {});
    assert!(proof.retired());
}
#[test]
fn concurrent_seal_and_claim_have_no_unaccounted_admission_gap() {
    for _ in 0..32 {
        let registry = Arc::new(Registry::default());
        let p = pending(&registry);
        let proof = registry.retirement();
        let barrier = Arc::new(Barrier::new(2));
        let gate = p.gate.clone();
        let wait = barrier.clone();
        let worker = thread::spawn(move || {
            wait.wait();
            gate.delivery(99, false)
        });
        barrier.wait();
        proof.close();
        let delivery = worker.join().unwrap();
        assert!(!proof.retired());
        assert!(p.gate.delivery(99, false).is_none());
        drop(p);
        if let Some(delivery) = delivery {
            assert!(!proof.retired());
            delivery.run(|| {});
        }
        assert!(proof.retired());
    }
}
#[test]
fn poisoned_registry_never_becomes_a_positive_end_proof() {
    let registry = Arc::new(Registry::default());
    let poison = registry.clone();
    assert!(
        thread::spawn(move || {
            let _held = poison.0.lock().unwrap();
            panic!("synthetic registry poison");
        })
        .join()
        .is_err()
    );
    let proof = registry.retirement();
    proof.close();
    assert!(!proof.retired());
}
#[test]
fn observers_are_send_sync_and_never_own_the_pending_selection() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Retirement>();
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let proof = registry.retirement();
    proof.close();
    let read = proof.clone();
    assert!(!thread::spawn(move || read.retired()).join().unwrap());
    drop(registry);
    drop(p);
    assert!(proof.retired());
}
#[test]
fn permanent_closed_callback_guard_does_not_keep_sdk_ownership_alive() {
    let registry = Arc::new(Registry::default());
    let p = pending(&registry);
    let gate = p.gate.clone();
    let proof = registry.retirement();
    let delivery = gate.delivery(99, false).unwrap();
    delivery.run(|| assert!(gate.complete(Ok(()))));
    assert_eq!(p.gate.take().unwrap(), Some(()));
    proof.close();
    drop(p);
    assert!(proof.retired());
    assert!(gate.delivery(99, false).is_none());
    assert!(!gate.claim(99, false));
}
