use super::*;
use std::sync::{Arc, mpsc};
fn queue() -> *mut ffi::Queue {
    ptr::without_provenance_mut(0x1000)
}

#[test]
fn matching_device_or_format_event_is_sticky_even_after_readback_returns() {
    for property in [ffi::CURRENT_DEVICE, ffi::STREAM_DESCRIPTION] {
        let slot = Slot::new();
        let token = slot.reserve().unwrap();
        token.bind(queue()).unwrap();
        assert_eq!(token.admit(queue()), Ok(()));
        slot.notify(token.context(), queue(), property);
        assert_eq!(token.check(), Err(Error::Unavailable));
        assert_eq!(token.admit(queue()), Err(Error::Unavailable));
        // Neither a duplicate event nor owner close can clear the latch.
        slot.notify(token.context(), queue(), property);
        token.close();
        assert_eq!(token.check(), Err(Error::Unavailable));
        assert_eq!(token.bind(queue()), Err(Error::State));
    }
}

#[test]
fn foreign_context_queue_and_unwatched_running_notifications_are_ignored() {
    let slot = Slot::new();
    let token = slot.reserve().unwrap();
    token.bind(queue()).unwrap();
    for context in [
        ptr::null_mut(),
        ptr::without_provenance_mut(1),
        ptr::without_provenance_mut(MAX_TOKEN + 4),
        ptr::without_provenance_mut(token.value + 4),
    ] {
        slot.notify(context, queue(), ffi::CURRENT_DEVICE);
    }
    for foreign in [ptr::null_mut(), ptr::without_provenance_mut(0x2000)] {
        slot.notify(token.context(), foreign, ffi::STREAM_DESCRIPTION);
    }
    for property in [0, ffi::IS_RUNNING] {
        slot.notify(token.context(), queue(), property);
    }
    assert_eq!(token.check(), Ok(()));
    assert_eq!(token.admit(ptr::null_mut()), Err(Error::Input));
    assert_eq!(token.admit(queue()), Ok(()));
    assert_eq!(token.bind(queue()), Err(Error::State));
}

#[test]
fn late_old_notification_cannot_retire_a_new_generation_at_the_same_queue_address() {
    let slot = Slot::new();
    let old = slot.reserve().unwrap();
    old.bind(queue()).unwrap();
    old.close();
    let next = slot.reserve().unwrap();
    next.bind(queue()).unwrap();
    assert_ne!(old.context(), next.context());
    slot.notify(old.context(), queue(), ffi::CURRENT_DEVICE);
    old.close();
    assert_eq!(old.admit(queue()), Err(Error::Unavailable));
    assert_eq!(old.check(), Err(Error::Unavailable));
    assert_eq!(next.admit(queue()), Ok(()));
    slot.notify(next.context(), queue(), ffi::STREAM_DESCRIPTION);
    assert_eq!(next.check(), Err(Error::Unavailable));
}

#[test]
fn owner_close_retires_input_but_keeps_a_clean_final_tail_eligible() {
    let slot = Slot::new();
    let token = slot.reserve().unwrap();
    assert_eq!(token.bind(ptr::null_mut()), Err(Error::State));
    token.bind(queue()).unwrap();
    token.close();
    token.close();
    slot.notify(token.context(), queue(), ffi::CURRENT_DEVICE);
    assert_eq!(token.check(), Ok(()));
    assert_eq!(token.admit(queue()), Err(Error::Unavailable));
    assert_eq!(token.bind(queue()), Err(Error::State));
}

#[test]
fn token_budget_fails_closed_without_wrapping_or_reusing_custom_data() {
    let slot = Slot::new();
    slot.next.store(MAX_TOKEN - 4, Ordering::Release);
    let last = slot.reserve().unwrap();
    assert_eq!(last.context().addr(), MAX_TOKEN - 4);
    assert!(slot.reserve().is_err());
    last.bind(queue()).unwrap();
    last.close();
    assert!(slot.reserve().is_err());
    assert_eq!(slot.next.load(Ordering::Acquire), MAX_TOKEN);
}

#[test]
fn held_old_callback_crossing_disposal_and_replacement_cannot_poison_the_new_owner() {
    let slot = Arc::new(Slot::new());
    let old = slot.reserve().unwrap();
    old.bind(queue()).unwrap();
    let context = old.context().addr();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let target = slot.clone();
    let callback = std::thread::spawn(move || {
        entered_tx.send(()).unwrap();
        release_rx.recv().unwrap();
        target.notify(
            ptr::without_provenance_mut(context),
            queue(),
            ffi::CURRENT_DEVICE,
        );
    });
    entered_rx.recv().unwrap();
    old.close();
    let next = slot.reserve().unwrap();
    next.bind(queue()).unwrap();
    release_tx.send(()).unwrap();
    callback.join().unwrap();
    assert_eq!(next.check(), Ok(()));
    assert_eq!(next.admit(queue()), Ok(()));
}

#[test]
fn actual_c_abi_callback_round_trips_only_an_opaque_token_and_uses_no_rust_pointer() {
    // Only this test uses the process slot; the other cases own local slots.
    let token = reserve().unwrap();
    token.bind(queue()).unwrap();
    let callback: ffi::PropertyListener = changed;
    callback(token.context(), queue(), ffi::IS_RUNNING);
    assert_eq!(token.check(), Ok(()));
    callback(token.context(), queue(), ffi::CURRENT_DEVICE);
    assert_eq!(token.check(), Err(Error::Unavailable));
    token.close();
    let next = reserve().unwrap();
    next.bind(queue()).unwrap();
    callback(token.context(), queue(), ffi::CURRENT_DEVICE);
    assert_eq!(next.check(), Ok(()));
    next.close();
}
