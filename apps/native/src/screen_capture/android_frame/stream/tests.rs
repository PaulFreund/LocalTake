use super::super::{DATASPACE_SRGB, Metadata, Reader};
use super::*;
use std::time::Duration;
const MONO: i64 = 8_000_000_000_000;
fn profile() -> Profile {
    Profile::new(16, 16, Quality::P720).unwrap()
}
fn clock(origin: Instant) -> clock::Clock {
    clock::Clock::new(clock::Reading {
        before: origin,
        monotonic_ns: MONO,
        after: origin + Duration::from_nanos(20),
    })
    .unwrap()
}
fn frame(c: &mut clock::Clock, o: Instant, ns: u64, raw: i64, rgba: [u8; 4]) -> Frame {
    let mut frame = Reader::new((16, 16))
        .unwrap()
        .read(
            Metadata {
                api: 34,
                format: 1,
                data_space: DATASPACE_SRGB,
                timestamp_ns: raw,
                storage: (16, 16),
                crop: (0, 0, 16, 16),
                row: 64,
                pixel: 4,
            },
            &rgba.repeat(256),
        )
        .unwrap();
    frame.ready = Some(
        c.project(
            raw,
            MONO + ns as i64,
            clock::Reading {
                before: o + Duration::from_nanos(ns + 100),
                monotonic_ns: MONO + ns as i64 + 110,
                after: o + Duration::from_nanos(ns + 120),
            },
        )
        .unwrap(),
    );
    frame
}
#[test]
fn qualified_conversion_preserves_ns_facts_and_known_color_vectors_in_one_output() {
    let o = Instant::now();
    let mut clock = clock(o);
    let mut converter = Converter::new(profile(), o).unwrap();
    let mut pointer = None;
    for (i, (rgba, y, uv)) in [
        ([0, 0, 0, 255], 16, [128, 128]),
        ([255, 255, 255, 255], 235, [128, 128]),
        ([255, 0, 0, 255], 63, [102, 240]),
        ([0, 255, 0, 255], 173, [42, 26]),
        ([0, 0, 255, 255], 32, [240, 118]),
        ([127, 127, 127, 255], 114, [128, 128]),
    ]
    .into_iter()
    .enumerate()
    {
        let ns = 1_000_123 + i as u64 * 1_000_000;
        let raw = 41 + i as i64;
        let f = frame(&mut clock, o, ns, raw, rgba);
        let p = converter
            .convert(&f, o + Duration::from_nanos(ns + 1000))
            .unwrap();
        assert!(p.bytes()[..256].iter().all(|v| *v == y));
        assert!(p.bytes()[256..].chunks_exact(2).all(|v| v == uv));
        assert_eq!(p.timing().bounds_ns(), (ns, ns + 10, ns + 20));
        assert_eq!(p.timing().at_us(), ns / 1000);
        assert_eq!(p.timing().fact(), f.ready.unwrap());
        assert_eq!(p.timing().fact().raw_image_ns(), raw);
        assert_eq!(p.source_color().api(), 34);
        assert_eq!(p.source_color().data_space(), DATASPACE_SRGB);
        assert_eq!(p.color(), Color::Bt709Limited(Transfer::Bt709));
        assert_eq!(p.chroma_location(), ChromaLocation::Center);
        let address = p.bytes().as_ptr() as usize;
        if let Some(old) = pointer {
            assert_eq!(address, old);
        }
        pointer = Some(address);
    }
}
#[test]
fn profile_keeps_pixels_quality_and_same_uhd_budget_in_both_orientations() {
    for (w, h, q, bitrate) in [
        (1280, 720, Quality::P720, 8_000_000),
        (720, 1280, Quality::P720, 8_000_000),
        (1920, 1080, Quality::P1080, 20_000_000),
        (1080, 1920, Quality::P1080, 20_000_000),
        (3840, 2160, Quality::P2160, 50_000_000),
        (2160, 3840, Quality::P2160, 50_000_000),
    ] {
        let s = Profile::new(w, h, q).unwrap().settings();
        assert_eq!(
            (s.width, s.height, s.rate_num, s.rate_den, s.bitrate),
            (w, h, 30, 1, bitrate)
        );
        assert_eq!(s.frame_bytes().unwrap(), w as usize * h as usize * 3 / 2);
    }
    for (w, h, q) in [
        (1280, 722, Quality::P720),
        (722, 1280, Quality::P720),
        (2160, 3840, Quality::P1080),
        (3840, 3840, Quality::P2160),
        (3842, 2160, Quality::P2160),
        (15, 16, Quality::P720),
        (17, 16, Quality::P720),
    ] {
        assert!(matches!(Profile::new(w, h, q), Err(Error::Format)));
    }
    // Exercise the rotated arithmetic beyond the former 2160-row boundary,
    // while keeping this synthetic case small and independent of a codec.
    let mut out = vec![0; 16 * 2162 * 3 / 2];
    pixels::convert(16, 2162, &[0, 0, 0, 255].repeat(16 * 2162), &mut out).unwrap();
    assert!(out[..16 * 2162].iter().all(|v| *v == 16));
}
#[test]
fn missing_color_time_bad_alpha_and_resizing_latch_without_partial_publication() {
    let o = Instant::now();
    let mut c = clock(o);
    let good = frame(&mut c, o, 1_000_000, 41, [127, 127, 127, 255]);
    for (mut bad, expected) in [
        (
            frame(&mut clock(o), o, 1_000_000, 41, [0, 0, 0, 255]),
            Error::Color,
        ),
        (
            frame(&mut clock(o), o, 1_000_000, 41, [0, 0, 0, 255]),
            Error::Clock,
        ),
        (
            frame(&mut clock(o), o, 1_000_000, 41, [0, 0, 0, 255]),
            Error::Alpha,
        ),
        (
            frame(&mut clock(o), o, 1_000_000, 41, [0, 0, 0, 255]),
            Error::Format,
        ),
    ] {
        match expected {
            Error::Color => bad.color = None,
            Error::Clock => bad.ready = None,
            Error::Alpha => bad.bgra[1023] = 254,
            Error::Format => bad.width = 18,
            _ => unreachable!(),
        };
        let mut converter = Converter::new(profile(), o).unwrap();
        let now = o + Duration::from_millis(2);
        assert!(matches!(converter.convert(&bad,now),Err(e) if e==expected));
        assert!(matches!(converter.convert(&good,now),Err(e) if e==expected));
    }
}
#[test]
fn foreign_anchor_wrong_image_or_stale_handover_cannot_use_arrival_time() {
    let o = Instant::now();
    let first = frame(&mut clock(o), o, 1_000_000, 41, [0, 0, 0, 255]);
    let mut converter = Converter::new(profile(), o).unwrap();
    converter
        .convert(&first, o + Duration::from_millis(2))
        .unwrap();
    let shifted = o + Duration::from_millis(1);
    let other = frame(&mut clock(shifted), shifted, 2_000_000, 42, [0, 0, 0, 255]);
    assert!(matches!(
        converter.convert(&other, o + Duration::from_millis(4)),
        Err(Error::Clock)
    ));
    for mode in 0..4 {
        let mut converter = Converter::new(
            profile(),
            if mode == 3 {
                o + Duration::from_millis(2)
            } else {
                o
            },
        )
        .unwrap();
        let mut f = frame(&mut clock(o), o, 1_000_000, 41, [0, 0, 0, 255]);
        let now = match mode {
            0 => {
                f.timestamp_ns = 42;
                o + Duration::from_millis(2)
            }
            1 => o + Duration::from_secs(2),
            2 => o,
            _ => o + Duration::from_millis(3),
        };
        assert!(matches!(converter.convert(&f, now), Err(Error::Clock)));
    }
}
#[test]
fn duplicate_quantized_time_and_reversed_facts_fail_but_static_gaps_are_real() {
    let o = Instant::now();
    let mut c = clock(o);
    let a = frame(&mut c, o, 1_000_000, 41, [0, 0, 0, 255]);
    let b = frame(&mut c, o, 1_000_200, 42, [0, 0, 0, 255]);
    let mut converter = Converter::new(profile(), o).unwrap();
    converter.convert(&a, o + Duration::from_millis(2)).unwrap();
    assert!(matches!(
        converter.convert(&b, o + Duration::from_millis(2)),
        Err(Error::Clock)
    ));
    let mut c = clock(o);
    let a = frame(&mut c, o, 1_000_000, 41, [0, 0, 0, 255]);
    let b = frame(&mut c, o, 2_001_000_000, 42, [0, 0, 0, 255]);
    let mut converter = Converter::new(profile(), o).unwrap();
    converter.convert(&a, o + Duration::from_millis(2)).unwrap();
    let p = converter
        .convert(&b, o + Duration::from_nanos(2_001_001_000))
        .unwrap();
    assert_eq!(p.timing().at_us(), 2_001_000);
    drop(p);
    assert!(matches!(
        converter.convert(&a, o + Duration::from_millis(2)),
        Err(Error::Clock)
    ));
}
