use super::*;
use localtake_native_core::media_clock::SampleTime;
use uuid::Uuid;
fn p(submitted: u64, queued: usize, frame: f64, start: Instant, ms: u64) -> Position {
    let observed = start + Duration::from_millis(ms);
    Position {
        submitted,
        queued,
        observed,
        uncertainty: Duration::ZERO,
        device: Some(port::DevicePosition {
            ticks: (frame * 8.) as u64,
            frequency: 384_000,
            qpc: 1_000_000 + ms * 10_000,
            observed,
            uncertainty: Duration::ZERO,
        }),
    }
}
fn span(timestamp: u32, ratio: f64, now: Instant) -> port::OutputSpan {
    let first = SampleTime {
        timestamp,
        fraction: 0.37,
        sender_time: None,
    };
    port::OutputSpan {
        peer: Uuid::new_v4(),
        stream: Uuid::new_v4(),
        frames: 960,
        first,
        last: first.advance(959. * ratio).unwrap(),
        received: now,
    }
}
#[test]
fn fractional_device_position_uses_retained_pcm_metadata_behind_the_client_head() {
    let now = Instant::now();
    let mut t = Timeline::default();
    let start = p(4800, 1920, 2400., now, 0);
    assert!(
        t.observe(Some(start), now)
            .unwrap()
            .device
            .unwrap()
            .continuous
    );
    let a = span(u32::MAX - 30, 1.0007, now);
    let b = span(9000, 0.9993, now);
    t.written_at(960, vec![a.clone()], now + Duration::from_millis(1));
    t.written_at(960, vec![b.clone()], now + Duration::from_millis(2));
    let current = p(6720, 960, 5280.5, now, 60);
    let head = t.observe(Some(current), current.observed).unwrap();
    assert_eq!(head.sources[0].stream, b.stream);
    let device = head.device.unwrap();
    assert!(device.continuous);
    assert_eq!(device.sources[0].stream, a.stream);
    assert!((device.sources[0].position.distance(a.first).unwrap() - 480.5 * 1.0007).abs() < 1e-9);
    let seam = p(6720, 480, 5759.5, now, 70);
    let device = t
        .observe(Some(seam), seam.observed)
        .unwrap()
        .device
        .unwrap();
    assert!(
        device.continuous && device.sources.is_empty(),
        "do not extrapolate the last sample across an unverified quantum boundary"
    );
}
#[test]
fn possible_gaps_and_bad_device_clocks_latch_unknown_until_a_new_output_owner() {
    let now = Instant::now();
    for kind in 0..8 {
        let mut t = Timeline::default();
        t.observe(Some(p(4800, 1920, 2400., now, 0)), now);
        t.written_at(960, vec![span(0, 1., now)], now + Duration::from_millis(1));
        let mut bad = p(5760, 1920, 3360., now, 20);
        match kind {
            0 => bad.queued = 0,
            1 => bad.device.as_mut().unwrap().ticks = 2399 * 8,
            2 => bad.device.as_mut().unwrap().qpc = 999_999,
            3 => bad.device.as_mut().unwrap().frequency = 192_000,
            4 => bad.device.as_mut().unwrap().ticks = 3841 * 8,
            5 => bad.device.as_mut().unwrap().uncertainty = Duration::from_millis(11),
            6 => bad.device.as_mut().unwrap().observed = now - Duration::from_millis(101),
            _ => {
                bad = p(5760, 1920, 2400., now, 100);
            }
        }
        let d = t.observe(Some(bad), bad.observed).unwrap().device;
        assert!(
            d.is_none_or(|d| !d.continuous && d.sources.is_empty()),
            "bad clock {kind}"
        );
        let next = p(5760, 960, 4320., now, 120);
        assert!(
            !t.observe(Some(next), next.observed)
                .unwrap()
                .device
                .unwrap()
                .continuous
        );
    }
    let mut t = Timeline::default();
    t.observe(Some(p(4800, 1920, 2400., now, 0)), now);
    t.observe(None, now);
    assert!(
        !t.observe(Some(p(4800, 1920, 2400., now, 0)), now)
            .unwrap()
            .device
            .unwrap()
            .continuous
    );
    assert!(
        Timeline::default()
            .observe(Some(p(4800, 1920, 2400., now, 0)), now)
            .unwrap()
            .device
            .unwrap()
            .continuous
    );
}
#[test]
fn transient_missing_clock_keeps_continuity_but_late_write_or_long_gap_does_not() {
    let now = Instant::now();
    let mut c = device::Continuity::default();
    c.observe(p(4800, 1920, 2400., now, 0), 2880, now, false);
    let mut missing = p(5760, 1920, 3360., now, 20);
    missing.device = None;
    assert!(c.observe(missing, 3840, missing.observed, false).is_none());
    let next = p(6720, 1920, 4320., now, 40);
    assert!(
        c.observe(next, 4800, next.observed, false)
            .unwrap()
            .continuous
    );
    c.written(next.observed + Duration::from_millis(41));
    assert!(
        !c.observe(next, 4800, next.observed, false)
            .unwrap()
            .continuous
    );
    let mut c = device::Continuity::default();
    c.observe(p(4800, 1920, 2400., now, 0), 2880, now, false);
    let late = p(6720, 1920, 4320., now, 201);
    assert!(
        !c.observe(late, 4800, late.observed, false)
            .unwrap()
            .continuous
    );
}
