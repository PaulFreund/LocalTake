//! Owned synthetic planes exercise the real ordered port and packed copy loop.
//! No ReplayKit callback admission, SDK retirement, codec or recorder is faked
//! into these assertions. Those integrations remain separate work.
use super::*;
use crate::{
    ios_screen::frames::{Chroma, FULL, Key, Orientation, Tag, VIDEO},
    video_source::Transfer,
};
use pixels::{Info, Pixel};
use std::{
    collections::BTreeSet,
    sync::{atomic::AtomicUsize, mpsc},
    time::{Duration, Instant},
};

const PLAN: Plan = Plan {
    width: 4,
    height: 4,
};
struct Synthetic {
    bytes: [u8; 36],
    format: u32,
    tags: bool,
    chroma: Chroma,
    locks: AtomicUsize,
    unlocks: AtomicUsize,
    lock_error: i32,
    unlock_error: i32,
    null_uv: bool,
    panic_tag: bool,
    gate: Option<(mpsc::SyncSender<()>, Mutex<mpsc::Receiver<()>>)>,
}
impl Synthetic {
    fn new(value: u8) -> Self {
        Self {
            bytes: [value; 36],
            format: VIDEO,
            tags: true,
            chroma: Chroma::Center,
            locks: AtomicUsize::new(0),
            unlocks: AtomicUsize::new(0),
            lock_error: 0,
            unlock_error: 0,
            null_uv: false,
            panic_tag: false,
            gate: None,
        }
    }
}
// SAFETY: Each non-null plane refers to this owned array; four Y rows and two
// UV rows have stride six and width four. Borrowing lasts through unlock.
unsafe impl Pixel for Synthetic {
    fn info(&self) -> Info {
        Info {
            format: self.format,
            width: 4,
            height: 4,
            planes: 2,
            y_width: 4,
            y_height: 4,
            uv_width: 2,
            uv_height: 2,
            y_stride: 6,
            uv_stride: 6,
            bytes: 36,
        }
    }
    fn lock(&self) -> Result<()> {
        self.locks.fetch_add(1, Ordering::AcqRel);
        if self.lock_error == 0 {
            Ok(())
        } else {
            Err(Error::PixelStatus(self.lock_error))
        }
    }
    fn unlock(&self) -> Result<()> {
        self.unlocks.fetch_add(1, Ordering::AcqRel);
        if let Some((entered, resume)) = &self.gate {
            entered.send(()).unwrap();
            resume
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
        }
        if self.unlock_error == 0 {
            Ok(())
        } else {
            Err(Error::PixelStatus(self.unlock_error))
        }
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        if index == 0 {
            self.bytes.as_ptr()
        } else if self.null_uv {
            std::ptr::null()
        } else {
            unsafe { self.bytes.as_ptr().add(24) }
        }
    }
    fn tag(&self, key: Key) -> Tag {
        assert!(!self.panic_tag, "synthetic tag panic");
        if !self.tags {
            return Tag::Unknown;
        }
        match key {
            Key::Primaries | Key::Matrix => Tag::Bt709,
            Key::Transfer => Tag::Srgb,
        }
    }
    fn chroma(&self) -> Chroma {
        self.chroma
    }
}
fn time(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
fn meta(index: i64, received: Instant) -> Meta {
    Meta {
        pts: time(90_000 + index * 3_003, 90_000),
        duration: time(1_001, 30_000),
        received,
        orientation: Orientation::Exif(6),
    }
}
fn assert_time(actual: Time, expected: Time) {
    assert_eq!(
        (actual.value, actual.scale, actual.flags, actual.epoch),
        (
            expected.value,
            expected.scale,
            expected.flags,
            expected.epoch
        )
    );
}
fn assert_frame(frame: &Frame, expected: Meta, value: u8, sequence: u64) {
    assert_eq!(frame.plan(), PLAN);
    assert_eq!(frame.bytes(), &[value; 24]);
    assert_time(frame.meta().pts, expected.pts);
    assert_time(frame.meta().duration, expected.duration);
    assert_eq!(frame.meta().received, expected.received);
    assert_eq!(frame.meta().orientation, expected.orientation);
    assert_eq!(frame.sequence(), sequence);
}
fn held_copy(
    port: Arc<Port>,
    at: Meta,
    value: u8,
) -> (
    std::thread::JoinHandle<(Result<bool>, Synthetic)>,
    mpsc::Receiver<()>,
    mpsc::SyncSender<()>,
) {
    let (entered, wait) = mpsc::sync_channel(1);
    let (resume, proceed) = mpsc::sync_channel(1);
    let thread = std::thread::spawn(move || {
        let mut pixel = Synthetic::new(value);
        pixel.gate = Some((entered, Mutex::new(proceed)));
        (port.submit(at, &pixel), pixel)
    });
    (thread, wait, resume)
}

#[test]
fn fifo_preserves_rational_pts_duration_orientation_color_chroma_and_dense_arrivals() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    let mut expected = Vec::new();
    for i in 0..3 {
        // Identical callback arrival instants deliberately bypass any live FPS
        // interpretation. Raw duration and orientation may change per sample.
        let mut at = meta(i, now);
        at.orientation = [
            Orientation::Exif(1),
            Orientation::Exif(8),
            Orientation::Unknown,
        ][i as usize];
        if i == 2 {
            at.duration = Time {
                value: -19,
                scale: 0,
                flags: 0,
                epoch: 7,
            };
        }
        let mut pixel = Synthetic::new(20 + i as u8);
        if i == 1 {
            pixel.format = FULL;
        }
        if i == 2 {
            pixel.tags = false;
            pixel.chroma = Chroma::Unknown;
        }
        assert_eq!(port.submit(at, &pixel), Ok(true));
        assert_eq!(pixel.locks.load(Ordering::Acquire), 1);
        assert_eq!(pixel.unlocks.load(Ordering::Acquire), 1);
        expected.push(at);
    }
    port.stop();
    assert_eq!(port.completion(), Ok(false));
    for (i, at) in expected.into_iter().enumerate() {
        let frame = port.take().unwrap();
        assert_frame(&frame, at, 20 + i as u8, i as u64 + 1);
        assert_eq!(
            frame.color(),
            [
                Color::Bt709Limited(Transfer::Srgb),
                Color::Bt709Full(Transfer::Srgb),
                Color::Unknown
            ][i]
        );
        assert_eq!(
            frame.chroma(),
            if i == 2 {
                Chroma::Unknown
            } else {
                Chroma::Center
            }
        );
        assert_eq!(
            frame.relative_pts_ns(),
            [(0, 0), (33_366_666, 33_366_667), (66_733_333, 66_733_334)][i]
        );
        assert_eq!(
            port.completion(),
            Ok(false),
            "borrowed prefix is still owned"
        );
    }
    assert!(port.take().is_none());
    assert_eq!(port.completion(), Ok(true));
    assert_eq!(port.failure(), None);
}

#[test]
fn exactly_three_allocations_recycle_without_growth_over_successive_batches() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    let mut pointers = BTreeSet::new();
    for batch in 0..20 {
        for offset in 0..3 {
            let i = batch * 3 + offset;
            assert_eq!(
                port.submit(meta(i, now), &Synthetic::new(i as u8)),
                Ok(true)
            );
        }
        let frames: Vec<_> = (0..3).map(|_| port.take().unwrap()).collect();
        for (offset, frame) in frames.iter().enumerate() {
            pointers.insert(frame.bytes().as_ptr() as usize);
            assert_eq!(frame.sequence(), (batch * 3 + offset as i64 + 1) as u64);
            assert_eq!(frame.bytes(), &[((batch * 3) + offset as i64) as u8; 24]);
        }
        assert_eq!(pointers.len(), 3);
        assert_eq!(port.lock().free.len(), 0);
        drop(frames);
        assert_eq!(port.lock().free.len(), 3);
    }
    port.stop();
    assert_eq!(port.completion(), Ok(true));
}

#[test]
fn unread_fifo_overflow_is_terminal_and_preserves_the_exact_completed_prefix() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    for i in 0..3 {
        assert_eq!(
            port.submit(meta(i, now), &Synthetic::new(i as u8)),
            Ok(true)
        );
    }
    let rejected = Synthetic::new(99);
    assert_eq!(port.submit(meta(3, now), &rejected), Err(Error::Loss));
    assert_eq!(rejected.locks.load(Ordering::Acquire), 0);
    assert_eq!(port.failure(), Some(Error::Loss));
    port.stop();
    for i in 0..3 {
        assert_frame(&port.take().unwrap(), meta(i, now), i as u8, i as u64 + 1);
    }
    assert_eq!(port.completion(), Err(Error::Loss));
    assert_eq!(port.submit(meta(4, now), &rejected), Ok(false));
    assert!(port.take().is_none());
    assert_eq!(port.completion(), Err(Error::Loss));
}

#[test]
fn held_readers_count_against_the_same_bound_and_remain_readable_after_failure() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    let mut held = Vec::new();
    for i in 0..3 {
        assert_eq!(
            port.submit(meta(i, now), &Synthetic::new(40 + i as u8)),
            Ok(true)
        );
        held.push(port.take().unwrap());
    }
    assert_eq!(
        port.submit(meta(3, now), &Synthetic::new(99)),
        Err(Error::Loss)
    );
    port.interrupt();
    assert_eq!(port.completion(), Ok(false));
    for (i, frame) in held.iter().enumerate() {
        assert_frame(frame, meta(i as i64, now), 40 + i as u8, i as u64 + 1);
    }
    drop(held);
    assert_eq!(port.completion(), Err(Error::Loss));
    let fresh = Port::new(PLAN).unwrap();
    assert_eq!(fresh.submit(meta(0, now), &Synthetic::new(7)), Ok(true));
    port.stop();
    assert_eq!(fresh.take().unwrap().bytes(), &[7; 24]);
    fresh.stop();
    assert_eq!(fresh.completion(), Ok(true));
}

#[test]
fn contended_queue_latches_loss_without_waiting_for_its_mutex_or_reading_pixels() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    assert_eq!(port.submit(meta(0, now), &Synthetic::new(1)), Ok(true));
    let lock = port.lock();
    let rejected = Synthetic::new(2);
    assert_eq!(port.submit(meta(1, now), &rejected), Err(Error::Loss));
    assert_eq!(rejected.locks.load(Ordering::Acquire), 0);
    port.stop();
    drop(lock);
    assert_eq!(port.failure(), Some(Error::Loss));
    assert_frame(&port.take().unwrap(), meta(0, now), 1, 1);
    assert_eq!(port.completion(), Err(Error::Loss));
}

#[test]
fn concurrent_copy_loss_preserves_the_already_admitted_copy_and_waits_for_its_return() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    let (thread, entered, resume) = held_copy(port.clone(), meta(0, now), 11);
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        port.submit(meta(1, now), &Synthetic::new(99)),
        Err(Error::Loss)
    );
    assert_eq!(port.failure(), Some(Error::Loss));
    assert_eq!(port.completion(), Ok(false));
    port.stop();
    resume.send(()).unwrap();
    let (result, pixel) = thread.join().unwrap();
    assert_eq!(result, Ok(true));
    assert_eq!(pixel.unlocks.load(Ordering::Acquire), 1);
    assert_frame(&port.take().unwrap(), meta(0, now), 11, 1);
    assert_eq!(port.completion(), Err(Error::Loss));
}

#[test]
fn orderly_stop_waits_for_inflight_copy_queue_and_borrowed_reader() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    let (thread, entered, resume) = held_copy(port.clone(), meta(0, now), 12);
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    port.stop();
    assert_eq!(port.completion(), Ok(false));
    assert_eq!(port.submit(meta(1, now), &Synthetic::new(99)), Ok(false));
    resume.send(()).unwrap();
    assert_eq!(thread.join().unwrap().0, Ok(true));
    assert_eq!(port.completion(), Ok(false));
    let frame = port.take().unwrap();
    assert_frame(&frame, meta(0, now), 12, 1);
    assert_eq!(port.completion(), Ok(false));
    drop(frame);
    assert_eq!(port.completion(), Ok(true));
    assert_eq!(port.failure(), None);
}

#[test]
fn interruption_keeps_completed_prefix_but_rejects_the_unfinished_copy_without_rearming() {
    let port = Port::new(PLAN).unwrap();
    let now = Instant::now();
    assert_eq!(port.submit(meta(0, now), &Synthetic::new(13)), Ok(true));
    let (thread, entered, resume) = held_copy(port.clone(), meta(1, now), 14);
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    port.interrupt();
    assert_eq!(port.failure(), Some(Error::Interrupted));
    let frame = port.take().unwrap();
    assert_frame(&frame, meta(0, now), 13, 1);
    drop(frame);
    assert_eq!(port.completion(), Ok(false));
    resume.send(()).unwrap();
    assert_eq!(thread.join().unwrap().0, Err(Error::Interrupted));
    assert!(port.take().is_none());
    assert_eq!(port.completion(), Err(Error::Interrupted));
    assert_eq!(port.submit(meta(2, now), &Synthetic::new(99)), Ok(false));
}

#[test]
fn invalid_nonincreasing_or_unbounded_time_fails_without_touching_the_accepted_prefix() {
    let now = Instant::now();
    let first = meta(0, now);
    let mut invalid = vec![first, meta(-1, now)];
    let mut at = meta(1, now);
    at.pts.flags = 3;
    invalid.push(at);
    let mut at = meta(1, now);
    at.pts.epoch = 1;
    invalid.push(at);
    let mut at = meta(1, now);
    at.pts.scale = 0;
    invalid.push(at);
    let mut at = meta(1, now);
    at.duration.flags = 2;
    invalid.push(at);
    let mut at = meta(1, now);
    at.duration.value = -1;
    invalid.push(at);
    let mut at = meta(1, now - Duration::from_nanos(1));
    at.pts = time(2, 1);
    invalid.push(at);
    let mut at = meta(1, now);
    at.pts = time(i64::MAX, 1);
    invalid.push(at);
    let mut at = meta(1, now);
    at.pts = time(1, 1);
    invalid.push(at); // equal rational, different scale
    for at in invalid {
        let port = Port::new(PLAN).unwrap();
        assert_eq!(port.submit(first, &Synthetic::new(15)), Ok(true));
        let rejected = Synthetic::new(99);
        assert_eq!(port.submit(at, &rejected), Err(Error::Time));
        assert_eq!(rejected.locks.load(Ordering::Acquire), 0);
        assert_eq!(port.failure(), Some(Error::Time));
        assert_frame(&port.take().unwrap(), first, 15, 1);
        assert_eq!(port.completion(), Err(Error::Time));
    }
}

#[test]
fn copy_errors_and_panics_release_the_reservation_unlock_once_and_fail_the_port() {
    let now = Instant::now();
    for case in 0..4 {
        let port = Port::new(PLAN).unwrap();
        assert_eq!(port.submit(meta(0, now), &Synthetic::new(16)), Ok(true));
        let mut pixel = Synthetic::new(99);
        let error = match case {
            0 => {
                pixel.lock_error = -31;
                Error::PixelStatus(-31)
            }
            1 => {
                pixel.unlock_error = -32;
                Error::PixelStatus(-32)
            }
            2 => {
                pixel.null_uv = true;
                Error::Format
            }
            _ => {
                pixel.panic_tag = true;
                Error::State
            }
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            port.submit(meta(1, now), &pixel)
        }));
        if case == 3 {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap(), Err(error));
        }
        assert_eq!(pixel.locks.load(Ordering::Acquire), 1);
        assert_eq!(
            pixel.unlocks.load(Ordering::Acquire),
            usize::from(case != 0)
        );
        assert_eq!(port.failure(), Some(error));
        assert!(!port.lock().writing);
        assert_frame(&port.take().unwrap(), meta(0, now), 16, 1);
        assert_eq!(port.completion(), Err(error));
        assert_eq!(port.lock().free.len(), 3);
    }
}
