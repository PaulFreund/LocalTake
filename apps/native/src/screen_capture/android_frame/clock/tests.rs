use super::*;
const MONO: i64 = 7_000_000_000_000;
fn reading(t: Instant, ms: u64) -> Reading {
    Reading {
        before: t + Duration::from_millis(ms),
        monotonic_ns: MONO + ms as i64 * 1_000_000,
        after: t + Duration::from_millis(ms) + Duration::from_nanos(1_000),
    }
}
fn stamp(clock: &mut Clock, t: Instant, raw: i64, signal_ms: i64, read_ms: u64) -> Result<Fact> {
    clock.project(raw, MONO + signal_ms * 1_000_000, reading(t, read_ms))
}
#[test]
fn fixed_anchor_keeps_raw_pts_nanoseconds_and_never_uses_arrival_time() {
    let t = Instant::now();
    let anchor = reading(t, 0);
    let mut c = Clock::new(anchor).unwrap();
    let first = stamp(&mut c, t, 123_456_789, 90, 100).unwrap();
    assert_eq!(first.anchor(), anchor);
    assert_eq!(first.raw_image_ns(), 123_456_789);
    assert_eq!(first.signal_ns(), MONO + 90_000_000);
    assert_eq!(
        first.relative_ns(t).unwrap(),
        (90_000_000, 90_000_500, 90_001_000)
    );
    let delayed = stamp(&mut c, t, 123_456_790, 120, 400).unwrap();
    assert_eq!(
        delayed.relative_ns(t).unwrap(),
        (120_000_000, 120_000_500, 120_001_000)
    );
    assert_eq!(delayed.observed(), reading(t, 400));
    assert_eq!(delayed.anchor(), anchor);
    assert_eq!(
        first.bounds(),
        (
            t + Duration::from_nanos(90_000_000),
            t + Duration::from_nanos(90_000_500),
            t + Duration::from_nanos(90_001_000)
        )
    );
}
#[test]
fn invalid_pending_future_or_old_fences_are_terminal_without_fallback() {
    let t = Instant::now();
    for signal in [-1, 0, i64::MAX, MONO + 101_000_000, MONO - 1_000_000_000] {
        let mut c = Clock::new(reading(t, 0)).unwrap();
        assert_eq!(c.project(1, signal, reading(t, 100)), Err(Error::Clock));
        assert_eq!(stamp(&mut c, t, 2, 105, 110), Err(Error::Clock));
    }
    for raw in [0, -1] {
        let mut c = Clock::new(reading(t, 0)).unwrap();
        assert_eq!(stamp(&mut c, t, raw, 90, 100), Err(Error::Clock));
    }
}
#[test]
fn each_clock_sample_requires_positive_monotonic_time_and_a_bounded_ordered_bracket() {
    let t = Instant::now();
    for anchor in [
        Reading {
            monotonic_ns: 0,
            ..reading(t, 0)
        },
        Reading {
            before: t + Duration::from_secs(1),
            ..reading(t, 0)
        },
        Reading {
            after: t + Duration::from_nanos(MAX_BRACKET_NS + 1),
            ..reading(t, 0)
        },
    ] {
        assert!(Clock::new(anchor).is_err());
    }
    let mut c = Clock::new(reading(t, 0)).unwrap();
    let excessive = Reading {
        after: t + Duration::from_millis(106),
        ..reading(t, 100)
    };
    assert_eq!(
        c.project(1, MONO + 90_000_000, excessive),
        Err(Error::Clock)
    );
}
#[test]
fn disjoint_clock_observations_and_reversed_reads_cannot_rebase() {
    let t = Instant::now();
    for next in [
        Reading {
            monotonic_ns: MONO + 400_000_000,
            ..reading(t, 200)
        },
        reading(t, 90),
        Reading {
            monotonic_ns: MONO + 90_000_000,
            ..reading(t, 200)
        },
    ] {
        let mut c = Clock::new(reading(t, 0)).unwrap();
        stamp(&mut c, t, 1, 90, 100).unwrap();
        assert_eq!(c.project(2, MONO + 110_000_000, next), Err(Error::Clock));
        assert_eq!(stamp(&mut c, t, 3, 120, 130), Err(Error::Clock));
    }
}
#[test]
fn raw_image_and_fence_sequences_are_independently_strict_and_never_rounded() {
    let t = Instant::now();
    for (raw, signal) in [(1, MONO + 110_000_000), (2, MONO + 90_000_000)] {
        let mut c = Clock::new(reading(t, 0)).unwrap();
        stamp(&mut c, t, 1, 90, 100).unwrap();
        assert_eq!(c.project(raw, signal, reading(t, 120)), Err(Error::Clock));
    }
    let mut c = Clock::new(reading(t, 0)).unwrap();
    let fact = c.project(17, MONO + 90_000_123, reading(t, 100)).unwrap();
    assert_eq!(
        fact.relative_ns(t).unwrap(),
        (90_000_123, 90_000_623, 90_001_123)
    );
}
#[test]
fn room_projection_preserves_interval_and_rejects_a_later_origin() {
    let t = Instant::now();
    let mut c = Clock::new(reading(t, 0)).unwrap();
    let fact = stamp(&mut c, t, 23, 90, 100).unwrap();
    assert_eq!(
        fact.relative_ns(t - Duration::from_secs(1)).unwrap(),
        (1_090_000_000, 1_090_000_500, 1_090_001_000)
    );
    assert_eq!(
        fact.relative_ns(t + Duration::from_millis(91)),
        Err(Error::Clock)
    );
}

#[test]
fn descheduled_pair_is_remeasured_without_rebasing_or_changing_the_fence() {
    let t = Instant::now();
    let anchor = reading(t, 0);
    let mut c = Clock::new(anchor).unwrap();
    stamp(&mut c, t, 1, 90, 100).unwrap();
    // Actual A1 failure: a 6,465,800 ns bracket, but an 11 ms old fence.
    let interrupted = Reading {
        after: t + Duration::from_millis(200) + Duration::from_nanos(6_465_800),
        ..reading(t, 200)
    };
    let recovered = reading(t, 207);
    let mut samples = [Ok(interrupted), Ok(recovered)].into_iter();
    let next = paired_read(|| samples.next().expect("bounded second measurement")).unwrap();
    assert_eq!(next, recovered);
    let fact = c.project(2, MONO + 189_000_000, next).unwrap();
    assert_eq!(fact.anchor(), anchor);
    assert_eq!(fact.signal_ns(), MONO + 189_000_000);
    assert_eq!(
        fact.relative_ns(t).unwrap(),
        (189_000_000, 189_000_500, 189_001_000)
    );
}

#[test]
fn paired_measurements_remain_bounded_and_do_not_rescue_old_fences() {
    let t = Instant::now();
    let wide = Reading {
        after: t + Duration::from_nanos(MAX_BRACKET_NS + 1),
        ..reading(t, 0)
    };
    let mut count = 0;
    assert_eq!(
        paired_read(|| {
            count += 1;
            Ok(wide)
        }),
        Err(Error::Clock)
    );
    assert_eq!(count, 3);
    let mut c = Clock::new(reading(t, 0)).unwrap();
    let next = paired_read(|| Ok(reading(t, 1101))).unwrap();
    assert_eq!(c.project(1, MONO + 100_000_000, next), Err(Error::Clock));
    // A reversed/invalid sample or read error is terminal, not retried.
    for sample in [
        Ok(Reading {
            monotonic_ns: 0,
            ..reading(t, 0)
        }),
        Ok(Reading {
            before: t + Duration::from_secs(1),
            ..reading(t, 0)
        }),
        Err(Error::Clock),
    ] {
        let mut count = 0;
        assert_eq!(
            paired_read(|| {
                count += 1;
                sample
            }),
            Err(Error::Clock)
        );
        assert_eq!(count, 1);
    }
}
