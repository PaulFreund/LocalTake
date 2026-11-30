use super::{
    clock::{Binding, Observation, Relation},
    *,
};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
fn t(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
fn observation(origin: Instant) -> Observation {
    let before = origin + Duration::from_secs(2);
    Observation {
        status: 0,
        before,
        host: t(100, 1),
        after: before + Duration::from_nanos(100),
        relation: Relation {
            rate: 1.0,
            source_anchor: t(20, 1),
            host_anchor: t(100, 1),
        },
        checked: origin + Duration::from_secs(3),
    }
}
fn stamp(origin: Instant, n: i64) -> Stamp {
    clock::project(origin, t(20000 + n * 100, 1000), observation(origin)).unwrap()
}
fn plan() -> Plan {
    Plan {
        width: 4,
        height: 2,
        fps: 30,
        cursor: false,
    }
}
fn pool() -> Arc<frame::Pool> {
    let pool = frame::Pool::new(plan());
    pool.accept(true);
    pool
}
fn meta(at: Time, color: Color) -> Meta {
    Meta {
        pts: at,
        duration: Time::default(),
        display_time: Some(9007199254740993),
        color,
    }
}
fn started() -> Arc<Shared> {
    let shared = Shared::timed(99, plan());
    {
        let mut life = shared.lock();
        life.registered = true;
        life.start().unwrap();
    }
    shared.started(Ok(()));
    shared
}
#[test]
fn actual_clock_binding_requires_nonnull_typed_source_and_host() {
    for (source, source_ok, host, host_ok) in [
        (0, true, 2, true),
        (1, false, 2, true),
        (1, true, 0, true),
        (1, true, 2, false),
    ] {
        assert!(matches!(
            Binding::new(source, source_ok, host, host_ok),
            Err(Error::Time)
        ));
    }
    assert!(Binding::new(7, true, 7, true).is_ok());
}
#[test]
fn changed_source_or_host_is_rejected_without_substituting_host_for_source() {
    let bound = Binding::new(11, true, 22, true).unwrap();
    assert_eq!(bound.check(11, 22), Ok(()));
    for pair in [(0, 22), (12, 22), (11, 0), (11, 23)] {
        assert_eq!(bound.check(pair.0, pair.1), Err(Error::Changed));
    }
    assert_eq!(bound.check(22, 22), Err(Error::Changed));
}
#[test]
fn actual_start_completion_still_keeps_timed_frame_admission_closed_until_bind() {
    let shared = started();
    assert_eq!(shared.lock().progress(), Progress::Starting);
    assert!(shared.enter(99, 0).is_none());
    assert!(shared.lock().needs_clock());
    assert!(shared.bind_clock());
    assert_eq!(shared.lock().progress(), Progress::Running);
    assert!(shared.enter(99, 0).is_some());
    assert!(!shared.bind_clock());
}
#[test]
fn clock_cannot_bind_before_start_completion_or_after_close() {
    let shared = Shared::timed(99, plan());
    assert!(!shared.bind_clock());
    {
        let mut l = shared.lock();
        l.registered = true;
        l.start().unwrap();
    }
    assert!(!shared.bind_clock());
    shared.close();
    shared.started(Ok(()));
    assert!(!shared.bind_clock());
    assert!(shared.enter(99, 0).is_none());
    assert_eq!(shared.lock().next(), Action::Stop);
}
#[test]
fn close_while_clock_binding_is_pending_still_waits_real_stop_remove_and_fence() {
    let shared = started();
    shared.close();
    assert!(!shared.bind_clock());
    {
        let mut life = shared.lock();
        assert_eq!(life.next(), Action::Stop);
        assert_eq!(life.next(), Action::Wait);
        life.stopped(Ok(()));
        assert_eq!(life.next(), Action::Remove);
        life.removed(Ok(()));
        assert_eq!(life.next(), Action::Fence);
        assert_eq!(life.next(), Action::Wait);
        life.drained = true;
        assert_eq!(life.next(), Action::Done);
    }
    assert_eq!(shared.lock().progress(), Progress::Ended(Ok(())));
}
#[test]
fn sdk_clock_failure_is_terminal_and_never_replaces_a_pending_stop_completion() {
    let shared = started();
    shared.fail(Error::Clock(-50));
    assert!(!shared.bind_clock());
    {
        let mut life = shared.lock();
        assert_eq!(life.next(), Action::Stop);
        assert_eq!(life.next(), Action::Wait);
        assert_eq!(life.progress(), Progress::Closing);
        life.stopped(Ok(()));
        life.next();
        life.removed(Ok(()));
        life.next();
        life.drained = true;
        life.next();
        assert_eq!(life.progress(), Progress::Ended(Err(Error::Clock(-50))));
    }
}
#[test]
fn rational_thirtieths_project_outward_without_exact_100ns_requirement() {
    let origin = Instant::now();
    let mut observed = observation(origin);
    observed.checked = origin + Duration::from_millis(2100);
    let raw = t(601, 30);
    let timing = clock::project(origin, raw, observed).unwrap();
    assert_eq!(timing.source(), raw);
    assert_eq!(timing.relation(), observed.relation);
    let (low, high) = timing.local_bounds_ns();
    assert!(low <= 2033333333 && high >= 2033333334);
    assert!(high - low <= 102);
}
#[test]
fn huge_absolute_pts_above_float_precision_preserve_the_exact_raw_value() {
    let origin = Instant::now();
    let raw = t(9007199254740993, 1000000000);
    let mut observed = observation(origin);
    observed.relation.source_anchor = t(raw.value - 1000001, raw.scale);
    let timing = clock::project(origin, raw, observed).unwrap();
    assert_eq!(timing.source(), raw);
    let (low, high) = timing.local_bounds_ns();
    assert!(low <= 2001000001 && high >= 2001000001 && high - low <= 101);
}
#[test]
fn source_per_host_rate_is_inverted_for_positive_and_negative_anchor_deltas() {
    let origin = Instant::now();
    for (raw, expected) in [
        (t(41001, 2000), 2500000000u64),
        (t(38999, 2000), 1500000000),
    ] {
        let mut observed = observation(origin);
        observed.relation.rate = 1.001;
        observed.checked = origin + Duration::from_nanos((expected + 1000000).max(2100000000));
        let stamp = clock::project(origin, raw, observed).unwrap();
        let (lo, hi) = stamp.local_bounds_ns();
        assert!(lo <= expected && hi >= expected);
    }
}
#[test]
fn nonfinite_stopped_and_out_of_policy_rates_are_rejected() {
    let origin = Instant::now();
    for rate in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -1.0,
        0.9989,
        1.0011,
    ] {
        let mut observed = observation(origin);
        observed.relation.rate = rate;
        assert!(matches!(
            clock::project(origin, t(20, 1), observed),
            Err(Error::Time)
        ));
    }
}
#[test]
fn host_bracket_order_origin_and_five_millisecond_width_are_checked() {
    let origin = Instant::now();
    let base = observation(origin);
    for observed in [
        Observation {
            after: base.before - Duration::from_nanos(1),
            ..base
        },
        Observation {
            before: origin - Duration::from_nanos(1),
            ..base
        },
        Observation {
            after: base.before + Duration::from_millis(5) + Duration::from_nanos(1),
            ..base
        },
        Observation {
            checked: base.before,
            ..base
        },
    ] {
        assert!(matches!(
            clock::project(origin, t(20, 1), observed),
            Err(Error::Time)
        ));
    }
    let mut observed = base;
    observed.after = observed.before + Duration::from_millis(5);
    assert!(clock::project(origin, t(20, 1), observed).is_ok());
}
#[test]
fn invalid_flags_epochs_scales_and_negative_values_fail_at_each_time_input() {
    let origin = Instant::now();
    let base = observation(origin);
    for invalid in [
        t(-1, 1),
        t(20, 0),
        Time {
            flags: 3,
            ..t(20, 1)
        },
        Time {
            epoch: 1,
            ..t(20, 1)
        },
    ] {
        assert!(matches!(
            clock::project(origin, invalid, base),
            Err(Error::Time)
        ));
        let mut changed = base;
        changed.host = invalid;
        assert!(matches!(
            clock::project(origin, t(20, 1), changed),
            Err(Error::Time)
        ));
        changed = base;
        changed.relation.source_anchor = invalid;
        assert!(matches!(
            clock::project(origin, t(20, 1), changed),
            Err(Error::Time)
        ));
        changed = base;
        changed.relation.host_anchor = invalid;
        assert!(matches!(
            clock::project(origin, t(20, 1), changed),
            Err(Error::Time)
        ));
    }
}
#[test]
fn excessive_anchor_distance_and_local_domain_fail_without_overflow() {
    let origin = Instant::now();
    let mut observed = observation(origin);
    observed.relation.source_anchor = t(0, 1);
    assert!(matches!(
        clock::project(origin, t(367 * 24 * 60 * 60, 1), observed),
        Err(Error::Time)
    ));
    observed = observation(origin);
    observed.host = t(i64::MAX, 1);
    assert!(clock::project(origin, t(20, 1), observed).is_err());
}
#[test]
fn freshness_rejects_stale_or_future_facts_and_never_uses_arrival_as_pts() {
    let origin = Instant::now();
    let base = observation(origin);
    assert!(
        clock::project(
            origin,
            t(20, 1),
            Observation {
                checked: origin + Duration::from_secs(4),
                ..base
            }
        )
        .is_err()
    );
    assert!(
        clock::project(
            origin,
            t(21, 1),
            Observation {
                checked: origin + Duration::from_millis(2500),
                ..base
            }
        )
        .is_err()
    );
    let a = clock::project(
        origin,
        t(201, 10),
        Observation {
            checked: origin + Duration::from_millis(2200),
            ..base
        },
    )
    .unwrap();
    let b = clock::project(origin, t(201, 10), base).unwrap();
    assert_eq!(a.local_bounds_ns(), b.local_bounds_ns());
    assert_eq!(a.source(), b.source());
}
#[test]
fn supplied_room_origin_controls_projection_instead_of_an_implicit_now() {
    let origin = Instant::now();
    let observed = observation(origin);
    let a = clock::project(origin, t(202, 10), observed).unwrap();
    let b = clock::project(origin + Duration::from_secs(1), t(202, 10), observed).unwrap();
    assert_eq!(a.local_bounds_ns().0 - b.local_bounds_ns().0, 1000000000);
    assert_eq!(a.local_bounds_ns().1 - b.local_bounds_ns().1, 1000000000);
    assert_eq!(a.source(), b.source());
}
#[test]
fn timing_raw_pts_duration_display_ticks_color_and_bytes_survive_the_same_lease() {
    let origin = Instant::now();
    let pool = pool();
    let timing = stamp(origin, 1);
    let raw = meta(timing.source(), Color::Unknown);
    pool.fill_timed(raw, timing, |bytes| {
        bytes.fill(17);
        Ok(())
    })
    .unwrap();
    let frame = pool.take().unwrap();
    assert_eq!(frame.meta(), raw);
    assert_eq!(frame.timing(), Some(timing));
    assert_eq!(frame.bytes(), [17; 32]);
    pool.close();
    assert_eq!(frame.timing(), Some(timing));
    assert_eq!(frame.meta().duration, Time::default());
    assert_eq!(frame.bytes(), [17; 32]);
}
#[test]
fn stamp_must_belong_to_the_exact_raw_sample_before_copying() {
    let origin = Instant::now();
    let pool = pool();
    let timing = stamp(origin, 1);
    let calls = AtomicUsize::new(0);
    let raw = meta(t(202, 10), Color::Srgb);
    assert_eq!(
        pool.fill_timed(raw, timing, |_| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        Err(Error::Time)
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    // Equal rational time with different raw fields is not this exact sample.
    assert_eq!(
        pool.fill_timed(meta(t(40200, 2000), Color::Srgb), timing, |_| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        Err(Error::Time)
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(pool.take().is_none());
}
#[test]
fn increasing_raw_pts_cannot_mask_a_regressing_projected_interval() {
    let origin = Instant::now();
    let pool = pool();
    let first = stamp(origin, 1);
    pool.fill_timed(meta(first.source(), Color::Srgb), first, |b| {
        b.fill(1);
        Ok(())
    })
    .unwrap();
    let mut observed = observation(origin);
    observed.relation.host_anchor = t(998, 10);
    let second = clock::project(origin, t(202, 10), observed).unwrap();
    assert_eq!(
        pool.fill_timed(meta(second.source(), Color::Unknown), second, |b| {
            b.fill(2);
            Ok(())
        }),
        Err(Error::Time)
    );
    let retained = pool.take().unwrap();
    assert_eq!(retained.bytes(), [1; 32]);
    assert_eq!(retained.timing(), Some(first));
}
#[test]
fn qualified_pool_cannot_downgrade_to_an_unqualified_test_record() {
    let origin = Instant::now();
    let pool = pool();
    let timing = stamp(origin, 1);
    pool.fill_timed(meta(timing.source(), Color::Srgb), timing, |_| Ok(()))
        .unwrap();
    assert_eq!(
        pool.fill(meta(t(202, 10), Color::Srgb), |_| Ok(())),
        Err(Error::Time)
    );
    assert_eq!(pool.take().unwrap().timing(), Some(timing));
}
#[test]
fn timed_copy_error_and_unwind_return_buffers_without_inheriting_a_stamp() {
    let origin = Instant::now();
    let pool = pool();
    let first = stamp(origin, 1);
    assert_eq!(
        pool.fill_timed(meta(first.source(), Color::Srgb), first, |_| Err(
            Error::Platform
        )),
        Err(Error::Platform)
    );
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pool.fill_timed(meta(first.source(), Color::Srgb), first, |_| {
            panic!("synthetic timed copy failure")
        })
    }));
    assert!(caught.is_err());
    let next = stamp(origin, 2);
    pool.fill_timed(meta(next.source(), Color::Unknown), next, |b| {
        b.fill(2);
        Ok(())
    })
    .unwrap();
    let frame = pool.take().unwrap();
    assert_eq!(frame.timing(), Some(next));
    assert_eq!(frame.meta().color, Color::Unknown);
}
#[test]
fn close_during_a_timed_copy_does_not_publish_new_projection_or_release_old_lease() {
    let origin = Instant::now();
    let pool = pool();
    let first = stamp(origin, 1);
    pool.fill_timed(meta(first.source(), Color::Srgb), first, |b| {
        b.fill(1);
        Ok(())
    })
    .unwrap();
    let held = pool.take().unwrap();
    let (entered, ready) = std::sync::mpsc::sync_channel(1);
    let (release, wait) = std::sync::mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let p = pool.clone();
        let next = stamp(origin, 2);
        let join = scope.spawn(move || {
            p.fill_timed(meta(next.source(), Color::Unknown), next, |b| {
                b.fill(2);
                entered.send(()).unwrap();
                wait.recv().unwrap();
                Ok(())
            })
        });
        ready.recv().unwrap();
        pool.close();
        release.send(()).unwrap();
        assert_eq!(join.join().unwrap(), Ok(false));
    });
    assert!(pool.take().is_none());
    assert_eq!(held.timing(), Some(first));
    assert_eq!(held.bytes(), [1; 32]);
}
#[test]
fn buffer_reuse_carries_new_clock_relation_color_and_exact_raw_values() {
    let origin = Instant::now();
    let pool = pool();
    for n in 1..=3 {
        let timing = stamp(origin, n);
        let raw = meta(
            timing.source(),
            if n == 2 { Color::Unknown } else { Color::Srgb },
        );
        pool.fill_timed(raw, timing, |b| {
            b.fill(n as u8);
            Ok(())
        })
        .unwrap();
        let frame = pool.take().unwrap();
        assert_eq!(frame.timing(), Some(timing));
        assert_eq!(frame.meta(), raw);
        assert_eq!(frame.bytes(), [n as u8; 32]);
    }
}
#[test]
fn sdk_failure_codes_are_preserved_without_mapping_uninitialized_anchor_values() {
    let origin = Instant::now();
    let observed = observation(origin);
    for status in [-50, 1, i32::MIN] {
        let changed = Observation {
            status,
            host: Time::default(),
            ..observed
        };
        assert!(
            matches!(clock::project(origin,t(20,1),changed),Err(Error::Clock(code)) if code==status)
        );
    }
    assert!(matches!(
        clock::project(
            origin,
            t(20, 1),
            Observation {
                host: Time::default(),
                ..observed
            }
        ),
        Err(Error::Time)
    ));
}
#[test]
fn late_clock_completion_does_not_reopen_a_retired_or_new_stream() {
    let old = started();
    old.close();
    old.lock().closed = true;
    let next = started();
    assert!(!old.bind_clock());
    old.started(Ok(()));
    assert_eq!(next.lock().progress(), Progress::Starting);
    assert!(next.bind_clock());
    assert_eq!(next.lock().progress(), Progress::Running);
    assert!(old.enter(99, 0).is_none());
}
#[test]
fn timed_stop_waits_for_a_held_callback_after_the_queue_fence() {
    let shared = started();
    shared.bind_clock();
    let flight = shared.enter(99, 0).unwrap();
    shared.close();
    {
        let mut life = shared.lock();
        assert_eq!(life.next(), Action::Stop);
        life.stopped(Ok(()));
        life.next();
        life.removed(Ok(()));
        life.next();
        life.drained = true;
        assert_eq!(life.next(), Action::Wait);
    }
    drop(flight);
    assert_eq!(shared.lock().next(), Action::Done);
    assert_eq!(shared.lock().progress(), Progress::Ended(Ok(())));
}
