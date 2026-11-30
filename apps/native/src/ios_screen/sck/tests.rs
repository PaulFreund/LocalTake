use super::*;
fn selected() -> State {
    let mut s = State::new(11).unwrap();
    assert!(s.offer(11, 0));
    s.delivered(true);
    s.bind(22).unwrap();
    s
}
fn running() -> State {
    let mut s = selected();
    s.starting().unwrap();
    s.started(Ok(()));
    s.bind_clock().unwrap();
    s
}
#[test]
fn cancelled_queued_selection_keeps_delivery_and_rejects_late_or_foreign_callbacks() {
    let mut s = State::new(11).unwrap();
    assert!(!s.offer(99, 0));
    assert!(!s.offer(11, 99));
    assert!(s.offer(11, 0));
    assert!(!s.offer(11, 0));
    s.close();
    assert_eq!(s.next(), Action::Wait);
    s.delivered(true);
    assert!(!s.selected);
    assert_eq!(s.bind(22), Err(Error::State));
    assert_eq!(s.next(), Action::Done);
    assert!(!s.offer(11, 0));
}
#[test]
fn close_during_start_waits_for_actual_completion_stop_remove_and_queue_drain() {
    let mut s = selected();
    s.starting().unwrap();
    s.close();
    for _ in 0..5 {
        assert_eq!(s.next(), Action::Wait);
    }
    s.started(Ok(()));
    assert_eq!(s.next(), Action::Stop);
    assert_eq!(s.next(), Action::Wait);
    s.stopped(Ok(()));
    assert_eq!(s.next(), Action::Remove);
    assert_eq!(s.next(), Action::Wait);
    s.removed(Ok(()));
    assert_eq!(s.next(), Action::Fence);
    assert_eq!(s.next(), Action::Wait);
    s.drained = true;
    assert_eq!(s.next(), Action::Done);
    assert_eq!(s.phase(), Phase::Ended(Ok(())));
}
#[test]
fn actual_clock_binding_gates_video_and_stop_cannot_discard_admitted_callback() {
    let mut s = selected();
    s.starting().unwrap();
    s.started(Ok(()));
    assert_eq!(s.phase(), Phase::Starting);
    assert!(!s.enter(22, 0));
    s.bind_clock().unwrap();
    assert!(s.enter(22, 0));
    s.close();
    assert!(!s.enter(22, 0));
    assert_eq!(s.next(), Action::Stop);
    s.stopped(Ok(()));
    assert_eq!(s.next(), Action::Remove);
    s.removed(Ok(()));
    assert_eq!(s.next(), Action::Fence);
    s.drained = true;
    assert_eq!(s.next(), Action::Wait);
    s.leave();
    assert_eq!(s.next(), Action::Done);
}
#[test]
fn failed_registration_without_start_still_requires_removal_and_fence() {
    let mut s = selected();
    s.fail(Error::Platform);
    assert_eq!(s.next(), Action::Remove);
    s.removed(Ok(()));
    assert_eq!(s.next(), Action::Fence);
    assert_eq!(s.next(), Action::Wait);
    s.drained = true;
    assert_eq!(s.next(), Action::Done);
    assert_eq!(s.phase(), Phase::Ended(Err(Error::Platform)));
}
#[test]
fn failed_start_and_failed_stop_or_removal_never_fabricate_retirement() {
    for remove_fails in [false, true] {
        let mut s = selected();
        s.starting().unwrap();
        s.started(Err(Error::Platform));
        assert_eq!(s.next(), Action::Stop);
        s.stopped(if remove_fails {
            Ok(())
        } else {
            Err(Error::Platform)
        });
        if remove_fails {
            assert_eq!(s.next(), Action::Remove);
            s.removed(Err(Error::Platform));
        }
        s.drained = true;
        assert_eq!(s.phase(), Phase::Retained(Error::Platform));
        for _ in 0..5 {
            assert_eq!(s.next(), Action::Wait);
            assert!(!s.ended);
        }
    }
}
#[test]
fn unexpected_audio_reentrancy_and_current_stream_picker_changes_fail_closed() {
    let mut s = running();
    assert!(!s.enter(99, 0));
    assert!(!s.enter(22, 1));
    assert_eq!(s.fault, Some(Error::Sample));
    let mut s = running();
    assert!(s.enter(22, 0));
    assert!(!s.enter(22, 0));
    assert_eq!(s.fault, Some(Error::Loss));
    s.leave();
    let mut s = running();
    assert!(!s.offer(11, 99));
    assert_eq!(s.phase(), Phase::Running);
    assert!(!s.offer(11, 22));
    assert_eq!(s.phase(), Phase::Closing);
    let mut s = running();
    s.cancel(11, 99);
    assert_eq!(s.phase(), Phase::Running);
    s.cancel(11, 22);
    assert_eq!(s.phase(), Phase::Closing);
}
