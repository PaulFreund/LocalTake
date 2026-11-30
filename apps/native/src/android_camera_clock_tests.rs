use super::*;
use std::time::Duration;
const BOOT: i64 = 1_000_000_000_000;
fn setup(width_ms: u64) -> (Key, Clock) {
    let key = Key {
        activity: 1,
        capture: 2,
        origin: Instant::now(),
        rate_num: 30,
        rate_den: 1,
    };
    let reading = read(key, 100, 0, 100 + width_ms);
    (key, Clock::new(key, REALTIME, reading).unwrap())
}
fn read(key: Key, before_ms: u64, boot_delta_ms: i64, after_ms: u64) -> Reading {
    Reading {
        before: key.origin + Duration::from_millis(before_ms),
        boot_ns: BOOT + boot_delta_ms * 1_000_000,
        after: key.origin + Duration::from_millis(after_ms),
    }
}
fn first(clock: &mut Clock, key: Key) -> Stamp {
    clock
        .project(key, 1, BOOT + 20_000_123, read(key, 126, 25, 128))
        .unwrap()
}
#[test]
fn raw_nanoseconds_and_room_origin_survive_different_callback_arrival_times() {
    let (key, mut a) = setup(4);
    let initial = first(&mut a, key);
    assert_eq!(
        initial,
        Stamp {
            sequence: 1,
            sensor_ns: BOOT + 20_000_123,
            at_us: 122_000,
            signed_age_ns: 4_999_877,
            error_bound_ns: 2_000_123
        }
    );
    let early = a
        .project(key, 2, BOOT + 53_333_456, read(key, 164, 63, 166))
        .unwrap();
    let mut b = Clock::new(key, REALTIME, a.anchor()).unwrap();
    first(&mut b, key);
    let later = b
        .project(key, 2, BOOT + 53_333_456, read(key, 184, 83, 186))
        .unwrap();
    assert_eq!(early.at_us, 155_333);
    assert_eq!(later.at_us, early.at_us);
    assert_eq!(early.sensor_ns, later.sensor_ns);
    assert_eq!(early.error_bound_ns, 2_000_456);
    assert_eq!(later.signed_age_ns - early.signed_age_ns, 20_000_000);
}
#[test]
fn tighter_observations_never_rebase_the_original_mapping() {
    let (key, mut clock) = setup(4);
    clock.observe(read(key, 110, 10, 112)).unwrap();
    clock.observe(read(key, 120, 20, 120)).unwrap();
    let stamp = clock
        .project(key, 1, BOOT + 30_000_000, read(key, 135, 35, 135))
        .unwrap();
    assert_eq!(stamp.at_us, 132_000); // original 102ms anchor, not the narrowed 100ms
    assert_eq!(stamp.error_bound_ns, 2_000_000);
}
#[test]
fn source_owner_origin_and_rate_must_be_explicit_and_unchanged() {
    let (key, base) = setup(0);
    for source in [-1, 0, 2, i32::MAX] {
        assert!(matches!(
            Clock::new(key, source, base.anchor()),
            Err(Error::Timebase)
        ));
    }
    for (activity, capture) in [(0, 2), (1, 0), (-1, 2), (1, -1)] {
        assert!(matches!(
            Clock::new(
                Key {
                    activity,
                    capture,
                    ..key
                },
                REALTIME,
                base.anchor()
            ),
            Err(Error::Owner)
        ));
    }
    for (rate_num, rate_den) in [(0, 1), (1, 0), (61, 1), (1, 1002), (30, 1001)] {
        assert!(matches!(
            Clock::new(
                Key {
                    rate_num,
                    rate_den,
                    ..key
                },
                REALTIME,
                base.anchor()
            ),
            Err(Error::Range)
        ));
    }
    for foreign in [
        Key { activity: 2, ..key },
        Key { capture: 3, ..key },
        Key {
            origin: key.origin - Duration::from_millis(1),
            ..key
        },
        Key {
            rate_num: 60,
            ..key
        },
    ] {
        let mut clock = Clock::new(key, REALTIME, base.anchor()).unwrap();
        assert_eq!(
            clock.project(foreign, 1, BOOT + 20_000_000, read(key, 125, 25, 125)),
            Err(Error::Owner)
        );
        assert_eq!(
            clock.project(key, 1, BOOT + 20_000_000, read(key, 125, 25, 125)),
            Err(Error::Owner)
        );
    }
}
#[test]
fn paired_observations_reject_wide_reversed_negative_or_out_of_room_readings() {
    let (key, clock) = setup(0);
    let good = clock.anchor();
    let wide = Reading {
        after: good.before + Duration::from_micros(5_001),
        ..good
    };
    for reading in [
        wide,
        Reading {
            after: good.before - Duration::from_micros(1),
            ..good
        },
        Reading {
            before: key.origin - Duration::from_micros(1),
            ..good
        },
        Reading { boot_ns: 0, ..good },
        Reading {
            boot_ns: -1,
            ..good
        },
    ] {
        assert!(matches!(
            Clock::new(key, REALTIME, reading),
            Err(Error::Observation)
        ));
    }
    assert!(
        Clock::new(
            key,
            REALTIME,
            Reading {
                after: good.before + Duration::from_millis(5),
                ..good
            }
        )
        .is_ok()
    );
    let outside = key
        .origin
        .checked_add(Duration::from_nanos(MAX_ROOM_NS as u64 + 1_000))
        .unwrap();
    assert!(matches!(
        Clock::new(
            key,
            REALTIME,
            Reading {
                before: outside,
                after: outside,
                ..good
            }
        ),
        Err(Error::Range)
    ));
}
#[test]
fn canonical_timespec_read_has_no_overflow_or_fallback() {
    assert_eq!(timespec_ns(1, 123), Ok(1_000_000_123));
    assert_eq!(timespec_ns(9_223_372_036, 854_775_807), Ok(i64::MAX));
    for (s, n) in [
        (0, 0),
        (-1, 1),
        (1, -1),
        (0, 1_000_000_000),
        (i128::MAX, 1),
        (9_223_372_036, 854_775_808),
    ] {
        assert_eq!(timespec_ns(s, n), Err(Error::Read));
    }
}
#[test]
fn suspend_drift_and_slow_offset_creep_cannot_recalibrate_the_clock() {
    let (key, mut clock) = setup(4);
    clock.observe(read(key, 110, 10, 112)).unwrap(); // validation intersection [100,102]
    assert_eq!(clock.observe(read(key, 123, 20, 124)), Err(Error::Drift)); // [103,104]
    assert_eq!(clock.observe(read(key, 135, 35, 135)), Err(Error::Drift));
    let mut suspended = Clock::new(key, REALTIME, read(key, 100, 0, 104)).unwrap();
    assert_eq!(
        suspended.observe(read(key, 200, 1000, 204)),
        Err(Error::Drift)
    );
}
#[test]
fn clock_regressions_are_errors_without_saturating_to_zero() {
    let (key, mut clock) = setup(0);
    clock.observe(read(key, 125, 25, 125)).unwrap();
    assert_eq!(
        clock.observe(read(key, 126, 24, 126)),
        Err(Error::Observation)
    );
    let (_, mut other) = setup(0);
    let key = other.key();
    assert_eq!(other.observe(read(key, 99, 1, 99)), Err(Error::Observation));
}
#[test]
fn exact_frame_order_and_rational_gap_budget_are_terminal() {
    let (key, base) = setup(4);
    for seq in [0, 2, u64::MAX] {
        let mut clock = Clock::new(key, REALTIME, base.anchor()).unwrap();
        assert_eq!(
            clock.project(key, seq, BOOT + 20_000_123, read(key, 126, 25, 128)),
            Err(Error::Sequence)
        );
    }
    for (sequence, ns) in [
        (1, BOOT + 53_333_456),
        (3, BOOT + 53_333_456),
        (2, BOOT + 20_000_123),
        (2, BOOT + 20_000_122),
        (2, BOOT + 20_000_123 + 83_333_334),
    ] {
        let mut clock = Clock::new(key, REALTIME, base.anchor()).unwrap();
        first(&mut clock, key);
        assert_eq!(
            clock.project(key, sequence, ns, read(key, 211, 110, 213)),
            Err(Error::Sequence)
        );
    }
    let mut edge = Clock::new(key, REALTIME, base.anchor()).unwrap();
    first(&mut edge, key);
    assert!(
        edge.project(
            key,
            2,
            BOOT + 20_000_123 + 83_333_333,
            read(key, 211, 110, 213)
        )
        .is_ok()
    );
}
/// TASK-0261: a preempted read is repeated at most four times; the budget
/// itself stays with the caller and a failed read is never replaced.
#[test]
fn tight_read_repeats_only_wide_brackets_and_at_most_four_times() {
    let origin = Instant::now();
    let reading = |width_ms: u64| Reading {
        before: origin,
        boot_ns: BOOT,
        after: origin + Duration::from_millis(width_ms),
    };
    let mut widths = vec![9, 7, 3, 1].into_iter();
    let mut calls = 0;
    let got = tight(|| {
        calls += 1;
        Ok(reading(widths.next().unwrap()))
    })
    .unwrap();
    assert_eq!((calls, got.after - got.before), (3, Duration::from_millis(3)));
    calls = 0;
    let got = tight(|| {
        calls += 1;
        Ok(reading(9))
    })
    .unwrap();
    assert_eq!(calls, 4);
    assert_eq!(got.relative(origin).err(), Some(Error::Observation));
    calls = 0;
    assert_eq!(
        tight(|| {
            calls += 1;
            Err(Error::Read)
        })
        .err(),
        Some(Error::Read)
    );
    assert_eq!(calls, 1);
}
/// TASK-0261: live skips pictures under load; a gap of several frame intervals
/// is admitted there, up to the one-second budget. Order stays exact.
#[test]
fn live_clock_admits_skipped_pictures_within_the_age_budget_only() {
    let (key, base) = setup(4);
    let skipped = BOOT + 20_000_123 + 300_000_000;
    let mut strict = Clock::new(key, REALTIME, base.anchor()).unwrap();
    first(&mut strict, key);
    assert_eq!(
        strict.project(key, 2, skipped, read(key, 425, 325, 427)),
        Err(Error::Sequence)
    );
    let mut live = Clock::new(key, REALTIME, base.anchor())
        .unwrap()
        .with_skipped_pictures();
    first(&mut live, key);
    assert!(live.project(key, 2, skipped, read(key, 425, 325, 427)).is_ok());
    assert_eq!(
        live.project(key, 4, skipped + 33_333_333, read(key, 460, 360, 462)),
        Err(Error::Sequence)
    );
    let mut far = Clock::new(key, REALTIME, base.anchor())
        .unwrap()
        .with_skipped_pictures();
    first(&mut far, key);
    let beyond = BOOT + 20_000_123 + 1_000_000_001;
    assert_eq!(
        far.project(key, 2, beyond, read(key, 1126, 1026, 1128)),
        Err(Error::Sequence)
    );
}
#[test]
fn nanosecond_growth_cannot_hide_a_duplicate_microsecond() {
    let (key, mut clock) = setup(0);
    assert_eq!(
        clock
            .project(key, 1, BOOT + 20_000_001, read(key, 125, 25, 125))
            .unwrap()
            .at_us,
        120_000
    );
    assert_eq!(
        clock.project(key, 2, BOOT + 20_000_002, read(key, 126, 26, 126)),
        Err(Error::Sequence)
    );
}
#[test]
fn signed_future_and_age_budgets_are_checked_without_clamping() {
    let (key, base) = setup(0);
    let mut edge = Clock::new(key, REALTIME, base.anchor()).unwrap();
    let stamp = edge
        .project(key, 1, BOOT + 105_000_000, read(key, 200, 100, 200))
        .unwrap();
    assert_eq!(stamp.signed_age_ns, -5_000_000);
    assert_eq!(stamp.at_us, 205_000);
    let mut future = Clock::new(key, REALTIME, base.anchor()).unwrap();
    assert_eq!(
        future.project(key, 1, BOOT + 105_000_001, read(key, 200, 100, 200)),
        Err(Error::Age)
    );
    assert_eq!(future.last_attempt().unwrap().sensor_ns, BOOT + 105_000_001);
    assert_eq!(
        future.project(key, 1, BOOT + 20_000_000, read(key, 125, 25, 125)),
        Err(Error::Age)
    );
    let mut old = Clock::new(key, REALTIME, base.anchor()).unwrap();
    assert!(
        old.project(key, 1, BOOT + 100_000_000, read(key, 1200, 1100, 1200))
            .is_ok()
    );
    let mut stale = Clock::new(key, REALTIME, base.anchor()).unwrap();
    assert_eq!(
        stale.project(key, 1, BOOT + 99_999_999, read(key, 1200, 1100, 1200)),
        Err(Error::Age)
    );
    let mut before_room = Clock::new(key, REALTIME, base.anchor()).unwrap();
    assert_eq!(
        before_room.project(key, 1, BOOT - 200_000_000, read(key, 125, 25, 125)),
        Err(Error::Range)
    );
}
#[test]
fn large_device_uptime_stays_integer_and_read_failures_stay_first() {
    let (key, _) = setup(0);
    let large = i64::MAX - 1_000_000_000;
    let anchor = Reading {
        boot_ns: large,
        ..read(key, 100, 0, 100)
    };
    let mut clock = Clock::new(key, REALTIME, anchor).unwrap();
    let stamp = clock
        .project(
            key,
            1,
            large + 90_000_001,
            Reading {
                boot_ns: large + 100_000_000,
                ..read(key, 200, 100, 200)
            },
        )
        .unwrap();
    assert_eq!(stamp.at_us, 190_000);
    assert_eq!(stamp.sensor_ns, large + 90_000_001);
    assert_eq!(stamp.error_bound_ns, 1);
    assert_eq!(clock.invalidate(Error::Read), Error::Read);
    assert_eq!(clock.invalidate(Error::Age), Error::Read);
    assert_eq!(clock.observe(anchor), Err(Error::Read));
}
