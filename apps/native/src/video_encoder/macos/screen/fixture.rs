//! Test-only bridge declared under macos_screen::stream. It passes a real
//! converter borrow, with no unchecked production LiveFrame constructor.
use super::{
    Color, LiveConverter, LiveFrame, Meta, Plan, Time,
    clock::{self, Observation, Relation},
    frame::Pool,
};
use crate::video_encoder::Settings;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn time(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
pub(crate) fn converted<T>(settings: Settings, f: impl FnOnce(&LiveFrame<'_>) -> T) -> T {
    let plan = Plan {
        width: settings.width as usize,
        height: settings.height as usize,
        fps: settings.rate_num,
        cursor: false,
    };
    let pool = Pool::new(plan);
    pool.accept(true);
    let origin = Instant::now();
    let stamp = clock::project(
        origin,
        time(600, 30),
        Observation {
            status: 0,
            before: origin + Duration::from_secs(2),
            host: time(100, 1),
            after: origin + Duration::from_secs(2) + Duration::from_nanos(100),
            relation: Relation {
                rate: 1.0,
                source_anchor: time(20, 1),
                host_anchor: time(100, 1),
            },
            checked: origin + Duration::from_secs(3),
        },
    )
    .unwrap();
    let meta = Meta {
        pts: stamp.source(),
        duration: Time {
            value: -9,
            scale: 0,
            flags: 16,
            epoch: 8,
        },
        display_time: Some(9_007_199_254_740_993),
        color: Color::Srgb,
    };
    assert!(
        pool.fill_timed(meta, stamp, |bytes| {
            for (i, p) in bytes.chunks_exact_mut(4).enumerate() {
                p.copy_from_slice(&[
                    (i % 256) as u8,
                    ((i * 3) % 256) as u8,
                    ((i * 7) % 256) as u8,
                    255,
                ]);
            }
            Ok(())
        })
        .unwrap()
    );
    let source = pool.take().unwrap();
    let mut converter = LiveConverter::new(plan, settings).unwrap();
    f(&converter.convert(&source).unwrap())
}

/// Test-only series on one exact source allocation and an explicitly shared
/// monotonic origin. Each closure receives the real converter's borrowed view.
pub(crate) struct Series {
    pool: Arc<Pool>,
    converter: LiveConverter,
    origin: Instant,
}
impl Series {
    pub(crate) fn new(settings: Settings, origin: Instant) -> Self {
        let plan = Plan {
            width: settings.width as usize,
            height: settings.height as usize,
            fps: settings.rate_num,
            cursor: false,
        };
        let pool = Pool::new(plan);
        pool.accept(true);
        Self {
            pool,
            converter: LiveConverter::new(plan, settings).unwrap(),
            origin,
        }
    }
    pub(crate) fn frame<T>(
        &mut self,
        at_us: u64,
        value: u8,
        f: impl FnOnce(&LiveFrame<'_>) -> T,
    ) -> T {
        let at = self.origin + Duration::from_micros(at_us);
        let stamp = clock::project(
            self.origin,
            time(at_us as i64, 1_000_000),
            Observation {
                status: 0,
                before: at,
                host: time((100_000_000 + at_us) as i64, 1_000_000),
                after: at + Duration::from_nanos(100),
                relation: Relation {
                    rate: 1.0,
                    source_anchor: time(0, 1),
                    host_anchor: time(100, 1),
                },
                checked: at + Duration::from_nanos(100),
            },
        )
        .unwrap();
        let meta = Meta {
            pts: stamp.source(),
            duration: Time {
                value: -9,
                scale: 0,
                flags: 16,
                epoch: 8,
            },
            display_time: Some(9_007_199_254_740_993),
            color: Color::Srgb,
        };
        assert!(
            self.pool
                .fill_timed(meta, stamp, |bytes| {
                    for pixel in bytes.chunks_exact_mut(4) {
                        pixel.copy_from_slice(&[value, value / 2, value.wrapping_mul(3), 255]);
                    }
                    Ok(())
                })
                .unwrap()
        );
        let frame = self.pool.take().unwrap();
        f(&self.converter.convert(&frame).unwrap())
    }
}
