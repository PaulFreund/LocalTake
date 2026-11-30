//! Owned synthetic BGRA rows through the actual bounded copy/port. No SDK
//! capture or shared recording-clock qualification is claimed by these cases.
use super::*;
use crate::ios_screen::frames::{Chroma, Meta, Orientation, Time, ordered::Port};
use crate::video_source::{Color, macos::original_tests::fact};
use std::{
    cell::Cell,
    sync::Arc,
    time::{Duration, Instant},
};
pub(in crate::ios_screen) const PLAN: Plan = Plan {
    width: 16,
    height: 32,
};
pub(in crate::ios_screen) struct Owned {
    pub bytes: Vec<u8>,
    pub info: Info,
    pub known: bool,
    pub locks: Cell<usize>,
    pub unlocks: Cell<usize>,
    pub lock_error: bool,
    pub unlock_error: bool,
    pub null: bool,
    pub on_unlock: Option<Box<dyn Fn()>>,
}
impl Owned {
    pub(in crate::ios_screen) fn new() -> Self {
        let stride = PLAN.width * 4 + 8;
        let mut bytes = vec![0; stride * PLAN.height];
        let colors = [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 255, 255],
            [255, 0, 0, 255],
        ];
        for y in 0..PLAN.height {
            for x in 0..PLAN.width {
                let quadrant = usize::from(x >= 8) + 2 * usize::from(y >= 16);
                bytes[y * stride + x * 4..y * stride + x * 4 + 4]
                    .copy_from_slice(&colors[quadrant]);
            }
        }
        let info = Info {
            format: FORMAT,
            width: 16,
            height: 32,
            planes: 0,
            stride,
            bytes: bytes.len(),
        };
        Self {
            bytes,
            info,
            known: true,
            locks: Cell::new(0),
            unlocks: Cell::new(0),
            lock_error: false,
            unlock_error: false,
            null: false,
            on_unlock: None,
        }
    }
}
// SAFETY: Owned immutable rows outlive the synchronous successful lock. Invalid
// extents in rejection cases must be refused before any base-pointer access.
unsafe impl Pixel for Owned {
    fn info(&self) -> Info {
        self.info
    }
    fn srgb(&self) -> bool {
        self.known
    }
    fn lock(&self) -> Result<()> {
        self.locks.set(self.locks.get() + 1);
        if self.lock_error {
            Err(Error::PixelStatus(-3))
        } else {
            Ok(())
        }
    }
    fn unlock(&self) -> Result<()> {
        self.unlocks.set(self.unlocks.get() + 1);
        if let Some(action) = &self.on_unlock {
            action();
        }
        if self.unlock_error {
            Err(Error::PixelStatus(-4))
        } else {
            Ok(())
        }
    }
    unsafe fn base(&self) -> *const u8 {
        if self.null {
            std::ptr::null()
        } else {
            self.bytes.as_ptr()
        }
    }
}
pub(in crate::ios_screen) fn meta(n: i64, exif: u8) -> Meta {
    Meta {
        pts: Time {
            value: n,
            scale: 30,
            flags: 1,
            epoch: 0,
        },
        duration: Time {
            value: 1,
            scale: 30,
            flags: 1,
            epoch: 0,
        },
        received: Instant::now(),
        orientation: Orientation::Exif(exif),
    }
}
pub(in crate::ios_screen) fn submit(port: &Arc<Port>, pixel: &Owned, meta: Meta) -> Result<bool> {
    let stamp = fact(
        meta.received - Duration::from_millis(50),
        1_000_000 + meta.pts.value as u64 * 1_000_000,
        meta.pts,
        100,
    );
    port.submit_timed_bgra(meta, pixel, stamp, || Ok(()))
}
#[test]
fn padding_never_becomes_pixels_and_exact_stamp_survives_owned_drain() {
    let port = Port::timed_bgra(PLAN).unwrap();
    port.bind_once().unwrap();
    let pixel = Owned::new();
    let meta = meta(1, 6);
    let stamp = fact(
        meta.received - Duration::from_millis(50),
        1_000_000,
        meta.pts,
        100,
    );
    assert_eq!(
        port.submit_timed_bgra(meta, &pixel, stamp, || Ok(())),
        Ok(true)
    );
    assert_eq!((pixel.locks.get(), pixel.unlocks.get()), (1, 1));
    port.stop();
    let frame = port.take().unwrap();
    assert_eq!(frame.storage(), Storage::BgraSrgb);
    assert_eq!(frame.color(), Color::Unknown);
    assert_eq!(frame.chroma(), Chroma::Unknown);
    assert_eq!(frame.sdk_clock(), Some(stamp));
    assert_eq!(frame.meta().pts, meta.pts);
    assert_eq!(frame.meta().orientation, meta.orientation);
    assert_eq!(frame.bytes().len(), 2048);
    for y in 0..32 {
        assert_eq!(
            &frame.bytes()[y * 64..(y + 1) * 64],
            &pixel.bytes[y * 72..y * 72 + 64]
        );
    }
    assert_eq!(port.completion(), Ok(false));
    drop(frame);
    assert_eq!(port.completion(), Ok(true));
}
#[test]
fn malformed_geometry_format_profile_and_extent_never_lock_or_publish() {
    for case in 0..10 {
        let mut p = Owned::new();
        match case {
            0 => p.info.format = super::super::VIDEO,
            1 => p.info.width = 18,
            2 => p.info.height = 34,
            3 => p.info.planes = 1,
            4 => p.info.stride = 63,
            5 => p.info.stride = 65537,
            6 => p.info.bytes = 100,
            7 => p.info.bytes = 64 * 1024 * 1024 + 1,
            8 => p.known = false,
            _ => p.info.stride = usize::MAX,
        }
        let port = Port::timed_bgra(PLAN).unwrap();
        assert_eq!(submit(&port, &p, meta(1, 1)), Err(Error::Format));
        assert_eq!((p.locks.get(), p.unlocks.get()), (0, 0));
        assert!(port.take().is_none());
        assert_eq!(port.completion(), Err(Error::Format));
    }
}
#[test]
fn failed_locks_null_alpha_and_unlock_errors_leave_no_published_frame() {
    for case in 0..4 {
        let mut p = Owned::new();
        match case {
            0 => p.lock_error = true,
            1 => p.null = true,
            2 => p.bytes[31 * 72 + 15 * 4 + 3] = 254,
            _ => p.unlock_error = true,
        }
        let port = Port::timed_bgra(PLAN).unwrap();
        assert!(submit(&port, &p, meta(1, 1)).is_err());
        assert_eq!(p.locks.get(), 1);
        assert_eq!(p.unlocks.get(), usize::from(case != 0));
        assert!(port.take().is_none());
        assert!(port.completion().is_err());
    }
}
#[test]
fn three_raw_buffers_bound_loss_and_keep_the_completed_prefix() {
    let port = Port::timed_bgra(PLAN).unwrap();
    let p = Owned::new();
    for n in 1..=3 {
        assert_eq!(submit(&port, &p, meta(n, 1)), Ok(true));
    }
    assert_eq!(submit(&port, &p, meta(4, 1)), Err(Error::Loss));
    assert_eq!(p.locks.get(), 3);
    for n in 1..=3 {
        let frame = port.take().unwrap();
        assert_eq!(frame.sequence(), n);
        assert_eq!(frame.bytes().len(), 2048);
        drop(frame);
    }
    assert_eq!(port.completion(), Err(Error::Loss));
}
#[test]
fn stop_and_interruption_after_unlock_preserve_distinct_prefix_rules() {
    for abort in [false, true] {
        let port = Port::timed_bgra(PLAN).unwrap();
        let mut p = Owned::new();
        assert_eq!(submit(&port, &p, meta(1, 1)), Ok(true));
        let close = port.clone();
        p.on_unlock = Some(Box::new(move || {
            if abort {
                close.interrupt()
            } else {
                close.stop()
            }
        }));
        let result = submit(&port, &p, meta(2, 1));
        assert_eq!(p.unlocks.get(), 2);
        assert_eq!(
            result,
            if abort {
                Err(Error::Interrupted)
            } else {
                Ok(true)
            }
        );
        drop(port.take().unwrap());
        if abort {
            assert!(port.take().is_none());
            assert_eq!(port.completion(), Err(Error::Interrupted));
        } else {
            drop(port.take().unwrap());
            assert_eq!(port.completion(), Ok(true));
        }
    }
    let port = Port::timed_bgra(PLAN).unwrap();
    let p = Owned::new();
    let m = meta(1, 1);
    let stamp = fact(
        m.received - Duration::from_millis(50),
        1_000_000,
        m.pts,
        100,
    );
    assert_eq!(
        port.submit_timed_bgra(m, &p, stamp, || {
            assert_eq!(p.unlocks.get(), 1);
            Err(Error::Interrupted)
        }),
        Err(Error::Interrupted)
    );
    assert!(port.take().is_none());
}
#[test]
fn wrong_port_stamp_or_orientation_fails_before_pixel_access() {
    for case in 0..3 {
        let port = if case == 0 {
            Port::timed(PLAN)
        } else {
            Port::timed_bgra(PLAN)
        }
        .unwrap();
        let p = Owned::new();
        let mut m = meta(1, 1);
        let stamp = fact(
            m.received - Duration::from_millis(50),
            1_000_000,
            meta(if case == 1 { 2 } else { 1 }, 1).pts,
            100,
        );
        if case == 2 {
            m.orientation = Orientation::Unknown;
        }
        assert_eq!(
            port.submit_timed_bgra(m, &p, stamp, || Ok(())),
            Err(if case == 1 {
                Error::Time
            } else {
                Error::Format
            })
        );
        assert_eq!((p.locks.get(), p.unlocks.get()), (0, 0));
        assert!(port.take().is_none());
    }
}
#[test]
fn portrait_and_landscape_limits_have_checked_fixed_storage_sizes() {
    for plan in [
        Plan {
            width: 3840,
            height: 2160,
        },
        Plan {
            width: 2160,
            height: 3840,
        },
    ] {
        assert_eq!(Storage::BgraSrgb.bytes(plan), Ok(33_177_600));
        assert_eq!(Storage::Nv12.bytes(plan), Ok(12_441_600));
    }
    for plan in [
        Plan {
            width: 2,
            height: 16,
        },
        Plan {
            width: 16,
            height: 15,
        },
        Plan {
            width: 3842,
            height: 2160,
        },
        Plan {
            width: usize::MAX,
            height: usize::MAX,
        },
    ] {
        assert_eq!(Storage::BgraSrgb.bytes(plan), Err(Error::Format));
    }
}
