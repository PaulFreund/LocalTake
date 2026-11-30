use super::{
    clock::{Anchor, Relation},
    *,
};
use crate::video_source::Transfer;
fn time(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
fn relation() -> Relation {
    Relation {
        rate: 1.0,
        source_anchor: time(20, 1),
        host_anchor: time(100, 1),
    }
}
fn anchor(origin: Instant) -> Anchor {
    let before = origin + Duration::from_secs(2);
    Anchor::new(
        origin,
        before,
        time(100, 1),
        before + Duration::from_nanos(100),
    )
    .unwrap()
}
fn stamp(origin: Instant, n: i64) -> Stamp {
    anchor(origin)
        .map(
            time(20_000 + n * 100, 1000),
            relation(),
            origin + Duration::from_millis(2500),
        )
        .unwrap()
}
fn pool() -> Arc<Pool> {
    let settings = Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let pool = Pool::new(Layout::new(settings).unwrap()).unwrap();
    pool.arm().unwrap();
    pool
}
#[test]
fn rational_thirtieths_are_projected_with_bounds_without_a_100ns_requirement() {
    let origin = Instant::now();
    let source = time(601, 30);
    let result = anchor(origin)
        .map(source, relation(), origin + Duration::from_millis(2100))
        .unwrap();
    assert_eq!(result.source(), source);
    assert_eq!(result.relation(), relation());
    let (low, high) = result.local_bounds_ns();
    assert!(low <= 2_033_333_333 && high >= 2_033_333_334);
    assert!(high - low <= 102);
}
#[test]
fn nanosecond_pts_above_float_integer_precision_remain_unchanged() {
    let origin = Instant::now();
    let source = time(9_007_199_254_740_993, 1_000_000_000);
    let relation = Relation {
        source_anchor: time(source.value - 1_000_001, source.scale),
        ..relation()
    };
    let result = anchor(origin)
        .map(source, relation, origin + Duration::from_millis(2100))
        .unwrap();
    assert_eq!(result.source(), source);
    let (low, high) = result.local_bounds_ns();
    assert!(low <= 2_001_000_001 && high >= 2_001_000_001);
    assert!(high - low <= 101);
}
#[test]
fn host_correlation_rejects_wide_reversed_and_pre_origin_brackets() {
    let origin = Instant::now();
    let before = origin + Duration::from_secs(2);
    assert!(
        Anchor::new(
            origin,
            before,
            time(100, 1),
            before + Duration::from_millis(5)
        )
        .is_ok()
    );
    assert!(
        Anchor::new(
            origin,
            before,
            time(100, 1),
            before + Duration::from_millis(5) + Duration::from_nanos(1)
        )
        .is_err()
    );
    assert!(Anchor::new(origin, before, time(100, 1), origin).is_err());
    assert!(Anchor::new(before, origin, time(100, 1), before).is_err());
    assert!(anchor(origin).map(time(20, 1), relation(), before).is_err());
}
#[test]
fn invalid_rounded_epochs_or_negative_times_are_rejected_at_every_input() {
    let origin = Instant::now();
    let valid = time(20, 1);
    for bad in [
        Time { flags: 0, ..valid },
        Time { flags: 2, ..valid },
        Time { flags: 5, ..valid },
        Time { flags: 7, ..valid },
        Time { epoch: 1, ..valid },
        Time { value: -1, ..valid },
        Time { scale: 0, ..valid },
        Time { scale: -1, ..valid },
    ] {
        assert!(Anchor::new(origin, origin, bad, origin).is_err());
        for (source, relation) in [
            (bad, relation()),
            (
                valid,
                Relation {
                    source_anchor: bad,
                    ..relation()
                },
            ),
            (
                valid,
                Relation {
                    host_anchor: bad,
                    ..relation()
                },
            ),
        ] {
            assert_eq!(
                anchor(origin).map(source, relation, origin + Duration::from_millis(2100)),
                Err(Error::Time)
            );
        }
    }
}
#[test]
fn nonfinite_stopped_or_out_of_policy_rates_never_become_timestamps() {
    let origin = Instant::now();
    for rate in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.,
        -1.,
        0.998,
        1.002,
    ] {
        assert_eq!(
            anchor(origin).map(
                time(20, 1),
                Relation { rate, ..relation() },
                origin + Duration::from_millis(2100)
            ),
            Err(Error::Time)
        );
    }
}
#[test]
fn source_per_host_rate_is_inverted_for_both_positive_and_negative_deltas() {
    let origin = Instant::now();
    for (rate, source, expected, now) in [
        (1. + 1. / 1024., time(21_025, 1000), 3_024_000_000, 4000),
        (1. - 1. / 1024., time(21_023, 1000), 3_024_000_000, 4000),
        (1. + 1. / 1024., time(198_975, 10_000), 1_897_600_000, 2100),
    ] {
        let result = anchor(origin)
            .map(
                source,
                Relation { rate, ..relation() },
                origin + Duration::from_millis(now),
            )
            .unwrap();
        let (low, high) = result.local_bounds_ns();
        assert!(low <= expected && high >= expected);
        assert!(high - low <= 102);
    }
}
#[test]
fn anchors_outside_the_declared_distance_or_local_domain_fail_without_overflow() {
    let origin = Instant::now();
    let now = origin + Duration::from_millis(2100);
    for (source, relation) in [
        (time(366 * 24 * 60 * 60 + 21, 1), relation()),
        (
            time(i64::MAX, 1),
            Relation {
                source_anchor: time(0, 1),
                ..relation()
            },
        ),
        (
            time(20, 1),
            Relation {
                host_anchor: time(i64::MAX, 1),
                ..relation()
            },
        ),
    ] {
        assert_eq!(anchor(origin).map(source, relation, now), Err(Error::Time));
    }
}
#[test]
fn freshness_checks_bound_stale_and_future_projections_without_replacing_pts() {
    let origin = Instant::now();
    assert!(
        anchor(origin)
            .map(
                time(20, 1),
                relation(),
                origin + Duration::from_secs(3) + Duration::from_nanos(1)
            )
            .is_err()
    );
    assert!(
        anchor(origin)
            .map(
                time(20_200, 1000),
                relation(),
                origin + Duration::from_millis(2100)
            )
            .is_err()
    );
    assert!(
        anchor(origin)
            .map(
                time(201_049, 10_000),
                relation(),
                origin + Duration::from_millis(2100)
            )
            .is_ok()
    );
}
#[test]
fn delayed_callbacks_and_fresh_host_brackets_preserve_the_same_capture_projection() {
    let origin = Instant::now();
    let source = time(120, 1);
    let before = origin + Duration::from_secs(102);
    let first = Anchor::new(
        origin,
        before,
        time(200, 1),
        before + Duration::from_nanos(100),
    )
    .unwrap()
    .map(source, relation(), before + Duration::from_millis(100))
    .unwrap();
    let before = origin + Duration::from_millis(102_800);
    let late = Anchor::new(
        origin,
        before,
        time(2008, 10),
        before + Duration::from_nanos(100),
    )
    .unwrap()
    .map(source, relation(), before + Duration::from_millis(100))
    .unwrap();
    assert_eq!(first, late);
    assert_eq!(late.local_bounds_ns(), (102_000_000_000, 102_000_000_100));
}
#[test]
fn mapped_time_color_bytes_and_raw_pts_stay_with_the_exact_frame_lease() {
    let origin = Instant::now();
    let pool = pool();
    let callback = Callback(pool.clone(), None);
    let color = Color::Bt601Limited(Transfer::Srgb);
    let mut reads = Vec::new();
    for n in 0..3 {
        let at = stamp(origin, n);
        assert!(
            callback
                .fill_timed(at, |out| {
                    out.fill(n as u8);
                    Ok(color)
                })
                .unwrap()
        );
        reads.push(pool.take().unwrap());
    }
    assert!(
        !callback
            .fill_timed(stamp(origin, 3), |_| panic!("three leases held"))
            .unwrap()
    );
    let old = reads.remove(1);
    let old_time = old.timing();
    drop(old);
    let at = stamp(origin, 4);
    assert!(
        callback
            .fill_timed(at, |out| {
                out.fill(4);
                Ok(Color::Unknown)
            })
            .unwrap()
    );
    let reused = pool.take().unwrap();
    assert_ne!(reused.timing(), old_time);
    assert_eq!(reused.timing(), Some(at));
    assert_eq!(reused.timestamp(), at.source());
    assert_eq!(reused.color(), Color::Unknown);
    assert_eq!(reused.bytes(), vec![4; 384]);
    for (read, n) in reads.iter().zip([0, 2]) {
        assert_eq!(read.timing(), Some(stamp(origin, n)));
        assert_eq!(read.timestamp(), stamp(origin, n).source());
        assert_eq!(read.color(), color);
        assert_eq!(read.bytes(), vec![n as u8; 384]);
    }
}
#[test]
fn increasing_raw_pts_cannot_hide_a_regressing_sdk_projection() {
    let origin = Instant::now();
    let pool = pool();
    let a = anchor(origin);
    let first = a
        .map(
            time(20, 1),
            relation(),
            origin + Duration::from_millis(2200),
        )
        .unwrap();
    assert!(
        pool.fill_timed(first, |out| {
            out.fill(1);
            Ok(Color::Unknown)
        })
        .unwrap()
    );
    let regressed = a
        .map(
            time(201, 10),
            Relation {
                host_anchor: time(999, 10),
                ..relation()
            },
            origin + Duration::from_millis(2200),
        )
        .unwrap();
    assert_eq!(
        pool.fill_timed(regressed, |_| panic!("regression before copy")),
        Err(Error::Time)
    );
    assert!(pool.take().is_none());
    assert_eq!(pool.arm(), Err(Error::Time));
}
#[test]
fn closing_during_copy_and_unqualified_downgrade_cannot_publish_a_clock_stamp() {
    let origin = Instant::now();
    let p = pool();
    let old = p.clone();
    assert_eq!(
        p.fill_timed(stamp(origin, 0), |out| {
            out.fill(9);
            old.close();
            Ok(Color::Unknown)
        }),
        Ok(false)
    );
    assert!(p.take().is_none());
    let p = pool();
    assert!(
        p.fill_timed(stamp(origin, 0), |_| Ok(Color::Unknown))
            .unwrap()
    );
    assert_eq!(
        p.fill(time(201, 10), |_| panic!("mapped pool cannot downgrade")),
        Err(Error::Time)
    );
    assert!(p.take().is_none());
    let next = pool();
    assert!(
        next.fill_timed(stamp(origin, 1), |_| Ok(Color::Unknown))
            .unwrap()
    );
    assert_eq!(next.take().unwrap().timing(), Some(stamp(origin, 1)));
}
