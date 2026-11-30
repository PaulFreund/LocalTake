//! Synthetic owned planes and the existing rational clock fixture exercise the
//! real timed port. No SDK capture or room-clock qualification is simulated.
use super::*;
use crate::ios_screen::frames::{Chroma, Key, Orientation, Tag, VIDEO};
use crate::video_source::{Transfer, macos::original_tests::fact};
use std::{
    sync::atomic::AtomicUsize,
    time::{Duration, Instant},
};

const PLAN: Plan = Plan {
    width: 4,
    height: 4,
};
struct Owned {
    bytes: [u8; 24],
    locks: AtomicUsize,
    unlocks: AtomicUsize,
    known: bool,
    chroma: Chroma,
    on_unlock: Option<Arc<dyn Fn() + Send + Sync>>,
}
impl Owned {
    fn new(value: u8) -> Self {
        Self {
            bytes: [value; 24],
            locks: AtomicUsize::new(0),
            unlocks: AtomicUsize::new(0),
            known: true,
            chroma: Chroma::Center,
            on_unlock: None,
        }
    }
}
// SAFETY: Both planes are inside this owned packed 4x4 NV12 array, stable for
// the entire synchronous read; each plane's checked byte extent is available.
unsafe impl pixels::Pixel for Owned {
    fn info(&self) -> pixels::Info {
        pixels::Info {
            format: VIDEO,
            width: 4,
            height: 4,
            planes: 2,
            y_width: 4,
            y_height: 4,
            uv_width: 2,
            uv_height: 2,
            y_stride: 4,
            uv_stride: 4,
            bytes: 24,
        }
    }
    fn lock(&self) -> Result<()> {
        self.locks.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        self.unlocks.fetch_add(1, Ordering::AcqRel);
        if let Some(action) = &self.on_unlock {
            action();
        }
        Ok(())
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        unsafe { self.bytes.as_ptr().add(if index == 0 { 0 } else { 16 }) }
    }
    fn tag(&self, _: Key) -> Tag {
        if self.known { Tag::Bt709 } else { Tag::Unknown }
    }
    fn chroma(&self) -> Chroma {
        self.chroma
    }
}
fn meta(index: i64) -> Meta {
    Meta {
        pts: Time {
            value: index,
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
        orientation: Orientation::Exif(6),
    }
}
fn stamp(origin: Instant, local: u64, meta: Meta) -> Stamp {
    fact(origin, local, meta.pts, 100)
}
fn port() -> Arc<Port> {
    let port = Port::timed(PLAN).unwrap();
    port.bind_once().unwrap();
    port
}
#[test]
fn owned_pixels_keep_their_exact_sdk_stamp_and_order_through_drain() {
    let origin = Instant::now() - Duration::from_millis(50);
    let port = port();
    let source = port.source();
    let mut stamps = Vec::new();
    for index in 1..=3 {
        let meta = meta(index);
        let stamp = stamp(origin, index as u64 * 1_000_000, meta);
        let pixel = Owned::new(index as u8);
        assert_eq!(port.submit_timed(meta, &pixel, stamp, || Ok(())), Ok(true));
        assert_eq!(pixel.unlocks.load(Ordering::Acquire), 1);
        stamps.push(stamp);
    }
    port.stop();
    for index in 1..=3 {
        let frame = port.take().unwrap();
        assert!(source.contains(&frame));
        assert_eq!(frame.bytes(), &[index as u8; 24]);
        assert_eq!(frame.sdk_clock(), Some(stamps[index - 1]));
        assert_eq!(frame.sdk_clock().unwrap().source(), frame.meta().pts);
        assert_eq!(frame.sequence(), index as u64);
        assert_eq!(frame.color(), Color::Bt709Limited(Transfer::Bt709));
        assert_eq!(frame.chroma(), Chroma::Center);
        assert_eq!(frame.meta().orientation, Orientation::Exif(6));
        assert_eq!(port.completion(), Ok(false));
        drop(frame);
    }
    assert_eq!(port.completion(), Ok(true));
}
#[test]
fn missing_mismatched_or_wrong_mode_clock_never_locks_pixels() {
    let origin = Instant::now() - Duration::from_millis(50);
    let meta = meta(1);
    let pixel = Owned::new(4);
    let timed = port();
    assert_eq!(timed.submit(meta, &pixel), Err(Error::Time));
    let timed = port();
    assert_eq!(
        timed.submit_timed(
            meta,
            &pixel,
            stamp(origin, 1_000_000, super::timed_tests::meta(2)),
            || Ok(())
        ),
        Err(Error::Time)
    );
    let untimed = Port::new(PLAN).unwrap();
    assert_eq!(
        untimed.submit_timed(meta, &pixel, stamp(origin, 1_000_000, meta), || Ok(())),
        Err(Error::Time)
    );
    assert_eq!(pixel.locks.load(Ordering::Acquire), 0);
    assert_eq!(timed.bind_once(), Err(Error::Busy));
}
#[test]
fn backwards_local_clock_rejects_forward_pts_and_keeps_the_committed_prefix() {
    let origin = Instant::now() - Duration::from_millis(50);
    let port = port();
    let first = meta(1);
    let pixel = Owned::new(8);
    assert_eq!(
        port.submit_timed(first, &pixel, stamp(origin, 2_000_000, first), || Ok(())),
        Ok(true)
    );
    let next = meta(2);
    assert_eq!(
        port.submit_timed(next, &pixel, stamp(origin, 1_000_000, next), || Ok(())),
        Err(Error::Time)
    );
    assert_eq!(pixel.locks.load(Ordering::Acquire), 1);
    assert_eq!(port.take().unwrap().bytes(), &[8; 24]);
    assert_eq!(port.completion(), Err(Error::Time));
}
#[test]
fn unknown_orientation_color_or_chroma_cannot_publish_timed_pixels() {
    let origin = Instant::now() - Duration::from_millis(50);
    for missing in 0..3 {
        let port = port();
        let mut pixel = Owned::new(7);
        let mut meta = meta(1);
        match missing {
            0 => meta.orientation = Orientation::Unknown,
            1 => pixel.known = false,
            _ => pixel.chroma = Chroma::Unknown,
        }
        assert_eq!(
            port.submit_timed(meta, &pixel, stamp(origin, 1_000_000, meta), || Ok(())),
            Err(Error::Format)
        );
        assert!(port.take().is_none());
        assert_eq!(
            pixel.locks.load(Ordering::Acquire),
            usize::from(missing != 0)
        );
        assert_eq!(
            pixel.unlocks.load(Ordering::Acquire),
            usize::from(missing != 0)
        );
        assert_eq!(port.completion(), Err(Error::Format));
    }
}
#[test]
fn stop_during_unlock_publishes_the_admitted_timed_frame_and_waits_for_its_return() {
    let origin = Instant::now() - Duration::from_millis(50);
    let port = port();
    let mut pixel = Owned::new(9);
    let closing = port.clone();
    pixel.on_unlock = Some(Arc::new(move || closing.stop()));
    let meta = meta(1);
    let stamp = stamp(origin, 1_000_000, meta);
    assert_eq!(
        port.submit_timed(meta, &pixel, stamp, || {
            assert_eq!(pixel.unlocks.load(Ordering::Acquire), 1);
            Ok(())
        }),
        Ok(true)
    );
    let frame = port.take().unwrap();
    assert_eq!(frame.sdk_clock(), Some(stamp));
    assert_eq!(port.completion(), Ok(false));
    drop(frame);
    assert_eq!(port.completion(), Ok(true));
}
#[test]
fn consent_recheck_after_unlock_discards_unfinished_frame_but_preserves_prefix() {
    let origin = Instant::now() - Duration::from_millis(50);
    let port = port();
    let first = meta(1);
    assert_eq!(
        port.submit_timed(
            first,
            &Owned::new(3),
            stamp(origin, 1_000_000, first),
            || Ok(())
        ),
        Ok(true)
    );
    let revoked = Arc::new(AtomicBool::new(false));
    let change = revoked.clone();
    let mut pixel = Owned::new(4);
    pixel.on_unlock = Some(Arc::new(move || change.store(true, Ordering::Release)));
    let next = meta(2);
    assert_eq!(
        port.submit_timed(next, &pixel, stamp(origin, 2_000_000, next), || {
            assert_eq!(pixel.unlocks.load(Ordering::Acquire), 1);
            if revoked.load(Ordering::Acquire) {
                Err(Error::Interrupted)
            } else {
                Ok(())
            }
        }),
        Err(Error::Interrupted)
    );
    let frame = port.take().unwrap();
    assert_eq!(frame.bytes(), &[3; 24]);
    assert_eq!(frame.sequence(), 1);
    drop(frame);
    assert!(port.take().is_none());
    assert_eq!(port.completion(), Err(Error::Interrupted));
}
#[test]
fn three_buffers_include_consumer_borrows_and_pressure_never_reuses_a_stamp() {
    let origin = Instant::now() - Duration::from_millis(50);
    let port = port();
    let first = meta(1);
    let first_stamp = stamp(origin, 1_000_000, first);
    port.submit_timed(first, &Owned::new(1), first_stamp, || Ok(()))
        .unwrap();
    let held = port.take().unwrap();
    for index in 2..=3 {
        let meta = meta(index);
        port.submit_timed(
            meta,
            &Owned::new(index as u8),
            stamp(origin, index as u64 * 1_000_000, meta),
            || Ok(()),
        )
        .unwrap();
    }
    let fourth = meta(4);
    let pixel = Owned::new(4);
    assert_eq!(
        port.submit_timed(fourth, &pixel, stamp(origin, 4_000_000, fourth), || Ok(())),
        Err(Error::Loss)
    );
    assert_eq!(pixel.locks.load(Ordering::Acquire), 0);
    assert_eq!(held.sdk_clock(), Some(first_stamp));
    assert_eq!(held.bytes(), &[1; 24]);
    for index in 2..=3 {
        let frame = port.take().unwrap();
        assert_eq!(frame.sequence(), index);
        assert_eq!(frame.bytes(), &[index as u8; 24]);
    }
    assert_eq!(port.completion(), Ok(false));
    drop(held);
    assert_eq!(port.completion(), Err(Error::Loss));
}
