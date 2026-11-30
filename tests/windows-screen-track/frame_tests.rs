use super::*;
use std::time::Duration;
fn raw(at_hns: i64, pixel: [u8; 4]) -> screen_capture::Frame {
    screen_capture::Frame {
        width: 16,
        height: 16,
        at_hns,
        bytes: pixel.repeat(256),
    }
}
#[test]
fn geometry_keeps_native_pixels_and_rejects_odd_or_over_profile_input() {
    let p = Profile::new(640, 360, Quality::P720).unwrap();
    assert_eq!(
        (
            p.settings().width,
            p.settings().height,
            p.settings().bitrate
        ),
        (640, 360, 8_000_000)
    );
    assert!(matches!(
        Profile::new(641, 360, Quality::P720),
        Err(Error::Geometry)
    ));
    assert!(matches!(
        Profile::new(1920, 1080, Quality::P720),
        Err(Error::Quality)
    ));
    assert!(matches!(
        Profile::new(3842, 2160, Quality::P2160),
        Err(Error::Geometry)
    ));
    assert!(matches!(
        Profile::new(14, 16, Quality::P720),
        Err(Error::Geometry)
    ));
    assert!(Profile::new(1280, 718, Quality::P720).is_ok());
}
#[test]
fn primary_black_white_and_centered_mixed_chroma_have_known_values() {
    let p = Profile::new(16, 16, Quality::P720).unwrap();
    for (bgra, y, uv) in [
        ([0, 0, 0, 255], 16, [128, 128]),
        ([255, 255, 255, 255], 235, [128, 128]),
        ([0, 0, 255, 255], 63, [102, 240]),
        ([0, 255, 0, 255], 173, [42, 26]),
        ([255, 0, 0, 255], 32, [240, 118]),
    ] {
        let out = p
            .convert(16, 16, &bgra.repeat(256), Color::OpaqueSdrSrgb709)
            .unwrap();
        assert!(out[..256].iter().all(|v| *v == y));
        assert!(out[256..].chunks_exact(2).all(|v| v == uv));
    }
    let mut bytes = [0, 0, 0, 255].repeat(256);
    for y in (0..16).step_by(2) {
        for x in (0..16).step_by(2) {
            for (dx, dy, v) in [
                (0, 0, [0, 0, 255, 255]),
                (1, 0, [0, 255, 0, 255]),
                (0, 1, [255, 0, 0, 255]),
                (1, 1, [255, 255, 255, 255]),
            ] {
                let at = ((y + dy) * 16 + x + dx) * 4;
                bytes[at..at + 4].copy_from_slice(&v);
            }
        }
    }
    let out = p.convert(16, 16, &bytes, Color::OpaqueSdrSrgb709).unwrap();
    assert!(out[256..].iter().all(|v| *v == 128));
}
#[test]
fn color_alpha_and_exact_byte_length_are_required() {
    let p = Profile::new(16, 16, Quality::P720).unwrap();
    let bytes = [127, 127, 127, 255].repeat(256);
    assert_eq!(
        p.convert(16, 16, &bytes, Color::Unconfirmed),
        Err(Error::Color)
    );
    assert_eq!(
        p.convert(
            16,
            16,
            &[127, 127, 127, 254].repeat(256),
            Color::OpaqueSdrSrgb709
        ),
        Err(Error::Alpha)
    );
    assert_eq!(
        p.convert(16, 16, &bytes[..1023], Color::OpaqueSdrSrgb709),
        Err(Error::Geometry)
    );
    assert_eq!(
        p.convert(18, 16, &bytes, Color::OpaqueSdrSrgb709),
        Err(Error::Geometry)
    );
    let gray = p.convert(16, 16, &bytes, Color::OpaqueSdrSrgb709).unwrap();
    // sRGB gray is linearized/re-encoded; copying nonlinear values gives 125.
    assert!(gray[..256].iter().all(|v| *v == 114));
}
#[test]
fn uniform_and_one_channel_changes_match_the_frozen_color_contract() {
    // Frozen pre-optimization converter, 18x22: SHA-256 of the 594-byte
    // reference is 57289a857fc3ef0834eb0ca68c7b9cc22bffe1babd84846ead2e4802bbfa7d59.
    // Alternate uniform blocks with a one-bit B/G/R change at each other pixel.
    // Non-power-of-two rows exercise both paths at row and UV-plane edges.
    let (w, h) = (18, 22);
    let mut bytes = vec![255; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let block = (y / 2) * (w / 2) + x / 2;
            let pixel = [
                (block * 37 % 256) as u8,
                (block * 19 % 256) as u8,
                (block * 73 % 256) as u8,
                255,
            ];
            let at = (y * w + x) * 4;
            bytes[at..at + 4].copy_from_slice(&pixel);
            if block % 4 != 0 && (y % 2) * 2 + x % 2 == block % 3 + 1 {
                bytes[at + block % 3] ^= 1;
            }
        }
    }
    let source = bytes.clone();
    let expected: Vec<u8> = include_str!("convert-mixed-18x22.nv12.hex")
        .split_ascii_whitespace()
        .map(|v| u8::from_str_radix(v, 16).unwrap())
        .collect();
    assert_eq!(expected.len(), w * h * 3 / 2);
    let mut output = vec![165; expected.len()];
    convert::convert(w, h, &bytes, &mut output).unwrap();
    assert_eq!(output, expected);
    assert_eq!(bytes, source);
}
#[test]
fn alpha_anywhere_is_rejected_before_any_uniform_block_is_written() {
    let mut bytes = [47, 113, 191, 255].repeat(256);
    let mut output = vec![165; 384];
    for pixel in 0..256 {
        for alpha in [0, 1, 254] {
            bytes[pixel * 4 + 3] = alpha;
            assert_eq!(
                convert::convert(16, 16, &bytes, &mut output),
                Err(convert::Error::Alpha)
            );
            assert!(output.iter().all(|v| *v == 165));
            bytes[pixel * 4 + 3] = 255;
        }
    }
}
#[test]
fn qpc_preserves_source_time_and_accepts_a_fresh_frame_after_a_static_gap() {
    let origin = Instant::now();
    let p = Profile::new(16, 16, Quality::P720).unwrap();
    let mut b = Bridge::new(p, origin, origin, 10_000_000, origin).unwrap();
    let first = b
        .frame(
            &raw(10_123_450, [0, 0, 0, 255]),
            origin + Duration::from_micros(12350),
            Color::OpaqueSdrSrgb709,
        )
        .unwrap();
    assert_eq!((first.qpc_100ns, first.local_us), (10_123_450, 12345));
    let second = b
        .frame(
            &raw(30_123_450, [0, 0, 0, 255]),
            origin + Duration::from_micros(2_012_350),
            Color::OpaqueSdrSrgb709,
        )
        .unwrap();
    assert_eq!(second.local_us - first.local_us, 2_000_000);
    assert_eq!(second.nv12.len(), 384);
}
#[test]
fn stale_future_missing_reversed_and_uncertain_qpc_fail_closed() {
    let o = Instant::now();
    let p = Profile::new(16, 16, Quality::P720).unwrap();
    assert!(matches!(
        Bridge::new(p, o, o, 10_000_000, o + Duration::from_micros(5001)),
        Err(Error::Clock)
    ));
    assert!(matches!(Bridge::new(p, o, o, -1, o), Err(Error::Clock)));
    for (time, now) in [(0, 0), (-1, 0), (10_060_000, 0), (10_000_000, 1_000_001)] {
        let mut b = Bridge::new(p, o, o, 10_000_000, o).unwrap();
        assert!(matches!(
            b.frame(
                &raw(time, [0, 0, 0, 255]),
                o + Duration::from_micros(now),
                Color::OpaqueSdrSrgb709
            ),
            Err(Error::Clock)
        ));
        assert!(matches!(
            b.frame(
                &raw(10_000_010, [0, 0, 0, 255]),
                o + Duration::from_micros(1),
                Color::OpaqueSdrSrgb709
            ),
            Err(Error::Clock)
        ));
    }
    let mut b = Bridge::new(p, o, o, 10_000_000, o).unwrap();
    b.frame(
        &raw(10_000_020, [0, 0, 0, 255]),
        o + Duration::from_micros(2),
        Color::OpaqueSdrSrgb709,
    )
    .unwrap();
    assert!(matches!(
        b.frame(
            &raw(10_000_010, [0, 0, 0, 255]),
            o + Duration::from_micros(2),
            Color::OpaqueSdrSrgb709
        ),
        Err(Error::Clock)
    ));
}
#[test]
#[ignore = "Writes a color corpus; requires an explicit fresh root for the independent oracle."]
fn full_color_corpus_for_independent_reference() {
    let root = std::path::PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_TRACK_CONVERSION_ROOT")
            .expect("fresh corpus directory required"),
    );
    let work = std::fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap();
    assert_eq!(std::fs::canonicalize(root.parent().unwrap()).unwrap(), work);
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-track-conversion-")
    );
    std::fs::create_dir(&root).unwrap();
    let mut bytes = Vec::with_capacity(256 * 256 * 4);
    for g in 0..256 {
        for r in 0..256 {
            bytes.extend_from_slice(&[((r * 19 + g * 37) % 256) as u8, g as u8, r as u8, 255]);
        }
    }
    let out = Profile::new(256, 256, Quality::P720)
        .unwrap()
        .convert(256, 256, &bytes, Color::OpaqueSdrSrgb709)
        .unwrap();
    for (name, data) in [("source.bgra", bytes), ("converted.nv12", out)] {
        use std::io::Write;
        let mut f = std::fs::File::create_new(root.join(name)).unwrap();
        f.write_all(&data).unwrap();
        f.sync_all().unwrap();
    }
}
