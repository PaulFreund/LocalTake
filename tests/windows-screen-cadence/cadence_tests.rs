use super::*;
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 1_000_000,
    }
}
fn frame(at: u64) -> Frame {
    Frame {
        qpc_100ns: 10_000_000 + at as i64 * 10,
        local_us: at,
        nv12: vec![128; 384],
    }
}
fn drain(c: &mut Cadence, now: u64) -> Vec<Picture> {
    let mut out = Vec::new();
    while let Some(p) = c.next(now).unwrap() {
        out.push(p);
    }
    out
}
#[test]
fn long_static_seed_has_exact_stop_and_explicit_source_preserving_holds() {
    let mut c = Cadence::new(1_000_000, settings()).unwrap();
    c.push(frame(900_000)).unwrap();
    c.stop(8_250_001).unwrap();
    let pictures = drain(&mut c, 8_350_001);
    assert!(c.finished());
    assert_eq!(pictures.len(), 15);
    assert_eq!(
        pictures
            .iter()
            .map(|p| u64::from(p.duration_us))
            .sum::<u64>(),
        7_250_001
    );
    for (i, p) in pictures.iter().enumerate() {
        assert_eq!(p.at_us, 1_000_000 + i as u64 * 500_000);
        assert_eq!(p.origin.kind, Kind::Held);
        assert_eq!(p.origin.source_us, 900_000);
        assert_eq!(p.origin.qpc_100ns, 19_000_000);
        assert!(p.bytes.iter().all(|b| *b == 128));
    }
    assert_eq!(pictures.last().unwrap().duration_us, 250_001);
    assert!(c.next(8_350_001).unwrap().is_none());
}
#[test]
fn measured_change_splits_presentation_without_snapping_source_time() {
    let mut c = Cadence::new(1_000_000, settings()).unwrap();
    c.push(frame(1_000_000)).unwrap();
    c.push(frame(1_233_337)).unwrap();
    c.stop(2_100_003).unwrap();
    let p = drain(&mut c, 2_200_003);
    assert_eq!(p.len(), 3);
    assert_eq!((p[0].at_us, p[0].duration_us), (1_000_000, 233_337));
    assert_eq!(p[0].origin.kind, Kind::Captured);
    assert_eq!((p[1].at_us, p[1].duration_us), (1_233_337, 500_000));
    assert_eq!(p[1].origin.kind, Kind::Captured);
    assert_eq!((p[2].at_us, p[2].duration_us), (1_733_337, 366_666));
    assert_eq!(p[2].origin.kind, Kind::Held);
    assert_eq!(p[2].origin.qpc_100ns, p[1].origin.qpc_100ns);
}
#[test]
fn watermark_does_not_emit_short_poll_intervals_and_late_input_is_latched() {
    let mut c = Cadence::new(0, settings()).unwrap();
    c.push(frame(0)).unwrap();
    assert!(c.next(599_999).unwrap().is_none());
    let p = c.next(600_000).unwrap().unwrap();
    assert_eq!(p.duration_us, 500_000);
    assert!(matches!(c.push(frame(499_999)), Err(Error::Late)));
    assert!(matches!(c.next(1_100_000), Err(Error::Late)));
    let mut c = Cadence::new(0, settings()).unwrap();
    c.push(frame(0)).unwrap();
    drain(&mut c, 1_100_000);
    assert_eq!(c.stop(999_999), Err(Error::Late));
}
#[test]
fn source_queue_overflow_missing_frame_bad_clock_and_stop_are_explicit() {
    let mut c = Cadence::new(0, settings()).unwrap();
    for i in 0..8 {
        c.push(frame(i * 33_334)).unwrap();
    }
    assert_eq!(c.push(frame(9 * 33_334)), Err(Error::Capacity));
    assert_eq!(c.stop(2_000_000), Err(Error::Capacity));
    let mut c = Cadence::new(0, settings()).unwrap();
    c.stop(1).unwrap();
    assert_eq!(c.next_deadline_us(), Some(100_001));
    assert!(matches!(c.next(100_001), Err(Error::Empty)));
    let mut c = Cadence::new(10, settings()).unwrap();
    assert_eq!(c.stop(9), Err(Error::Input));
    let mut c = Cadence::new(0, settings()).unwrap();
    c.push(frame(0)).unwrap();
    c.next(500_000).unwrap();
    assert!(matches!(c.next(499_999), Err(Error::Input)));
}
#[test]
fn stop_excludes_later_source_and_latest_prestart_seed_is_used() {
    let mut c = Cadence::new(1_000_000, settings()).unwrap();
    c.push(frame(800_000)).unwrap();
    c.push(frame(900_000)).unwrap();
    c.push(frame(1_500_000)).unwrap();
    c.stop(1_200_000).unwrap();
    assert!(!c.push(frame(1_600_000)).unwrap());
    let p = drain(&mut c, 1_300_000);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].origin.source_us, 900_000);
    assert_eq!(p[0].duration_us, 200_000);
    assert!(c.finished());
}
