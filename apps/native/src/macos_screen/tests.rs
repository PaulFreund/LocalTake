use super::*;
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};
fn available() -> Availability {
    Availability {
        major: 14,
        framework: true,
        classes: true,
        protocol: true,
        selectors: true,
        main_thread: true,
    }
}
fn begin<T>(registry: &Arc<Registry>) -> Pending<T> {
    registry
        .begin(available(), Kind::Window, 99, false)
        .unwrap()
}
#[test]
fn unavailable_versions_framework_classes_protocol_and_selectors_create_no_request() {
    let registry = Arc::new(Registry::default());
    for a in [
        Availability {
            major: 12,
            ..available()
        },
        Availability {
            major: 13,
            ..available()
        },
        Availability {
            framework: false,
            ..available()
        },
        Availability {
            classes: false,
            ..available()
        },
        Availability {
            protocol: false,
            ..available()
        },
        Availability {
            selectors: false,
            ..available()
        },
    ] {
        assert!(matches!(
            registry.begin::<()>(a, Kind::Window, 99, false),
            Err(Error::Unavailable)
        ));
    }
    assert!(matches!(
        registry.begin::<()>(
            Availability {
                main_thread: false,
                ..available()
            },
            Kind::Window,
            99,
            false
        ),
        Err(Error::Thread)
    ));
    assert!(matches!(
        registry.begin::<()>(available(), Kind::Window, 0, false),
        Err(Error::Unavailable)
    ));
    let state = registry.0.lock().unwrap();
    assert_eq!(state.guards, 0);
    assert_eq!(state.active, None);
}
#[test]
fn either_our_pending_request_or_existing_sdk_activity_prevents_a_second_picker() {
    let registry = Arc::new(Registry::default());
    assert!(matches!(
        registry.begin::<()>(available(), Kind::Display, 99, true),
        Err(Error::Busy)
    ));
    let first = begin::<()>(&registry);
    assert!(matches!(
        registry.begin::<()>(available(), Kind::Display, 99, false),
        Err(Error::Busy)
    ));
    drop(first);
    assert!(
        registry
            .begin::<()>(available(), Kind::Display, 99, false)
            .is_ok()
    );
}
#[test]
fn preparation_has_no_result_and_only_an_explicit_callback_can_deliver() {
    let registry = Arc::new(Registry::default());
    let request = begin::<u32>(&registry);
    assert_eq!(request.gate.take(), Ok(None));
    assert!(!request.gate.claim(98, false));
    assert!(!request.gate.claim(99, true));
    assert_eq!(request.gate.take(), Ok(None));
    assert!(request.gate.claim(99, false));
    assert!(request.gate.delivering());
    assert_eq!(request.gate.take(), Ok(None));
    assert!(request.gate.complete(Ok(17)));
    assert_eq!(request.gate.take(), Ok(Some(17)));
    assert_eq!(request.gate.take(), Err(Error::State));
}
#[test]
fn filter_kind_is_fixed_by_the_explicit_request_not_a_saved_identifier() {
    let registry = Arc::new(Registry::default());
    for kind in [Kind::Window, Kind::Display] {
        let request = registry.begin::<()>(available(), kind, 99, false).unwrap();
        assert_eq!(request.gate.kind, kind);
        assert!(request.gate.claim(99, false));
        request.gate.complete(Err(Error::Changed));
        assert_eq!(request.gate.take(), Err(Error::Changed));
    }
}
#[test]
fn callback_storm_has_one_claim_and_one_owned_payload() {
    let registry = Arc::new(Registry::default());
    let request = begin::<u32>(&registry);
    let won = Arc::new(AtomicUsize::new(0));
    thread::scope(|scope| {
        for _ in 0..16 {
            let gate = request.gate.clone();
            let won = won.clone();
            scope.spawn(move || {
                for _ in 0..100 {
                    if gate.claim(99, false) {
                        won.fetch_add(1, Ordering::AcqRel);
                        assert!(gate.complete(Ok(18)));
                    }
                }
            });
        }
    });
    assert_eq!(won.load(Ordering::Acquire), 1);
    assert_eq!(request.gate.take(), Ok(Some(18)));
}
#[test]
fn cancellation_and_sdk_error_are_terminal_without_creating_a_selection() {
    let registry = Arc::new(Registry::default());
    for error in [Error::Cancelled, Error::Platform, Error::Thread] {
        let request = begin::<u32>(&registry);
        request.gate.fail(error);
        assert_eq!(request.gate.take(), Err(error));
        assert!(!request.gate.claim(99, false));
        assert!(!request.gate.complete(Ok(3)));
        assert_eq!(request.gate.take(), Err(Error::State));
    }
}
#[test]
fn close_during_queued_delivery_drops_late_payload_and_cannot_reopen() {
    let registry = Arc::new(Registry::default());
    let request = begin::<u32>(&registry);
    let gate = request.gate.clone();
    assert!(gate.claim(99, false));
    drop(request);
    assert!(!gate.complete(Ok(21)));
    assert_eq!(gate.take(), Err(Error::State));
    assert!(!gate.claim(99, false));
}
#[test]
fn old_callback_does_not_complete_or_close_a_new_request_even_for_the_same_picker() {
    let registry = Arc::new(Registry::default());
    let old = begin::<u32>(&registry);
    let callback = old.gate.clone();
    let id = old.id;
    drop(old);
    let next = begin::<u32>(&registry);
    assert!(next.id > id);
    callback.fail(Error::Platform);
    assert!(!callback.claim(99, false));
    assert!(!callback.complete(Ok(90)));
    assert_eq!(next.gate.take(), Ok(None));
    assert!(next.gate.claim(99, false));
    next.gate.complete(Ok(4));
    assert_eq!(next.gate.take(), Ok(Some(4)));
}
struct Payload(Arc<AtomicUsize>);
impl Drop for Payload {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}
#[test]
fn dropping_an_unconsumed_selection_releases_it_exactly_once() {
    let registry = Arc::new(Registry::default());
    let drops = Arc::new(AtomicUsize::new(0));
    let request = begin::<Payload>(&registry);
    assert!(request.gate.claim(99, false));
    request.gate.complete(Ok(Payload(drops.clone())));
    assert_eq!(drops.load(Ordering::Acquire), 0);
    drop(request);
    assert_eq!(drops.load(Ordering::Acquire), 1);
}
#[test]
fn owned_selection_is_taken_once_and_later_failure_cannot_replace_it() {
    let registry = Arc::new(Registry::default());
    let drops = Arc::new(AtomicUsize::new(0));
    let request = begin::<Payload>(&registry);
    request.gate.claim(99, false);
    request.gate.complete(Ok(Payload(drops.clone())));
    request.gate.fail(Error::Platform);
    let selected = request.gate.take().unwrap().unwrap();
    drop(request);
    assert_eq!(drops.load(Ordering::Acquire), 0);
    drop(selected);
    assert_eq!(drops.load(Ordering::Acquire), 1);
}
#[test]
fn stable_native_guard_budget_is_bounded_and_never_recycled_after_cancel() {
    let registry = Arc::new(Registry::default());
    for n in 0..MAX_GUARDS {
        let request = begin::<()>(&registry);
        assert_eq!(request.id, n as u64 + 1);
        drop(request);
    }
    assert!(matches!(
        registry.begin::<()>(available(), Kind::Window, 99, false),
        Err(Error::Limit)
    ));
    assert_eq!(registry.0.lock().unwrap().guards, MAX_GUARDS);
}
#[test]
fn identifier_exhaustion_fails_without_wrapping_or_leaving_an_active_request() {
    let registry = Arc::new(Registry::default());
    registry.0.lock().unwrap().next = u64::MAX;
    assert!(matches!(
        registry.begin::<()>(available(), Kind::Window, 99, false),
        Err(Error::Limit)
    ));
    let state = registry.0.lock().unwrap();
    assert_eq!(state.guards, 0);
    assert_eq!(state.active, None);
}

#[test]
fn retained_selection_keeps_process_admission_until_the_selection_owner_retires() {
    let registry = Arc::new(Registry::default());
    let request = begin::<u32>(&registry);
    request.gate.claim(99, false);
    request.gate.complete(Ok(12));
    let selected = request.gate.take().unwrap().unwrap();
    assert_eq!(selected, 12);
    assert!(matches!(
        registry.begin::<()>(available(), Kind::Display, 99, false),
        Err(Error::Busy)
    ));
    drop(request);
    assert!(
        registry
            .begin::<()>(available(), Kind::Display, 99, false)
            .is_ok()
    );
}
#[test]
fn error_during_queued_delivery_releases_the_unpublished_owned_filter() {
    let registry = Arc::new(Registry::default());
    let request = begin::<Payload>(&registry);
    let drops = Arc::new(AtomicUsize::new(0));
    request.gate.claim(99, false);
    request.gate.fail(Error::Platform);
    assert!(!request.gate.complete(Ok(Payload(drops.clone()))));
    assert_eq!(drops.load(Ordering::Acquire), 1);
    assert!(matches!(request.gate.take(), Err(Error::Platform)));
}
#[test]
fn selection_modes_are_single_source_only_and_use_the_checked_sdk_values() {
    assert_eq!((Kind::Window.style(), Kind::Window.mode()), (1, 1));
    assert_eq!((Kind::Display.style(), Kind::Display.mode()), (2, 16));
    assert_eq!(Kind::Window.mode() & (2 | 4 | 8), 0);
    assert_eq!(Kind::Display.mode() & (2 | 4 | 8), 0);
}
