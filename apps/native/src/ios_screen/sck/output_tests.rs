use super::*;
#[test]
fn owned_output_drain_is_required_after_sdk_stop_remove_fence_and_callback_return() {
    let mut state = State::new(11).unwrap();
    assert!(state.offer(11, 0));
    state.delivered(true);
    state.bind(22).unwrap();
    state.starting().unwrap();
    state.started(Ok(()));
    state.bind_clock().unwrap();
    assert!(state.enter(22, 0));
    state.close();
    assert_eq!(state.next_when(false), Action::Stop);
    state.stopped(Ok(()));
    assert_eq!(state.next_when(false), Action::Remove);
    state.removed(Ok(()));
    assert_eq!(state.next_when(false), Action::Fence);
    state.drained = true;
    assert!(!state.may_close_output());
    assert_eq!(state.next_when(true), Action::Wait);
    state.leave();
    assert!(state.may_close_output());
    for _ in 0..3 {
        assert_eq!(state.next_when(false), Action::Wait);
        assert_eq!(state.phase(), Phase::Closing);
    }
    assert_eq!(state.next_when(true), Action::Done);
    assert_eq!(state.phase(), Phase::Ended(Ok(())));
}
#[test]
fn empty_output_cannot_substitute_for_pending_or_failed_sdk_stop() {
    let mut state = State::new(11).unwrap();
    assert!(state.offer(11, 0));
    state.delivered(true);
    state.bind(22).unwrap();
    state.starting().unwrap();
    state.close();
    assert_eq!(state.next_when(true), Action::Wait);
    state.started(Ok(()));
    assert_eq!(state.next_when(true), Action::Stop);
    state.stopped(Err(Error::Platform));
    assert_eq!(state.next_when(true), Action::Wait);
    assert_eq!(state.phase(), Phase::Retained(Error::Platform));
}
