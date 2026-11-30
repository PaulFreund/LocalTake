use super::*;
use std::time::{Duration, Instant};
fn unit(timestamp: u32, received: Instant) -> port::Unit {
    port::Unit {
        timestamp,
        received,
        sender_time: None,
        key: false,
        bytes: vec![1],
    }
}
#[test]
fn delayed_and_reordered_output_uses_its_accepted_sample_not_the_current_input() {
    let at = Instant::now();
    let mut p = Pending::default();
    let first = unit(u32::MAX - 100, at);
    let t0 = p.input_time().unwrap();
    p.accepted(t0, &first).unwrap();
    let second = unit(2899, at + Duration::from_millis(30));
    let t1 = p.input_time().unwrap();
    // MF_E_NOTACCEPTING: the new input has no entry; draining still returns
    // the previous input. Retrying must use the same unused processing token.
    let old = p.output(t0).unwrap();
    assert_eq!(
        (old.timestamp, old.received),
        (first.timestamp, first.received)
    );
    assert_eq!(p.input_time().unwrap(), t1);
    assert!(p.output(t1).is_err());
    p.accepted(t1, &second).unwrap();
    let third = unit(5899, at + Duration::from_millis(60));
    let t2 = p.input_time().unwrap();
    p.accepted(t2, &third).unwrap();
    assert_eq!(p.output(t2).unwrap().timestamp, third.timestamp);
    assert!(p.output(t2).is_err());
    assert_eq!(p.output(t1).unwrap().timestamp, second.timestamp);
    assert!(p.entries.is_empty());
}
#[test]
fn bounds_missing_acceptance_and_unknown_output_never_guess_an_association() {
    let mut p = Pending::default();
    let u = unit(1, Instant::now());
    for i in 0..PENDING {
        let t = p.input_time().unwrap();
        assert_eq!(t, i as i64 * STEP);
        p.accepted(t, &u).unwrap();
    }
    let t = p.input_time().unwrap();
    assert!(p.accepted(t, &u).is_err());
    assert_eq!(p.entries.len(), PENDING);
    assert!(p.output(t).is_err());
    assert!(p.output(-1).is_err());
    assert_eq!(p.entries.len(), PENDING);
    p.output(0).unwrap();
    p.accepted(t, &u).unwrap();
    assert_eq!(p.entries.len(), PENDING);
    assert!(p.accepted(t, &u).is_err());
    p.next = i64::MAX - STEP + 1;
    assert!(p.input_time().is_err());
}
#[test]
fn decoder_recreation_and_display_skips_do_not_leave_a_previous_input_stamp() {
    let at = Instant::now();
    let mut old = Pending::default();
    old.accepted(0, &unit(1, at)).unwrap();
    // A source/IDR reset drops its entire decoder and association table.
    drop(old);
    let mut new = Pending::default();
    assert!(new.output(0).is_err());
    new.accepted(0, &unit(9000, at)).unwrap();
    let skipped = new.output(0).unwrap();
    assert_eq!(skipped.timestamp, 9000);
    assert!(skipped.sender_time.is_none()); // no RTCP time is still valid input
    assert!(new.output(0).is_err());
    new.accepted(STEP, &unit(12000, at)).unwrap();
    assert_eq!(new.output(STEP).unwrap().timestamp, 12000);
}
#[test]
fn late_output_keeps_its_own_receive_age_even_when_a_fresh_input_arrives() {
    let now = Instant::now();
    let mut p = Pending::default();
    p.accepted(0, &unit(1, now - Duration::from_millis(251)))
        .unwrap();
    p.accepted(STEP, &unit(2, now)).unwrap();
    assert!(!p.output(0).unwrap().fresh(now));
    let fresh = p.output(STEP).unwrap();
    assert!(fresh.fresh(now));
    assert!(fresh.fresh(now + Duration::from_millis(250)));
    assert!(!fresh.fresh(now + Duration::from_millis(251)));
    p.accepted(2 * STEP, &unit(3, now + Duration::from_millis(1)))
        .unwrap();
    assert!(!p.output(2 * STEP).unwrap().fresh(now));
}
