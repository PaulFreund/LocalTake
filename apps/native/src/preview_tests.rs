use super::*;

// Independent normalized floating-point matrix and piecewise curves. This
// reference does not use production coefficients, lookup or rounded RGB codes.
fn display_reference(color: Color, y: u8, u: u8, v: u8) -> [f64; 3] {
    let (kr, kb, limited, transfer) = match color {
        Color::Bt601Limited(t) => (0.299, 0.114, true, t),
        Color::Bt601Full(t) => (0.299, 0.114, false, t),
        Color::Bt709Limited(t) => (0.2126, 0.0722, true, t),
        Color::Bt709Full(t) => (0.2126, 0.0722, false, t),
        Color::Unknown => return [f64::from(y); 3],
    };
    let l = (f64::from(y) - if limited { 16.0 } else { 0.0 }) / if limited { 219.0 } else { 255.0 };
    let cb = (f64::from(u) - 128.0) / if limited { 224.0 } else { 255.0 };
    let cr = (f64::from(v) - 128.0) / if limited { 224.0 } else { 255.0 };
    let r = l + 2.0 * (1.0 - kr) * cr;
    let b = l + 2.0 * (1.0 - kb) * cb;
    let g = (l - kr * r - kb * b) / (1.0 - kr - kb);
    [r, g, b].map(|code| {
        let code = code.clamp(0.0, 1.0);
        if transfer == Transfer::Srgb {
            return 255.0 * code;
        }
        let linear = if code < 0.081 {
            code / 4.5
        } else {
            ((code + 0.099) / 1.099).powf(1.0 / 0.45)
        };
        255.0
            * if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            }
    })
}

#[test]
fn display_transfer_and_both_matrices_ranges_match_independent_srgb_reference() {
    let s = settings(16, 16);
    let codes = [
        0, 1, 8, 15, 16, 17, 32, 48, 64, 81, 96, 112, 127, 128, 160, 192, 219, 235, 240, 255,
    ];
    let mut maximum = 0.0_f64;
    let mut cases = 0;
    for t in [Transfer::Bt709, Transfer::Srgb] {
        for color in [
            Color::Bt601Limited(t),
            Color::Bt601Full(t),
            Color::Bt709Limited(t),
            Color::Bt709Full(t),
        ] {
            for y in codes {
                for u in codes {
                    for v in codes {
                        let bytes = nv12(s, y, u, v);
                        let before = bytes.clone();
                        let f = thumbnail(s, color, 123, &bytes).unwrap();
                        let expected = display_reference(color, y, u, v);
                        for (&actual, expected) in f.rgb[..3].iter().zip(expected) {
                            let error = (f64::from(actual) - expected).abs();
                            maximum = maximum.max(error);
                            assert!(
                                error <= 0.65,
                                "{color:?} {y}/{u}/{v}: {actual} vs {expected}"
                            );
                        }
                        assert!(f.rgb.chunks_exact(3).all(|p| p == &f.rgb[..3]));
                        assert!(!f.monochrome);
                        assert_eq!(f.at_us, 123);
                        assert_eq!(bytes, before);
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 64_000);
    eprintln!("preview sRGB: {cases} uniform tuples, maximum channel error {maximum:.9}");
}

#[test]
fn display_gray_ramps_preserve_endpoints_and_distinguish_transfer_from_range_only() {
    let s = settings(16, 16);
    for color in [
        Color::Bt709Limited(Transfer::Bt709),
        Color::Bt709Full(Transfer::Bt709),
        Color::Bt709Limited(Transfer::Srgb),
        Color::Bt709Full(Transfer::Srgb),
    ] {
        let mut previous = 0;
        for y in 0..=255 {
            let input = nv12(s, y, 128, 128);
            let f = thumbnail(s, color, 0, &input).unwrap();
            let value = f.rgb[0];
            assert!(value >= previous);
            assert!(f.rgb.iter().all(|v| *v == value));
            if y == 0 {
                assert_eq!(value, 0);
            }
            if y == 255 {
                assert_eq!(value, 255);
            }
            previous = value;
        }
    }
    let bytes = nv12(s, 128, 128, 128);
    assert_eq!(
        thumbnail(s, Color::Bt709Full(Transfer::Srgb), 0, &bytes)
            .unwrap()
            .rgb[0],
        128
    );
    assert_eq!(
        thumbnail(s, Color::Bt709Full(Transfer::Bt709), 0, &bytes)
            .unwrap()
            .rgb[0],
        140
    );
    assert_eq!(thumbnail(s, Color::Unknown, 0, &bytes).unwrap().rgb[0], 128);
    assert_eq!(display_transfer()[0], 0);
    assert_eq!(display_transfer()[4096], 255);
    assert!(display_transfer().windows(2).all(|p| p[0] <= p[1]));
}

#[test]
fn display_sampling_keeps_spatial_chroma_pairs_and_aspect_after_transfer() {
    let mut random = 0x5ea1_5a11_u32;
    let mut samples = 0;
    for (w, h) in [(16, 16), (640, 480), (720, 1280)] {
        let s = settings(w, h);
        let mut input = vec![0; s.frame_bytes().unwrap()];
        for b in &mut input {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            *b = random as u8;
        }
        let before = input.clone();
        for t in [Transfer::Bt709, Transfer::Srgb] {
            for color in [
                Color::Bt601Limited(t),
                Color::Bt601Full(t),
                Color::Bt709Limited(t),
                Color::Bt709Full(t),
            ] {
                let f = thumbnail(s, color, 456, &input).unwrap();
                assert!(f.width <= PREVIEW_WIDTH && f.height <= PREVIEW_HEIGHT);
                for y in 0..f.height {
                    for x in 0..f.width {
                        let (sx, sx_end) = (x * w / f.width, (x + 1) * w / f.width);
                        let (sy, sy_end) = (y * h / f.height, (y + 1) * h / f.height);
                        let uv = (w * h + sy / 2 * w + sx / 2 * 2) as usize;
                        // Downscaling averages the luma of the pixel's source area (rounded).
                        let mut total = 0;
                        for yy in sy..sy_end {
                            for xx in sx..sx_end {
                                total += u32::from(input[(yy * w + xx) as usize]);
                            }
                        }
                        let count = (sx_end - sx) * (sy_end - sy);
                        let luma = ((total + count / 2) / count) as u8;
                        let expected = display_reference(color, luma, input[uv], input[uv + 1]);
                        let offset = (y * f.width + x) as usize * 3;
                        for (&actual, expected) in f.rgb[offset..offset + 3].iter().zip(expected) {
                            assert!((f64::from(actual) - expected).abs() <= 0.65);
                            samples += 1;
                        }
                    }
                }
                assert_eq!(input, before);
            }
        }
    }
    eprintln!("preview sRGB: {samples} spatial channel comparisons");
}

#[test]
fn near_size_filter_keeps_the_rounded_box_mean_for_strided_planes() {
    let (w, h) = (8usize, 6usize);
    let stride = 12;
    let mut luma = vec![255; stride * h];
    for row in 0..h {
        for col in 0..w {
            luma[row * stride + col] = (32 + 11 * row + 9 * col) as u8;
        }
    }
    let chroma = vec![128; stride * h / 2];
    let frame = thumbnail_within_planes(
        (w as u32, h as u32),
        Color::Unknown,
        (&luma, stride),
        (&chroma, stride),
        (7, 5),
    );
    assert_eq!((frame.width, frame.height), (6, 5));
    for (index, pixel) in frame.rgb.chunks_exact(3).enumerate() {
        let (row, col) = (index / 6, index % 6);
        let top = row * h / 5;
        let bottom = (row + 1) * h / 5;
        let left = col * w / 6;
        let right = (col + 1) * w / 6;
        let count = (bottom - top) * (right - left);
        let mut sum = 0;
        for row in top..bottom {
            sum += luma[row * stride + left..row * stride + right]
                .iter()
                .map(|&y| usize::from(y))
                .sum::<usize>();
        }
        assert_eq!(pixel, [((sum + count / 2) / count) as u8; 3]);
    }
}

#[test]
fn cropped_strided_preview_keeps_the_same_pixels_as_the_tight_visible_frame() {
    let s = settings(186, 110);
    let (w, h) = (s.width as usize, s.height as usize);
    let ys = w + 62;
    let uvs = w + 38;
    let mut y = vec![255; ys * (h + 2)];
    let mut uv = vec![0; uvs * (h / 2 + 1)];
    let mut tight = Vec::new();
    for (plane, stride, rows) in [(&mut y, ys, h), (&mut uv, uvs, h / 2)] {
        for (row, line) in plane.chunks_exact_mut(stride).take(rows).enumerate() {
            for (column, pixel) in line[..w].iter_mut().enumerate() {
                *pixel = (23 * column + 17 * row) as u8;
            }
            tight.extend_from_slice(&line[..w]);
        }
    }

    for color in [
        Color::Bt709Limited(Transfer::Bt709),
        Color::Bt601Full(Transfer::Srgb),
        Color::Unknown,
    ] {
        for target in [(200, 200), (113, 90), (143, 50)] {
            let packed = thumbnail_within(s, color, &tight, target).unwrap();
            let borrowed =
                thumbnail_within_planes((s.width, s.height), color, (&y, ys), (&uv, uvs), target);
            assert_eq!(
                (borrowed.width, borrowed.height),
                (packed.width, packed.height)
            );
            assert_eq!(borrowed.monochrome, packed.monochrome);
            assert_eq!(borrowed.rgb, packed.rgb);
        }
    }
}

#[test]
fn box_filter_reciprocal_preserves_all_rounded_byte_boundaries() {
    for divisor in [1, 2, 3, 4, 5, 6, 9, 127, 4096, 3840 * 2160] {
        let average = BoxAverage::new(divisor);
        for pixel in 0..=255 {
            let boundary = (pixel * divisor).saturating_sub(divisor / 2);
            for sum in [boundary.saturating_sub(1), boundary, boundary + 1] {
                if sum <= 255 * divisor {
                    assert_eq!(
                        u32::from(average.rounded(sum)),
                        (sum + divisor / 2) / divisor
                    );
                }
            }
        }
    }
}

#[test]
fn local_preview_consent_is_separate_and_rejects_old_frames_errors_and_late_conversion() {
    let hub = Hub::new();
    assert!(hub.capture_revision().is_none());
    let mut changes = hub.input_updates();
    hub.set_idle_allowed(true);
    let revision = hub.capture_revision().unwrap();
    assert!(changes.has_changed().unwrap());
    changes.borrow_and_update();
    let source = hub.idle_source("local only".into(), revision);
    let s = settings(16, 16);
    let bytes = nv12(s, 128, 128, 128);
    source.frame(s, Color::Unknown, 1, &bytes);
    assert!(hub.snapshot().frame.is_some());
    let conversion = hub.inner.lock().unwrap().revision;
    hub.set_enabled(false);
    hub.set_enabled(true);
    assert!(hub.snapshot().frame.is_none());
    source.publish(
        conversion,
        thumbnail(s, Color::Unknown, 200001, &bytes).unwrap(),
    );
    source.frame(s, Color::Unknown, 400001, &bytes);
    hub.failed(revision, "late old source failure");
    assert!(hub.snapshot().frame.is_none());
    assert!(hub.snapshot().error.is_empty());
    let current = hub.capture_revision().unwrap();
    hub.failed(current, "current source failure");
    assert_eq!(hub.snapshot().error, "current source failure");
    let next = hub.idle_source("new local view".into(), current);
    next.frame(s, Color::Unknown, 1, &bytes);
    drop(source);
    assert!(hub.snapshot().frame.is_some());
    assert!(hub.snapshot().error.is_empty());
    hub.set_idle_allowed(false);
    assert!(hub.snapshot().frame.is_none());
    let original = hub.source("recording preview".into());
    original.frame(s, Color::Unknown, 1, &bytes);
    assert!(hub.snapshot().frame.is_some());
    drop(next);
    hub.shutdown();
    hub.set_idle_allowed(true);
    hub.set_enabled(true);
    assert!(hub.capture_revision().is_none());
    assert!(!hub.snapshot().idle_allowed);
}
#[test]
fn idle_preview_rejects_cached_and_inflight_frames_from_revoked_live_revision() {
    let camera = localtake_native_core::live::Camera::default();
    camera.set_enabled(true);
    let hub = Hub::new();
    let revision = camera.capture_revision().unwrap();
    let old = hub.live_source("consented idle camera".into(), camera.clone(), revision);
    let s = settings(16, 16);
    let bytes = nv12(s, 128, 128, 128);
    old.frame(s, Color::Unknown, 1, &bytes);
    assert!(hub.snapshot().frame.is_some());
    let conversion = hub.inner.lock().unwrap().revision;
    camera.set_enabled(false);
    camera.set_enabled(true);
    assert!(hub.snapshot().frame.is_none());
    old.publish(
        conversion,
        thumbnail(s, Color::Unknown, 200_001, &bytes).unwrap(),
    );
    old.frame(s, Color::Unknown, 400_001, &bytes);
    assert!(hub.snapshot().frame.is_none());
    let next = hub.live_source(
        "replacement".into(),
        camera.clone(),
        camera.capture_revision().unwrap(),
    );
    next.frame(s, Color::Unknown, 1, &bytes);
    drop(old);
    assert_eq!(hub.snapshot().label, "replacement");
    assert!(hub.snapshot().frame.is_some());
    let recording = hub.source("independent original camera".into());
    camera.set_enabled(false);
    recording.frame(s, Color::Unknown, 1, &bytes);
    drop(next);
    assert!(hub.snapshot().frame.is_some());
    assert_eq!(hub.snapshot().label, "independent original camera");
}

fn settings(width: u32, height: u32) -> Settings {
    Settings {
        width,
        height,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn nv12(s: Settings, y: u8, u: u8, v: u8) -> Vec<u8> {
    let mut b = vec![y; s.frame_bytes().unwrap()];
    for pair in b[(s.width * s.height) as usize..].chunks_exact_mut(2) {
        pair.copy_from_slice(&[u, v]);
    }
    b
}
#[test]
fn conversion_uses_explicit_range_matrix_and_unknown_luma_without_touching_originals() {
    let s = settings(16, 16);
    for (color, y, u, v, expected) in [
        (
            Color::Bt601Limited(Transfer::Bt709),
            16,
            128,
            128,
            [0, 0, 0],
        ),
        (
            Color::Bt709Limited(Transfer::Bt709),
            235,
            128,
            128,
            [255, 255, 255],
        ),
        (Color::Bt601Full(Transfer::Bt709), 0, 128, 128, [0, 0, 0]),
        (
            Color::Bt709Full(Transfer::Bt709),
            255,
            128,
            128,
            [255, 255, 255],
        ),
        (
            Color::Bt601Limited(Transfer::Bt709),
            81,
            90,
            240,
            [255, 0, 0],
        ),
        (
            Color::Bt709Limited(Transfer::Bt709),
            63,
            102,
            240,
            [255, 0, 0],
        ),
        (Color::Unknown, 81, 90, 240, [81, 81, 81]),
    ] {
        let bytes = nv12(s, y, u, v);
        let original = bytes.clone();
        let f = thumbnail(s, color, 100, &bytes).unwrap();
        assert!(
            f.rgb
                .chunks_exact(3)
                .all(|p| p.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2))
        );
        assert_eq!(f.monochrome, color == Color::Unknown);
        assert_eq!(bytes, original);
    }
    assert!(thumbnail(s, Color::Unknown, 0, &vec![0; 383]).is_none());
    assert!(thumbnail(settings(17, 16), Color::Unknown, 0, &vec![0; 408]).is_none());
}
#[test]
fn downsampling_bounds_payload_preserves_aspect_and_selects_correct_chroma_pairs() {
    for (w, h, expected) in [
        (3840, 2160, (1920, 1080)),
        (640, 480, (640, 480)),
        (16, 2160, (8, 1080)),
        (3840, 16, (1920, 8)),
        (16, 16, (16, 16)),
    ] {
        let s = settings(w, h);
        let bytes = nv12(s, 81, 90, 240);
        let f = thumbnail(s, Color::Bt601Limited(Transfer::Bt709), 0, &bytes).unwrap();
        assert_eq!((f.width, f.height), expected);
        assert!(f.rgb.len() <= (PREVIEW_WIDTH * PREVIEW_HEIGHT * 3) as usize);
        assert!(
            f.rgb
                .chunks_exact(3)
                .all(|p| p[0] >= 253 && p[1] <= 2 && p[2] <= 2)
        );
    }
    let s = settings(16, 16);
    let mut b = nv12(s, 128, 128, 128);
    b[256..258].copy_from_slice(&[255, 0]);
    let f = thumbnail(s, Color::Bt601Full(Transfer::Bt709), 0, &b).unwrap();
    assert_eq!(&f.rgb[0..3], &f.rgb[3..6]);
    assert_eq!(&f.rgb[0..3], &f.rgb[16 * 3..16 * 3 + 3]);
    assert_ne!(&f.rgb[0..3], &f.rgb[6..9]);
}
#[test]
fn preview_fits_the_shown_box_with_area_averaging() {
    let hub = Hub::new();
    let sink = hub.source("Kamera 1".into());
    let s = settings(1920, 1080);
    // Vertical one-pixel stripes: area averaging gives an even gray, point
    // sampling would keep hard black/white columns (stair-steps).
    let mut bytes = nv12(s, 0, 128, 128);
    for (i, b) in bytes[..1920 * 1080].iter_mut().enumerate() {
        *b = if i % 2 == 0 { 0 } else { 254 };
    }
    hub.set_target(0, 0);
    hub.set_target(960, 600);
    sink.frame(s, Color::Unknown, 1, &bytes);
    let f = hub.snapshot().frame.unwrap();
    assert_eq!((f.width, f.height), (960, 540));
    assert!(f.rgb.iter().all(|v| *v == 127));
    // Larger than the picture or the bound: the picture keeps its own size.
    hub.set_target(4000, 3000);
    sink.frame(s, Color::Unknown, 40_000, &bytes);
    let f = hub.snapshot().frame.unwrap();
    assert_eq!((f.width, f.height), (1920, 1080));
}
#[test]
fn own_preview_enlarges_a_small_camera_smoothly_but_other_thumbnails_do_not() {
    let hub = Hub::new();
    let sink = hub.source("Kamera 1".into());
    // 720p room camera shown in a 1600 px wide stage tile.
    let s = settings(1280, 720);
    let mut bytes = nv12(s, 0, 128, 128);
    for row in bytes[..1280 * 720].chunks_exact_mut(1280) {
        row[640..].fill(200);
    }
    hub.set_target(1600, 1000);
    sink.frame(s, Color::Unknown, 1, &bytes);
    let f = hub.snapshot().frame.unwrap();
    assert_eq!((f.width, f.height), (1600, 900));
    // The edge gets an intermediate value instead of a hard pixel doubling.
    let row: Vec<u8> = f.rgb.chunks_exact(3).take(1600).map(|p| p[0]).collect();
    assert_eq!((row[0], row[1599]), (0, 200));
    assert!(row.iter().any(|v| *v > 0 && *v < 200));
    assert!(row.windows(2).all(|p| p[0] <= p[1]));
    // Remote/diagnostic thumbnails keep their source size.
    let t = thumbnail(s, Color::Unknown, 0, &bytes).unwrap();
    assert_eq!((t.width, t.height), (1280, 720));
}
#[test]
fn latest_only_throttling_and_busy_consumer_never_queue_or_block_source() {
    let hub = Hub::new();
    let sink = hub.source("Kamera 1".into());
    let s = settings(320, 180);
    let b = nv12(s, 81, 90, 240);
    sink.frame(s, Color::Bt601Limited(Transfer::Bt709), 0, &b);
    let first = hub.snapshot().frame.unwrap();
    let retired = Arc::downgrade(&first);
    for at in 1..PREVIEW_INTERVAL_US {
        if at % 1000 == 0 {
            sink.frame(s, Color::Bt601Limited(Transfer::Bt709), at, &b);
        }
    }
    assert_eq!(hub.snapshot().frame.unwrap().at_us, 0);
    sink.frame(s, Color::Bt601Limited(Transfer::Bt709), 200_000, &b);
    assert_eq!(hub.snapshot().frame.unwrap().at_us, 200_000);
    drop(first);
    assert!(retired.upgrade().is_none());
    // Simulate a busy consumer/owner: source taps return without waiting on it.
    let guard = hub.inner.lock().unwrap();
    sink.frame(s, Color::Bt601Limited(Transfer::Bt709), 400_000, &b);
    drop(guard);
    assert_eq!(hub.snapshot().frame.unwrap().at_us, 200_000);
    sink.frame(s, Color::Bt601Limited(Transfer::Bt709), 400_000, &b);
    assert_eq!(hub.snapshot().frame.unwrap().at_us, 400_000);
}
#[test]
fn pause_resume_close_replacement_and_shutdown_retire_inflight_and_old_source_frames() {
    let hub = Hub::new();
    let old = hub.source("Kamera 1".into());
    let s = settings(16, 16);
    let b = nv12(s, 128, 128, 128);
    let before_pause = hub.inner.lock().unwrap().revision;
    old.frame(s, Color::Unknown, 0, &b);
    assert!(hub.snapshot().frame.is_some());
    hub.set_enabled(false);
    assert!(hub.snapshot().frame.is_none());
    old.frame(s, Color::Unknown, 200_000, &b);
    assert!(hub.snapshot().frame.is_none());
    hub.set_enabled(true);
    old.publish(before_pause, thumbnail(s, Color::Unknown, 0, &b).unwrap());
    assert!(
        hub.snapshot().frame.is_none(),
        "conversion claimed before pause cannot return after resume"
    );
    old.frame(s, Color::Unknown, 200_000, &b);
    assert!(hub.snapshot().frame.is_some());
    let next = hub.source("Kamera 2".into());
    next.frame(s, Color::Unknown, 0, &b);
    old.close();
    old.frame(s, Color::Unknown, 1_000_000, &b);
    drop(old);
    assert_eq!(hub.snapshot().label, "Kamera 2");
    assert_eq!(hub.snapshot().frame.unwrap().at_us, 0);
    next.close();
    assert!(hub.snapshot().frame.is_none());
    assert!(hub.snapshot().label.is_empty());
    next.frame(s, Color::Unknown, 200_000, &b);
    assert!(hub.snapshot().frame.is_none());
    let after = hub.source("Kamera 3".into());
    hub.shutdown();
    after.frame(s, Color::Unknown, 0, &b);
    hub.source("Cannot reopen".into())
        .frame(s, Color::Unknown, 0, &b);
    assert!(hub.snapshot().frame.is_none());
    assert!(hub.snapshot().label.is_empty());
}
#[test]
fn compiled_display_transfer_matches_all_formula_samples() {
    let reference = super::reference_display_transfer();
    let compiled = super::display_transfer();
    for i in 0..=4096 {
        assert_eq!(compiled[i], reference[i], "display transfer sample {i}");
    }
}
