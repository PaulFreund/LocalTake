//! Child of the existing ordered ingress fixtures. Production Flight, Pool,
//! Shared, converter and leases are real Rust; SDK events/pixels are synthetic.
use super::*;
use crate::macos_screen::stream::status::Status;

fn callback(shared: &Arc<Shared>, raw: i64) -> Option<bool> {
    let flight = shared.enter(99, 0)?;
    Some(flight.frame_status(raw))
}

#[test]
fn six_sdk_values_are_explicit_and_unknown_values_are_rejected() {
    for (raw, status) in [
        (0, Status::Complete),
        (1, Status::Idle),
        (2, Status::Blank),
        (3, Status::Suspended),
        (4, Status::Started),
        (5, Status::Stopped),
    ] {
        assert_eq!(status as i64, raw);
        assert_eq!(Status::decode(raw), Ok(status));
    }
    for raw in [i64::MIN, -1, 6, 100, i64::MAX] {
        assert_eq!(Status::decode(raw), Err(Error::Format));
    }
}

#[test]
fn idle_before_first_complete_needs_no_pixels_and_creates_no_frame() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    for _ in 0..100 {
        assert_eq!(callback(&shared, 1), Some(false));
    }
    assert!(original.take().unwrap().is_none());
    assert_eq!(original.progress(), Progress::Running);
    assert_eq!(shared.pool.dropped(), 0);
    assert_eq!(shared.pool.loss(), None);
    assert!(shared.lock().fault.is_none());
}

#[test]
fn idle_between_complete_frames_preserves_raw_facts_and_consecutive_ordinals() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    assert_eq!(callback(&shared, 0), Some(true));
    push(&shared, 0).unwrap();
    let first = original.take().unwrap().unwrap().info();
    for _ in 0..100 {
        assert_eq!(callback(&shared, 1), Some(false));
    }
    assert!(original.take().unwrap().is_none());
    assert_eq!(callback(&shared, 0), Some(true));
    push(&shared, 1).unwrap();
    let second = original.take().unwrap().unwrap().info();
    assert_eq!(first.meta(), sample(0).0);
    assert_eq!(first.sequence(), 1);
    assert_eq!(second.meta(), sample(1).0);
    assert_eq!(second.sequence(), 2);
    second.follows(&first).unwrap();
    assert_eq!(shared.pool.dropped(), 0);
}

#[test]
fn startup_started_notices_do_not_pretend_to_be_complete_pictures() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    for raw in [4, 1, 4, 1] {
        assert_eq!(callback(&shared, raw), Some(false));
    }
    assert!(original.take().unwrap().is_none());
    assert_eq!(callback(&shared, 0), Some(true));
    push(&shared, 0).unwrap();
    assert_eq!(original.take().unwrap().unwrap().info().sequence(), 1);
    assert_eq!(shared.pool.dropped(), 0);
}

#[test]
fn started_after_complete_interrupts_even_before_pixel_delivery_finishes() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    assert_eq!(callback(&shared, 0), Some(true));
    assert_eq!(callback(&shared, 4), Some(false));
    assert!(matches!(original.take(), Err(Error::Interrupted)));
    assert!(shared.lock().closing);
    assert_eq!(shared.pool.dropped(), 0);
}

#[test]
fn blank_suspend_and_unsolicited_stop_preserve_prefix_then_report_interruption() {
    for raw in [2, 3, 5] {
        let shared = shared();
        let mut original = original(&shared);
        start(&shared);
        push(&shared, 0).unwrap();
        push(&shared, 1).unwrap();
        assert_eq!(callback(&shared, raw), Some(false));
        assert!(shared.lock().closing);
        for n in 1..=2 {
            assert_eq!(original.take().unwrap().unwrap().info().sequence(), n);
        }
        assert!(matches!(original.take(), Err(Error::Interrupted)));
        assert_eq!(callback(&shared, 0), None);
        assert_eq!(shared.pool.dropped(), 0);
    }
}

#[test]
fn unknown_status_closes_admission_but_does_not_erase_accepted_picture() {
    for raw in [-1, 6, i64::MAX] {
        let shared = shared();
        let mut original = original(&shared);
        start(&shared);
        push(&shared, 0).unwrap();
        assert_eq!(callback(&shared, raw), Some(false));
        assert!(original.take().unwrap().is_some());
        assert!(matches!(original.take(), Err(Error::Format)));
        assert_eq!(callback(&shared, 1), None);
    }
}

#[test]
fn idle_requires_neither_a_free_slot_nor_the_pool_mutex() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    for n in 0..3 {
        push(&shared, n).unwrap();
    }
    let pool = shared.pool.clone();
    let guard = pool.state.lock().unwrap();
    let other = shared.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || tx.send(callback(&other, 1)).unwrap());
    let received = rx.recv_timeout(Duration::from_secs(2));
    drop(guard);
    thread.join().unwrap();
    assert_eq!(received.unwrap(), Some(false));
    for n in 1..=3 {
        assert_eq!(original.take().unwrap().unwrap().info().sequence(), n);
    }
    assert!(original.take().unwrap().is_none());
    assert_eq!(shared.pool.dropped(), 0);
}

#[test]
fn prior_real_loss_cannot_be_cleared_by_idle_started_or_complete() {
    for raw in [1, 4, 0] {
        let shared = shared();
        let mut original = original(&shared);
        start(&shared);
        for n in 0..12 {
            push(&shared, n).unwrap();
        }
        assert_eq!(push(&shared, 12), Err(Error::Loss));
        assert_eq!(callback(&shared, raw), Some(false));
        for _ in 0..12 {
            assert!(original.take().unwrap().is_some());
        }
        assert!(matches!(original.take(), Err(Error::Loss)));
        assert_eq!(shared.pool.dropped(), 1);
    }
}

#[test]
fn deliberate_close_and_invalid_callback_identity_do_not_add_a_status_error() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    assert!(shared.enter(100, 0).is_none());
    assert!(shared.lock().fault.is_none());
    original.stop();
    for raw in [5, 3, -1, 4, 0] {
        assert_eq!(callback(&shared, raw), None);
    }
    assert!(original.take().unwrap().is_some());
    assert!(original.take().unwrap().is_none());
    assert!(shared.lock().fault.is_none());
}

#[test]
fn live_noncomplete_skip_counts_and_unknown_status_behavior_are_preserved() {
    let shared = shared();
    start(&shared);
    for raw in 1..=5 {
        assert_eq!(callback(&shared, raw), Some(false));
    }
    assert_eq!(shared.pool.dropped(), 5);
    assert_eq!(shared.pool.loss(), None);
    assert_eq!(callback(&shared, 0), Some(true));
    assert_eq!(callback(&shared, 6), Some(false));
    assert_eq!(shared.lock().fault, Some(Error::Format));
}

#[test]
fn interruption_wakes_existing_subscriber_without_certifying_sdk_retirement() {
    let shared = shared();
    let mut original = original(&shared);
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    original
        .subscribe(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    start(&shared);
    push(&shared, 0).unwrap();
    let before = wakes.load(Ordering::SeqCst);
    let flight = shared.enter(99, 0).unwrap();
    assert_eq!(shared.lock().inflight, 1);
    assert!(!flight.frame_status(3));
    assert_eq!(wakes.load(Ordering::SeqCst), before + 1);
    assert_eq!(shared.lock().inflight, 1);
    assert!(!shared.lock().closed);
    assert!(!shared.retired.load(Ordering::Acquire));
    assert_eq!(original.progress(), Progress::Closing);
    drop(flight);
    assert_eq!(shared.lock().inflight, 0);
    assert!(original.take().unwrap().is_some());
    assert!(matches!(original.take(), Err(Error::Interrupted)));
}
