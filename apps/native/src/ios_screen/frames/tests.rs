//! Production owner, gate, bounded pool and copy loop with owned synthetic
//! planes. Native CF/ReplayKit declarations remain a separate Apple SDK check.
use super::*;
use crate::ios_screen::{Backend, Callbacks, Consent, Owner};
use crate::video_source::Transfer;
use localtake_native_core::Lifecycle;
use pixels::{Info, Pixel};
use std::{
    collections::BTreeSet,
    sync::{Condvar, atomic::AtomicBool},
    time::Duration,
};

const PLAN: Plan = Plan {
    width: 4,
    height: 4,
};
struct Fake(Arc<Mutex<Option<Callbacks>>>);
impl Backend for Fake {
    fn start(&mut self, callbacks: Callbacks) -> Result<()> {
        *self.0.lock().unwrap() = Some(callbacks);
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, callbacks: Callbacks) {
        callbacks.stopped(Ok(()));
    }
}
struct Running {
    owner: Owner<Fake>,
    callback: Callbacks,
    frames: Frames,
    lifecycle: Lifecycle,
}
impl Running {
    fn new() -> Self {
        let lifecycle = Lifecycle::default();
        let slot = Arc::new(Mutex::new(None));
        let mut owner = Owner::start(
            Consent::app_screen(lifecycle.clone()).unwrap(),
            Arc::new(AtomicBool::new(false)),
            Fake(slot.clone()),
            Arc::new(|| {}),
        )
        .unwrap();
        let callback = slot.lock().unwrap().as_ref().unwrap().clone();
        callback.started(Ok(()));
        assert_eq!(owner.poll(), Phase::Running);
        let frames = Frames::bind(Pool::new(PLAN).unwrap(), owner.shared.clone());
        Self {
            owner,
            callback,
            frames,
            lifecycle,
        }
    }
    fn submit(&self, meta: Meta, pixel: &Synthetic) -> Result<bool> {
        let mut result = Ok(false);
        let accepted = self.callback.sample(0, false, || {
            result = self
                .frames
                .pool
                .submit(meta, pixel, || self.owner.shared.active());
            result.map(|_| ())
        });
        result.map(|copied| copied && accepted)
    }
    fn take(&self) -> Frame {
        self.frames.latest().unwrap().unwrap()
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        self.frames.pool.close();
        self.owner.shared.close(None);
        assert!(matches!(self.owner.poll(), Phase::Ended(_)));
    }
}
type Block = Arc<(Mutex<(bool, bool)>, Condvar)>;
struct Synthetic {
    info: Info,
    y: Vec<u8>,
    uv: Vec<u8>,
    tags: [Tag; 3],
    calls: Mutex<Vec<&'static str>>,
    lock_error: i32,
    unlock_error: i32,
    null: Option<usize>,
    panic_tag: bool,
    block_unlock: Option<Block>,
}
impl Synthetic {
    fn new() -> Self {
        let mut y = vec![239; 32];
        let mut uv = vec![238; 20];
        for row in 0..4 {
            for x in 0..4 {
                y[row * 8 + x] = (16 + row * 4 + x) as u8;
            }
        }
        for row in 0..2 {
            for x in 0..4 {
                uv[row * 10 + x] = (96 + row * 4 + x) as u8;
            }
        }
        Self {
            info: Info {
                format: VIDEO,
                width: 4,
                height: 4,
                planes: 2,
                y_width: 4,
                y_height: 4,
                uv_width: 2,
                uv_height: 2,
                y_stride: 8,
                uv_stride: 10,
                bytes: 52,
            },
            y,
            uv,
            tags: [Tag::Bt709, Tag::Srgb, Tag::Bt709],
            calls: Default::default(),
            lock_error: 0,
            unlock_error: 0,
            null: None,
            panic_tag: false,
            block_unlock: None,
        }
    }
    fn call(&self, name: &'static str) {
        self.calls.lock().unwrap().push(name);
    }
    fn count(&self, name: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|&&n| n == name)
            .count()
    }
}
// SAFETY: The synthetic vectors own all non-null plane extents used in a
// successful copy. Invalid-metadata cases must return before requesting planes.
unsafe impl Pixel for Synthetic {
    fn info(&self) -> Info {
        self.call("info");
        self.info
    }
    fn lock(&self) -> Result<()> {
        self.call("lock");
        if self.lock_error == 0 {
            Ok(())
        } else {
            Err(Error::PixelStatus(self.lock_error))
        }
    }
    fn unlock(&self) -> Result<()> {
        self.call("unlock");
        if let Some(gate) = &self.block_unlock {
            let (lock, changed) = &**gate;
            let mut state = lock.lock().unwrap();
            state.0 = true;
            changed.notify_all();
            let (state, wait) = changed
                .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
                .unwrap();
            assert!(
                !wait.timed_out() && state.1,
                "synthetic SDK unlock gate deadline"
            );
        }
        if self.unlock_error == 0 {
            Ok(())
        } else {
            Err(Error::PixelStatus(self.unlock_error))
        }
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        self.call(if index == 0 { "y" } else { "uv" });
        if self.null == Some(index) {
            return std::ptr::null();
        }
        if index == 0 {
            self.y.as_ptr()
        } else {
            self.uv.as_ptr()
        }
    }
    fn tag(&self, key: Key) -> Tag {
        self.call("tag");
        assert!(!self.panic_tag, "synthetic attachment panic");
        self.tags[match key {
            Key::Primaries => 0,
            Key::Transfer => 1,
            Key::Matrix => 2,
        }]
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
fn meta(value: i64) -> Meta {
    Meta {
        pts: time(value, 30),
        duration: time(1, 30),
        received: Instant::now(),
        orientation: Orientation::Exif(6),
    }
}

#[test]
fn explicit_extent_limits_include_portrait_uhd_but_reject_odd_or_unbounded_plans() {
    for plan in [
        PLAN,
        Plan {
            width: 3840,
            height: 2160,
        },
        Plan {
            width: 2160,
            height: 3840,
        },
    ] {
        assert_eq!(plan.validate(), Ok(plan));
    }
    for plan in [
        Plan {
            width: 0,
            height: 4,
        },
        Plan {
            width: 3,
            height: 4,
        },
        Plan {
            width: 4,
            height: 3,
        },
        Plan {
            width: 3842,
            height: 2,
        },
        Plan {
            width: 2162,
            height: 2162,
        },
        Plan {
            width: usize::MAX,
            height: usize::MAX,
        },
    ] {
        assert!(matches!(Pool::new(plan), Err(Error::Format)));
    }
    assert_eq!(
        Plan {
            width: 3840,
            height: 2160
        }
        .bytes()
        .unwrap()
            * SLOTS,
        37_324_800
    );
}

#[test]
fn padded_planes_copy_only_active_bytes_and_keep_exact_metadata() {
    let run = Running::new();
    let pixel = Synthetic::new();
    let input = meta(7);
    assert!(run.submit(input, &pixel).unwrap());
    let frame = run.take();
    assert_eq!(
        frame.bytes().unwrap(),
        (16..32).chain(96..104).collect::<Vec<u8>>()
    );
    assert_eq!(frame.meta().pts, input.pts);
    assert_eq!(frame.meta().duration, input.duration);
    assert_eq!(frame.meta().received, input.received);
    assert_eq!(frame.meta().orientation, Orientation::Exif(6));
    assert_eq!(frame.plan(), PLAN);
    assert_eq!(frame.sequence(), 1);
    assert_eq!(frame.relative_pts_ns(), (0, 0));
    assert_eq!(frame.color(), Color::Bt709Limited(Transfer::Srgb));
    assert_eq!(
        *pixel.calls.lock().unwrap(),
        ["info", "lock", "y", "uv", "tag", "tag", "tag", "unlock"]
    );
}

#[test]
fn three_held_allocations_apply_backpressure_before_any_sdk_pixel_call_and_are_reused() {
    let run = Running::new();
    let pixel = Synthetic::new();
    let mut held = Vec::new();
    let mut pointers = BTreeSet::new();
    for i in 0..3 {
        assert!(run.submit(meta(i), &pixel).unwrap());
        let frame = run.take();
        pointers.insert(frame.bytes().unwrap().as_ptr() as usize);
        held.push(frame);
    }
    assert_eq!(pointers.len(), 3);
    let calls = pixel.calls.lock().unwrap().len();
    assert!(!run.submit(meta(3), &pixel).unwrap());
    assert_eq!(pixel.calls.lock().unwrap().len(), calls);
    let first = held.remove(0);
    let pointer = first.bytes().unwrap().as_ptr();
    drop(first);
    assert!(run.submit(meta(4), &pixel).unwrap());
    let reused = run.take();
    assert_eq!(reused.bytes().unwrap().as_ptr(), pointer);
    for frame in &held {
        assert_eq!(frame.bytes().unwrap()[0], 16);
    }
}

#[test]
fn unread_latest_is_replaced_in_one_allocation_without_a_frame_queue() {
    let run = Running::new();
    let mut pixel = Synthetic::new();
    let pointer = run
        .frames
        .pool
        .state
        .lock()
        .unwrap()
        .free
        .last()
        .unwrap()
        .as_ptr();
    for i in 0..64 {
        pixel.y[0] = i as u8;
        assert!(run.submit(meta(i), &pixel).unwrap());
    }
    let frame = run.take();
    assert_eq!(frame.bytes().unwrap()[0], 63);
    assert_eq!(frame.sequence(), 64);
    assert_eq!(frame.bytes().unwrap().as_ptr(), pointer);
    assert!(run.frames.latest().unwrap().is_none());
    assert_eq!(run.frames.pool.state.lock().unwrap().free.len(), 2);
}

#[test]
fn malformed_plane_metadata_is_rejected_before_lock_or_pointer_access() {
    let base = Synthetic::new().info;
    let variants = [
        Info {
            format: u32::from_be_bytes(*b"BGRA"),
            ..base
        },
        Info { width: 6, ..base },
        Info { height: 6, ..base },
        Info { planes: 3, ..base },
        Info { y_width: 2, ..base },
        Info {
            y_height: 3,
            ..base
        },
        Info {
            uv_width: 4,
            ..base
        },
        Info {
            uv_height: 0,
            ..base
        },
        Info {
            y_stride: 3,
            ..base
        },
        Info {
            uv_stride: 3,
            ..base
        },
        Info {
            y_stride: 16385,
            ..base
        },
        Info {
            uv_stride: usize::MAX,
            ..base
        },
        Info {
            bytes: 64 * 1024 * 1024 + 1,
            ..base
        },
        Info { bytes: 41, ..base },
    ];
    for info in variants {
        let run = Running::new();
        let mut pixel = Synthetic::new();
        pixel.info = info;
        assert_eq!(run.submit(meta(0), &pixel), Err(Error::Format));
        assert_eq!(*pixel.calls.lock().unwrap(), ["info"]);
        assert!(run.frames.pool.state.lock().unwrap().latest.is_none());
    }
}

#[test]
fn lock_and_unlock_failures_do_not_publish_or_unlock_twice() {
    for fail_lock in [false, true] {
        let run = Running::new();
        let mut pixel = Synthetic::new();
        if fail_lock {
            pixel.lock_error = -17;
        } else {
            pixel.unlock_error = -17;
        }
        assert_eq!(run.submit(meta(0), &pixel), Err(Error::PixelStatus(-17)));
        assert_eq!(pixel.count("unlock"), usize::from(!fail_lock));
        assert_eq!(pixel.count("y"), usize::from(!fail_lock));
        let state = run.frames.pool.state.lock().unwrap();
        assert!(!state.busy);
        assert!(state.latest.is_none());
        assert_eq!(state.free.len(), 3);
    }
}

#[test]
fn null_plane_and_panicking_metadata_release_the_read_lock_and_reservation() {
    for null in [Some(0), Some(1), None] {
        let run = Running::new();
        let mut pixel = Synthetic::new();
        pixel.null = null;
        pixel.panic_tag = null.is_none();
        let result = run.submit(meta(0), &pixel);
        if null.is_some() {
            assert_eq!(result, Err(Error::Format));
        } else {
            assert_eq!(result, Ok(false));
        }
        assert_eq!(pixel.count("unlock"), 1);
        let state = run.frames.pool.state.lock().unwrap();
        assert!(!state.busy);
        assert!(state.latest.is_none());
        assert_eq!(state.free.len(), 3);
    }
}

#[test]
fn rational_pts_order_skips_equal_values_and_keeps_outward_relative_bounds() {
    let run = Running::new();
    let pixel = Synthetic::new();
    let mut input = meta(0);
    input.pts = time(1, 3);
    assert!(run.submit(input, &pixel).unwrap());
    drop(run.take());
    let before = pixel.calls.lock().unwrap().len();
    input.pts = time(2, 6);
    assert!(!run.submit(input, &pixel).unwrap());
    assert_eq!(pixel.calls.lock().unwrap().len(), before);
    input.pts = time(2, 3);
    assert!(run.submit(input, &pixel).unwrap());
    assert_eq!(run.take().relative_pts_ns(), (333_333_333, 333_333_334));
    input.pts = time(1, 2);
    assert_eq!(run.submit(input, &pixel), Err(Error::Time));
}

#[test]
fn large_native_pts_do_not_become_host_time_or_callback_arrival_time() {
    let run = Running::new();
    let pixel = Synthetic::new();
    let mut input = meta(0);
    input.pts = time(8_000_000_000_000_000_000, 1_000_000_000);
    input.received = Instant::now() - Duration::from_millis(50);
    input.duration = Time::default();
    assert!(run.submit(input, &pixel).unwrap());
    let first = run.take();
    assert_eq!(first.meta().pts, input.pts);
    assert_eq!(first.meta().duration, Time::default());
    assert_eq!(first.meta().received, input.received);
    input.pts.value += 33_333_333;
    input.received += Duration::from_millis(40);
    assert!(run.submit(input, &pixel).unwrap());
    let second = run.take();
    assert_eq!(second.relative_pts_ns(), (33_333_333, 33_333_333));
    assert_eq!(second.meta().received, input.received);
}

#[test]
fn invalid_numeric_times_or_backward_arrival_are_not_copied() {
    let variants = [
        Time {
            flags: 0,
            ..time(1, 30)
        },
        Time {
            flags: 3,
            ..time(1, 30)
        },
        time(-1, 30),
        time(1, 0),
        time(1, -1),
        Time {
            epoch: 1,
            ..time(1, 30)
        },
    ];
    for pts in variants {
        let run = Running::new();
        let pixel = Synthetic::new();
        assert_eq!(
            run.submit(Meta { pts, ..meta(0) }, &pixel),
            Err(Error::Time)
        );
        assert!(pixel.calls.lock().unwrap().is_empty());
    }
    let run = Running::new();
    let pixel = Synthetic::new();
    let first = meta(0);
    assert!(run.submit(first, &pixel).unwrap());
    drop(run.take());
    assert_eq!(
        run.submit(
            Meta {
                received: first.received - Duration::from_millis(1),
                ..meta(1)
            },
            &pixel
        ),
        Err(Error::Time)
    );
    let run = Running::new();
    let pixel = Synthetic::new();
    assert_eq!(
        run.submit(
            Meta {
                duration: time(-1, 30),
                ..meta(0)
            },
            &pixel
        ),
        Err(Error::Time)
    );
    assert!(pixel.calls.lock().unwrap().is_empty());
}

#[test]
fn per_buffer_color_keeps_range_and_missing_or_hdr_tags_unknown() {
    let run = Running::new();
    let mut pixel = Synthetic::new();
    for (i, format, tags, expected) in [
        (
            0,
            VIDEO,
            [Tag::Bt709, Tag::Srgb, Tag::Bt709],
            Color::Bt709Limited(Transfer::Srgb),
        ),
        (
            1,
            FULL,
            [Tag::Bt709, Tag::Srgb, Tag::Bt709],
            Color::Bt709Full(Transfer::Srgb),
        ),
        (
            2,
            FULL,
            [Tag::Bt709, Tag::Bt709, Tag::Bt601],
            Color::Bt601Full(Transfer::Bt709),
        ),
        (
            3,
            VIDEO,
            [Tag::Unknown, Tag::Srgb, Tag::Bt709],
            Color::Unknown,
        ),
        (
            4,
            FULL,
            [Tag::Bt709, Tag::Unknown, Tag::Bt709],
            Color::Unknown,
        ),
        (
            5,
            FULL,
            [Tag::Bt709, Tag::Srgb, Tag::Unknown],
            Color::Unknown,
        ),
    ] {
        pixel.info.format = format;
        pixel.tags = tags;
        assert!(run.submit(meta(i), &pixel).unwrap());
        let frame = run.take();
        assert_eq!(frame.color(), expected);
        assert_eq!(frame.bytes().unwrap()[0], 16);
    }
}

#[test]
fn orientation_is_metadata_and_missing_or_unrecognized_tags_never_imply_upright() {
    let run = Running::new();
    let pixel = Synthetic::new();
    for (i, tag) in [
        None,
        Some(0),
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(5),
        Some(6),
        Some(7),
        Some(8),
        Some(9),
        Some(-1),
        Some(i64::MAX),
    ]
    .into_iter()
    .enumerate()
    {
        let orientation = Orientation::from_tag(tag);
        let expected = match tag {
            Some(value @ 1..=8) => Orientation::Exif(value as u8),
            _ => Orientation::Unknown,
        };
        assert!(
            run.submit(
                Meta {
                    orientation,
                    ..meta(i as i64)
                },
                &pixel
            )
            .unwrap()
        );
        let frame = run.take();
        assert_eq!(frame.meta().orientation, expected);
        assert_eq!(frame.bytes().unwrap()[0], 16);
    }
}

#[test]
fn interrupted_generation_invalidates_latest_and_already_held_owned_frames() {
    let run = Running::new();
    let pixel = Synthetic::new();
    assert!(run.submit(meta(0), &pixel).unwrap());
    let held = run.take();
    assert!(run.submit(meta(1), &pixel).unwrap());
    run.lifecycle.suspend();
    run.lifecycle.resume();
    assert!(!held.current());
    assert_eq!(held.bytes(), Err(Error::Interrupted));
    assert!(matches!(run.frames.latest(), Err(Error::Interrupted)));
    let before = pixel.calls.lock().unwrap().len();
    assert!(!run.submit(meta(2), &pixel).unwrap());
    assert_eq!(pixel.calls.lock().unwrap().len(), before);
    assert!(run.frames.pool.state.lock().unwrap().latest.is_none());
}

#[test]
fn close_and_stop_ack_during_real_copy_wait_for_unlock_and_publish_no_old_frame() {
    let mut run = Running::new();
    let mut pixel = Synthetic::new();
    let gate: Block = Arc::new((Mutex::new((false, false)), Condvar::new()));
    pixel.block_unlock = Some(gate.clone());
    let cb = run.callback.clone();
    let pool = run.frames.pool.clone();
    let active = run.owner.shared.clone();
    let worker = std::thread::spawn(move || {
        cb.sample(0, false, || {
            pool.submit(meta(0), &pixel, || active.active()).map(|_| ())
        })
    });
    let (lock, changed) = &*gate;
    let (state, wait) = changed
        .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(5), |s| !s.0)
        .unwrap();
    assert!(
        !wait.timed_out() && state.0,
        "native copy did not reach unlock"
    );
    drop(state);
    assert!(run.frames.latest().unwrap().is_none());
    run.frames.pool.close();
    run.owner.shared.close(None);
    assert_eq!(run.owner.poll(), Phase::Closing);
    {
        let mut state = lock.lock().unwrap();
        state.1 = true;
        changed.notify_all();
    }
    assert!(!worker.join().unwrap());
    assert!(matches!(run.owner.poll(), Phase::Ended(Ok(()))));
    assert!(run.frames.pool.state.lock().unwrap().latest.is_none());
}
