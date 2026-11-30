use super::super::{
    ChromaLocation, Color, Error, Frame, LiveConverter, LiveFrame, Meta, Plan, Stamp, Time,
    clock::{self, Observation, Relation},
    color::pixels,
    frame::Pool,
};
use crate::{
    video_encoder::Settings,
    video_source::{Color as VideoColor, Transfer},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn plan() -> Plan {
    Plan {
        width: 16,
        height: 16,
        fps: 30,
        cursor: false,
    }
}
fn settings(p: Plan) -> Settings {
    Settings {
        width: p.width as u32,
        height: p.height as u32,
        rate_num: p.fps,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn pool(p: Plan) -> Arc<Pool> {
    let pool = Pool::new(p);
    pool.accept(true);
    pool
}
fn t(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
fn stamp(n: i64) -> Stamp {
    let origin = Instant::now();
    clock::project(
        origin,
        t(600 + n, 30),
        Observation {
            status: 0,
            before: origin + Duration::from_secs(2),
            host: t(100, 1),
            after: origin + Duration::from_secs(2) + Duration::from_nanos(100),
            relation: Relation {
                rate: 1.0,
                source_anchor: t(20, 1),
                host_anchor: t(100, 1),
            },
            checked: origin + Duration::from_secs(3),
        },
    )
    .unwrap()
}
fn meta(s: Stamp, color: Color) -> Meta {
    Meta {
        pts: s.source(),
        duration: Time {
            value: -7,
            scale: 0,
            flags: 16,
            epoch: 9,
        },
        display_time: Some(9_007_199_254_740_993),
        color,
    }
}
fn put(pool: &Arc<Pool>, n: i64, color: Color, bytes: &[u8]) -> Frame {
    let s = stamp(n);
    assert!(
        pool.fill_timed(meta(s, color), s, |out| {
            out.copy_from_slice(bytes);
            Ok(())
        })
        .unwrap()
    );
    pool.take().unwrap()
}
fn solid(p: Plan, bgra: [u8; 4]) -> Vec<u8> {
    bgra.repeat(p.width * p.height)
}
fn error(converter: &mut LiveConverter, frame: &Frame, expected: Error) {
    assert!(matches!(converter.convert(frame),Err(actual) if actual==expected));
}
fn checked(frame: &LiveFrame<'_>) {
    assert_eq!(frame.color(), VideoColor::Bt709Limited(Transfer::Bt709));
    assert_eq!(frame.chroma_location(), ChromaLocation::Center);
    assert_eq!(frame.bytes().len(), frame.settings().frame_bytes().unwrap());
}
// Independent floating-point oracle: no fixed-point transfer LUT or integer
// rounding implementation is shared with the production conversion.
fn rgb(p: &[u8]) -> [f64; 3] {
    [p[2], p[1], p[0]].map(|v| {
        let s = f64::from(v) / 255.;
        let linear = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
        if linear < 0.018 {
            linear * 4.5
        } else {
            1.099 * linear.powf(0.45) - 0.099
        }
    })
}
fn reference(w: usize, h: usize, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0; w * h * 3 / 2];
    for by in (0..h).step_by(2) {
        for bx in (0..w).step_by(2) {
            let (mut cb, mut cr) = (0., 0.);
            for y in by..by + 2 {
                for x in bx..bx + 2 {
                    let at = y * w + x;
                    let [r, g, b] = rgb(&bytes[at * 4..at * 4 + 4]);
                    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    out[at] = (16. + 219. * luma).round() as u8;
                    cb += (b - luma) / 1.8556;
                    cr += (r - luma) / 1.5748;
                }
            }
            let uv = w * h + by / 2 * w + bx;
            out[uv] = (128. + 224. * cb / 4.).round() as u8;
            out[uv + 1] = (128. + 224. * cr / 4.).round() as u8;
        }
    }
    out
}
#[test]
fn exact_settings_match_plan_without_hidden_resize_or_rate_change() {
    let p = plan();
    let valid = settings(p);
    assert!(LiveConverter::new(p, valid).is_ok());
    for invalid in [
        Settings { width: 18, ..valid },
        Settings {
            height: 18,
            ..valid
        },
        Settings {
            rate_num: 29,
            ..valid
        },
        Settings {
            rate_num: 60,
            rate_den: 2,
            ..valid
        },
        Settings {
            rate_den: 0,
            ..valid
        },
        Settings {
            bitrate: 0,
            ..valid
        },
    ] {
        assert!(matches!(LiveConverter::new(p, invalid), Err(Error::Format)));
    }
}
#[test]
fn conversion_limits_are_encoder_minimum_and_capture_maximum() {
    for p in [
        Plan { width: 2, ..plan() },
        Plan {
            width: 15,
            ..plan()
        },
        Plan {
            width: 3842,
            ..plan()
        },
        Plan {
            height: 2162,
            ..plan()
        },
        Plan { fps: 61, ..plan() },
        Plan {
            width: usize::MAX,
            ..plan()
        },
    ] {
        assert!(matches!(
            LiveConverter::new(p, settings(p)),
            Err(Error::Format)
        ));
    }
    let p = Plan {
        width: 1920,
        height: 1080,
        fps: 60,
        cursor: true,
    };
    let c = LiveConverter::new(p, settings(p)).unwrap();
    assert_eq!(c.bytes.len(), 3_110_400);
}
#[test]
fn primaries_gray_black_white_and_bgra_channel_order_have_known_bytes() {
    for (pixel, y, uv) in [
        ([0, 0, 0, 255], 16, [128, 128]),
        ([255, 255, 255, 255], 235, [128, 128]),
        ([0, 0, 255, 255], 63, [102, 240]),
        ([0, 255, 0, 255], 173, [42, 26]),
        ([255, 0, 0, 255], 32, [240, 118]),
        ([127, 127, 127, 255], 114, [128, 128]),
    ] {
        let p = plan();
        let pool = pool(p);
        let f = put(&pool, 1, Color::Srgb, &solid(p, pixel));
        let mut c = LiveConverter::new(p, settings(p)).unwrap();
        let out = c.convert(&f).unwrap();
        checked(&out);
        assert!(out.bytes()[..256].iter().all(|v| *v == y));
        assert!(out.bytes()[256..].chunks_exact(2).all(|v| v == uv));
    }
}
#[test]
fn all_gray_codes_match_independent_transfer_and_are_not_srgb_relabels() {
    let p = Plan {
        width: 256,
        ..plan()
    };
    let mut input = Vec::new();
    for _ in 0..p.height {
        for v in 0..=255 {
            input.extend([v, v, v, 255]);
        }
    }
    let pool = pool(p);
    let f = put(&pool, 1, Color::Srgb, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    let out = c.convert(&f).unwrap();
    let expected = reference(p.width, p.height, &input);
    for (&a, &b) in out.bytes().iter().zip(&expected) {
        assert!(a.abs_diff(b) <= 1);
    }
    assert_eq!(out.bytes()[127], 114);
    assert_eq!(out.bytes()[0], 16);
    assert_eq!(out.bytes()[255], 235);
}
#[test]
fn mixed_color_corpus_matches_independent_float_oracle_within_one_code() {
    let p = Plan {
        width: 256,
        height: 256,
        ..plan()
    };
    let mut input = Vec::new();
    for g in 0..256 {
        for r in 0..256 {
            input.extend([((r * 19 + g * 37) % 256) as u8, g as u8, r as u8, 255]);
        }
    }
    let pool = pool(p);
    let f = put(&pool, 1, Color::Srgb, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    let out = c.convert(&f).unwrap();
    let expected = reference(p.width, p.height, &input);
    for (at, (&a, &b)) in out.bytes().iter().zip(&expected).enumerate() {
        assert!(a.abs_diff(b) <= 1, "code {at}: {a} != {b}");
    }
    assert_eq!(f.bytes(), input);
}
#[test]
fn centered_chroma_preserves_all_four_luma_samples_and_geometry() {
    let p = plan();
    let mut input = solid(p, [0, 0, 0, 255]);
    for y in (0..p.height).step_by(2) {
        for x in (0..p.width).step_by(2) {
            for (dx, dy, pixel) in [
                (0, 0, [0, 0, 255, 255]),
                (1, 0, [0, 255, 0, 255]),
                (0, 1, [255, 0, 0, 255]),
                (1, 1, [255, 255, 255, 255]),
            ] {
                let at = ((y + dy) * p.width + x + dx) * 4;
                input[at..at + 4].copy_from_slice(&pixel);
            }
        }
    }
    let pool = pool(p);
    let f = put(&pool, 1, Color::Srgb, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    let out = c.convert(&f).unwrap();
    assert_eq!(&out.bytes()[..2], &[63, 173]);
    assert_eq!(&out.bytes()[16..18], &[32, 235]);
    assert!(out.bytes()[256..].iter().all(|v| *v == 128));
    checked(&out);
}
#[test]
fn converted_view_keeps_exact_raw_metadata_interval_sequence_and_settings() {
    let p = plan();
    let pool = pool(p);
    let f = put(&pool, 1, Color::Srgb, &solid(p, [20, 90, 160, 255]));
    let raw = f.meta();
    let timing = f.timing().unwrap();
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    let out = c.convert(&f).unwrap();
    assert_eq!(out.source_meta(), raw);
    assert_eq!(out.timing(), timing);
    assert_eq!(out.sequence(), f.sequence());
    assert!(out.settings() == settings(p));
    assert_eq!(raw.duration.flags, 16);
    assert_eq!(raw.color, Color::Srgb);
    checked(&out);
}
#[test]
fn unknown_color_never_inherits_requested_srgb_and_failure_is_sticky() {
    let p = plan();
    let pool = pool(p);
    let input = solid(p, [1, 2, 3, 255]);
    let unknown = put(&pool, 1, Color::Unknown, &input);
    let known = put(&pool, 2, Color::Srgb, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    error(&mut c, &unknown, Error::Color);
    assert!(c.bytes.iter().all(|b| *b == 0));
    error(&mut c, &known, Error::Color);
}
#[test]
fn missing_color_after_success_cannot_publish_old_converted_pixels() {
    let p = plan();
    let pool = pool(p);
    let input = solid(p, [255, 255, 255, 255]);
    let first = put(&pool, 1, Color::Srgb, &input);
    let unknown = put(&pool, 2, Color::Unknown, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    assert_eq!(c.convert(&first).unwrap().bytes()[0], 235);
    error(&mut c, &unknown, Error::Color);
    error(&mut c, &first, Error::Color);
}
#[test]
fn every_nonopaque_alpha_is_rejected_without_silent_compositing() {
    let p = plan();
    let input = solid(p, [100, 120, 140, 255]);
    for alpha in 0..255 {
        let pool = pool(p);
        let mut bytes = input.clone();
        *bytes.last_mut().unwrap() = alpha;
        let f = put(&pool, 1, Color::Srgb, &bytes);
        let mut c = LiveConverter::new(p, settings(p)).unwrap();
        error(&mut c, &f, Error::Alpha);
        assert!(c.bytes.iter().all(|v| *v == 0));
        assert_eq!(f.bytes(), bytes);
    }
}
#[test]
fn failed_alpha_after_success_leaves_no_new_publishable_result() {
    let p = plan();
    let pool = pool(p);
    let good = put(&pool, 1, Color::Srgb, &solid(p, [255, 0, 0, 255]));
    let bad = put(&pool, 2, Color::Srgb, &solid(p, [0, 0, 255, 254]));
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    c.convert(&good).unwrap();
    let before = c.bytes.clone();
    error(&mut c, &bad, Error::Alpha);
    assert_eq!(c.bytes, before);
    error(&mut c, &good, Error::Alpha);
}
#[test]
fn unqualified_test_pool_frame_cannot_enter_live_conversion() {
    let p = plan();
    let pool = pool(p);
    let s = stamp(1);
    assert!(
        pool.fill(meta(s, Color::Srgb), |out| {
            out.copy_from_slice(&solid(p, [0, 0, 0, 255]));
            Ok(())
        })
        .unwrap()
    );
    let f = pool.take().unwrap();
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    error(&mut c, &f, Error::Time);
}
#[test]
fn same_frame_cannot_be_converted_twice_as_a_new_live_frame() {
    let p = plan();
    let pool = pool(p);
    let f = put(&pool, 1, Color::Srgb, &solid(p, [0, 0, 0, 255]));
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    c.convert(&f).unwrap();
    error(&mut c, &f, Error::Time);
}
#[test]
fn held_older_frame_cannot_follow_newer_local_interval() {
    let p = plan();
    let pool = pool(p);
    let first = put(&pool, 1, Color::Srgb, &solid(p, [0, 0, 0, 255]));
    let second = put(&pool, 2, Color::Srgb, &solid(p, [255, 255, 255, 255]));
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    c.convert(&second).unwrap();
    error(&mut c, &first, Error::Time);
}
#[test]
fn another_pool_cannot_rebind_even_with_identical_plan_and_later_pts() {
    let p = plan();
    let first = pool(p);
    let second = pool(p);
    let input = solid(p, [0, 0, 0, 255]);
    let a = put(&first, 1, Color::Srgb, &input);
    let b = put(&second, 2, Color::Srgb, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    c.convert(&a).unwrap();
    error(&mut c, &b, Error::Changed);
    error(&mut c, &a, Error::Changed);
}
#[test]
fn changed_plan_cursor_or_geometry_is_rejected_before_publication() {
    let p = plan();
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    let other = Plan { cursor: true, ..p };
    let pool = pool(other);
    let f = put(&pool, 1, Color::Srgb, &solid(other, [0, 0, 0, 255]));
    error(&mut c, &f, Error::Format);
}
#[test]
fn source_lease_survives_pool_close_without_converter_retaining_pool_payload() {
    let p = plan();
    let pool = pool(p);
    let f = put(&pool, 1, Color::Srgb, &solid(p, [0, 255, 0, 255]));
    let weak = Arc::downgrade(&pool);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    pool.close();
    let strong = Arc::strong_count(&pool);
    let out = c.convert(&f).unwrap();
    assert_eq!(out.bytes()[0], 173);
    assert_eq!(Arc::strong_count(&pool), strong);
    drop(out);
    drop(f);
    drop(pool);
    assert!(weak.upgrade().is_none());
    assert!(c.source.as_ref().unwrap().upgrade().is_none());
}
#[test]
fn preview_sequence_gaps_remain_gaps_without_generated_duration_or_frames() {
    let p = plan();
    let pool = pool(p);
    let input = solid(p, [0, 0, 0, 255]);
    let first = put(&pool, 1, Color::Srgb, &input);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    c.convert(&first).unwrap();
    drop(first);
    for n in 2..=4 {
        let s = stamp(n);
        assert!(
            pool.fill_timed(meta(s, Color::Srgb), s, |out| {
                out.copy_from_slice(&input);
                Ok(())
            })
            .unwrap()
        );
    }
    let f = pool.take().unwrap();
    let out = c.convert(&f).unwrap();
    assert_eq!(out.sequence(), 4);
    assert_eq!(out.source_meta().pts, t(604, 30));
    assert_eq!(pool.dropped(), 2);
    assert_eq!(out.source_meta().duration.flags, 16);
}
#[test]
fn one_output_allocation_is_reused_and_source_bytes_remain_untouched() {
    let p = plan();
    let pool = pool(p);
    let mut c = LiveConverter::new(p, settings(p)).unwrap();
    let pointer = c.bytes.as_ptr();
    let capacity = c.bytes.capacity();
    for n in 1..=20 {
        let input = solid(p, [n as u8, 127, 240, 255]);
        let f = put(&pool, n, Color::Srgb, &input);
        let out = c.convert(&f).unwrap();
        assert_eq!(out.bytes().as_ptr(), pointer);
        assert_eq!(f.bytes(), input);
        checked(&out);
    }
    assert_eq!(c.bytes.capacity(), capacity);
    assert_eq!(c.bytes.len(), 384);
}
#[test]
fn shared_pixel_kernel_rejects_bad_layout_and_alpha_before_any_write() {
    let input = solid(plan(), [10, 20, 30, 255]);
    for (w, h, length) in [
        (0, 16, 384),
        (usize::MAX, 16, 384),
        (16, usize::MAX, 384),
        (15, 16, 384),
        (16, 15, 384),
        (16, 16, 383),
        (16, 16, 385),
    ] {
        let mut output = vec![91; length];
        assert_eq!(
            pixels::convert(w, h, &input, &mut output),
            Err(pixels::Error::Geometry)
        );
        assert!(output.iter().all(|v| *v == 91));
    }
    let mut output = vec![91; 384];
    assert_eq!(
        pixels::convert(16, 16, &input[..1023], &mut output),
        Err(pixels::Error::Geometry)
    );
    let mut bad = input.clone();
    bad[1023] = 254;
    assert_eq!(
        pixels::convert(16, 16, &bad, &mut output),
        Err(pixels::Error::Alpha)
    );
    assert!(output.iter().all(|v| *v == 91));
}
