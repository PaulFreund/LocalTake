//! Real-size CPU fixtures only; no SDK, capture device or OS encoder runs.
use super::*;
use crate::video_encoder::Settings;
use std::time::{Duration, Instant};

fn plan() -> Plan {
    Plan {
        width: 3840,
        height: 2160,
        fps: 30,
        cursor: true,
    }
}
fn meta(n: i64) -> Meta {
    Meta {
        pts: Time {
            value: n,
            scale: 30,
            flags: 1,
            epoch: 0,
        },
        duration: Time::default(),
        display_time: Some(n as u64),
        color: Color::Srgb,
    }
}

#[test]
fn uhd_native_extent_accepts_padded_rows_and_rejects_truncation_or_excess() {
    let p = plan().validate().unwrap();
    assert_eq!(p.bytes(), 33_177_600);
    assert_eq!(p.bytes() * 3, 99_532_800);
    let stride = 16_384;
    let size = stride * p.height;
    let extent = stride * (p.height - 1) + p.width * 4;
    assert_eq!(p.extent(size, stride), Ok(extent));
    assert_eq!(p.extent(extent - 1, stride), Err(Error::Format));
    assert_eq!(p.extent(size + 1, stride), Err(Error::Format));
    assert_eq!(p.extent(size, stride + 1), Err(Error::Format));
    assert_eq!(p.extent(size, p.width * 4 - 1), Err(Error::Format));
    for (w, h) in [(3842, 2160), (3840, 2162), (3839, 2160), (3840, 2159)] {
        assert_eq!(
            Plan {
                width: w,
                height: h,
                ..p
            }
            .validate(),
            Err(Error::Format)
        );
    }
}

#[test]
fn uhd_three_raw_leases_remain_bounded_and_recycle_after_pressure() {
    let pool = frame::Pool::new(plan());
    pool.accept(true);
    let mut held = Vec::new();
    for n in 1..=3 {
        assert_eq!(
            pool.fill(meta(n), |out| {
                out.fill(n as u8);
                Ok(())
            }),
            Ok(true)
        );
        held.push(pool.take().unwrap());
    }
    assert_eq!(
        pool.fill(meta(4), |_| panic!("no fourth raw allocation")),
        Ok(false)
    );
    assert_eq!(pool.dropped(), 1);
    for (i, f) in held.iter().enumerate() {
        assert_eq!(f.bytes().len(), 33_177_600);
        assert!(f.bytes().iter().all(|b| *b == (i + 1) as u8));
    }
    drop(held.remove(0));
    assert_eq!(
        pool.fill(meta(5), |out| {
            out.fill(5);
            Ok(())
        }),
        Ok(true)
    );
    assert_eq!(pool.take().unwrap().bytes()[33_177_599], 5);
    pool.close();
    assert_eq!(held[1].bytes()[33_177_599], 3);
}

#[test]
fn uhd_padded_pixels_convert_without_resize_and_keep_exact_source_clock() {
    let p = plan();
    let s = Settings {
        width: 3840,
        height: 2160,
        rate_num: 30,
        rate_den: 1,
        bitrate: 50_000_000,
    };
    let stride = 16_384;
    let mut sdk = vec![0x7f; stride * p.height];
    for y in 0..p.height {
        for (x, pixel) in sdk[y * stride..y * stride + p.width * 4]
            .chunks_exact_mut(4)
            .enumerate()
        {
            let value = if x < p.width / 2 { 0 } else { 255 };
            pixel.copy_from_slice(&[value, value, value, 255]);
        }
    }
    let origin = Instant::now();
    let raw = Time {
        value: 9_007_199_254_740_993,
        scale: 1000,
        flags: 1,
        epoch: 0,
    };
    let stamp = clock::project(
        origin,
        raw,
        clock::Observation {
            status: 0,
            before: origin + Duration::from_secs(2),
            host: Time {
                value: 100,
                scale: 1,
                flags: 1,
                epoch: 0,
            },
            after: origin + Duration::from_secs(2) + Duration::from_nanos(100),
            relation: clock::Relation {
                rate: 1.,
                source_anchor: raw,
                host_anchor: Time {
                    value: 100,
                    scale: 1,
                    flags: 1,
                    epoch: 0,
                },
            },
            checked: origin + Duration::from_secs(2) + Duration::from_nanos(100),
        },
    )
    .unwrap();
    let pool = frame::Pool::with_origin(p, Some(origin));
    pool.accept(true);
    let m = Meta {
        pts: raw,
        ..meta(1)
    };
    assert_eq!(
        pool.fill_timed(m, stamp, |out| p.copy(&sdk, stride, out)),
        Ok(true)
    );
    let picture = pool.take().unwrap();
    let mut converter = LiveConverter::new(p, s).unwrap();
    let converted = converter.convert(&picture).unwrap();
    assert_eq!(converted.bytes().len(), 12_441_600);
    for row in converted.bytes()[..p.width * p.height].chunks_exact(p.width) {
        assert!(row[..p.width / 2].iter().all(|v| *v == 16));
        assert!(row[p.width / 2..].iter().all(|v| *v == 235));
    }
    assert!(
        converted.bytes()[p.width * p.height..]
            .iter()
            .all(|v| *v == 128)
    );
    assert_eq!(converted.source_meta(), m);
    assert_eq!(converted.timing().source(), stamp.source());
    assert_eq!(
        converted.timing().local_bounds_ns(),
        stamp.local_bounds_ns()
    );
    assert!(converted.settings() == s);
    assert_eq!(converted.chroma_location(), ChromaLocation::Center);
    assert_eq!(
        converted.color(),
        crate::video_source::Color::Bt709Limited(crate::video_source::Transfer::Bt709)
    );
    let mut copy = LiveCopy::new(s).unwrap();
    copy.copy_from(&converted).unwrap();
    assert_eq!(copy.bytes().unwrap(), converted.bytes());
    assert_eq!(copy.info().unwrap().meta(), m);
    assert_eq!(copy.info().unwrap().timing().source(), stamp.source());
    assert_eq!(
        copy.info().unwrap().timing().local_bounds_ns(),
        stamp.local_bounds_ns()
    );
}
