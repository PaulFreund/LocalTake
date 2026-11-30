//! Scoped production entry and copy policy with borrowed synthetic NV12 planes.
//! No ReplayKit, CoreFoundation or native media pointer is executed on Windows.
use super::*;
use crate::ios_screen::frames::{Chroma, Key, Orientation, Plan, Tag, Time, VIDEO, pixels::Info};
use crate::ios_screen::{Backend, Consent, Owner, Phase};
use crate::video_source::{Color, Transfer};
use localtake_native_core::Lifecycle;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

const PLAN: Plan = Plan {
    width: 4,
    height: 4,
};
#[derive(Default)]
struct Sdk {
    callback: Mutex<Option<Callbacks>>,
    stops: AtomicUsize,
    dropped: AtomicUsize,
    owner_thread: Mutex<Option<ThreadId>>,
}
struct Fake(Arc<Sdk>);
impl Backend for Fake {
    fn start(&mut self, callback: Callbacks) -> Result<()> {
        *self.0.owner_thread.lock().unwrap() = Some(thread::current().id());
        *self.0.callback.lock().unwrap() = Some(callback);
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, _: Callbacks) {
        assert_eq!(
            *self.0.owner_thread.lock().unwrap(),
            Some(thread::current().id())
        );
        self.0.stops.fetch_add(1, Ordering::AcqRel);
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        assert_eq!(
            *self.0.owner_thread.lock().unwrap(),
            Some(thread::current().id())
        );
        self.0.dropped.fetch_add(1, Ordering::AcqRel);
    }
}
struct Harness {
    lifecycle: Lifecycle,
    sdk: Arc<Sdk>,
    occupied: Arc<AtomicBool>,
    port: Arc<Port>,
}
impl Harness {
    fn new() -> Self {
        Self {
            lifecycle: Lifecycle::default(),
            sdk: Default::default(),
            occupied: Default::default(),
            port: Port::new(PLAN).unwrap(),
        }
    }
    fn open(&self, original: bool) -> Owner<Fake> {
        let consent = Consent::app_screen(self.lifecycle.clone()).unwrap();
        if original {
            Owner::start_ordered(
                consent,
                self.occupied.clone(),
                Fake(self.sdk.clone()),
                Arc::new(|| {}),
                self.port.clone(),
            )
            .unwrap()
        } else {
            Owner::start(
                consent,
                self.occupied.clone(),
                Fake(self.sdk.clone()),
                Arc::new(|| {}),
            )
            .unwrap()
        }
    }
    fn callback(&self) -> Callbacks {
        self.sdk.callback.lock().unwrap().as_ref().unwrap().clone()
    }
    fn running(&self, original: bool) -> Owner<Fake> {
        let mut owner = self.open(original);
        self.callback().started(Ok(()));
        assert_eq!(owner.poll(), Phase::Running);
        owner
    }
    fn finish(&self, mut owner: Owner<Fake>, result: Result<()>) {
        owner.shared.close(None);
        owner.poll();
        self.callback().stopped(Ok(()));
        assert_eq!(owner.poll(), Phase::Ended(result));
        assert!(!self.occupied.load(Ordering::Acquire));
        assert_eq!(self.sdk.stops.load(Ordering::Acquire), 1);
        assert_eq!(self.sdk.dropped.load(Ordering::Acquire), 1);
    }
}
#[derive(Default)]
struct Counts {
    reads: AtomicUsize,
    locks: AtomicUsize,
    unlocks: AtomicUsize,
    views_dropped: AtomicUsize,
    samples_dropped: AtomicUsize,
}
#[derive(Clone, Copy)]
enum Fault {
    None,
    Read,
    Lock,
    Unlock,
    PanicRead,
    PanicInfo,
    PanicTag,
    NullPlane,
}
struct Sample {
    bytes: [u8; 36],
    counts: Arc<Counts>,
    fault: Fault,
    unlock_gate: Option<(mpsc::SyncSender<()>, mpsc::Receiver<()>)>,
    _native_borrow: Rc<()>,
}
impl Sample {
    fn new(value: u8, counts: Arc<Counts>) -> Self {
        let mut bytes = [239; 36];
        for row in 0..6 {
            bytes[row * 6..row * 6 + 4].fill(value);
        }
        Self {
            bytes,
            counts,
            fault: Fault::None,
            unlock_gate: None,
            _native_borrow: Rc::new(()),
        }
    }
    fn read(&self, meta: Meta) -> Result<(Meta, Plane<'_>)> {
        self.counts.reads.fetch_add(1, Ordering::AcqRel);
        match self.fault {
            Fault::Read => return Err(Error::Format),
            Fault::PanicRead => panic!("synthetic native metadata panic"),
            _ => {}
        }
        Ok((meta, Plane(self)))
    }
}
impl Drop for Sample {
    fn drop(&mut self) {
        self.counts.samples_dropped.fetch_add(1, Ordering::AcqRel);
    }
}
struct Plane<'a>(&'a Sample);
impl Drop for Plane<'_> {
    fn drop(&mut self) {
        self.0.counts.views_dropped.fetch_add(1, Ordering::AcqRel);
    }
}
// SAFETY: Both planes borrow this sample's stable array. Y has four rows of
// stride six, UV two at offset24. Matching read-only unlock ends the pixel view.
unsafe impl Pixel for Plane<'_> {
    fn info(&self) -> Info {
        if matches!(self.0.fault, Fault::PanicInfo) {
            panic!("synthetic native pixel info panic");
        }
        Info {
            format: VIDEO,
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
        self.0.counts.locks.fetch_add(1, Ordering::AcqRel);
        if matches!(self.0.fault, Fault::Lock) {
            Err(Error::PixelStatus(-7))
        } else {
            Ok(())
        }
    }
    fn unlock(&self) -> Result<()> {
        self.0.counts.unlocks.fetch_add(1, Ordering::AcqRel);
        if let Some((entered, proceed)) = &self.0.unlock_gate {
            entered.send(()).unwrap();
            proceed.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        if matches!(self.0.fault, Fault::Unlock) {
            Err(Error::PixelStatus(-9))
        } else {
            Ok(())
        }
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        if matches!(self.0.fault, Fault::NullPlane) {
            return std::ptr::null();
        }
        if index == 0 {
            self.0.bytes.as_ptr()
        } else {
            unsafe { self.0.bytes.as_ptr().add(24) }
        }
    }
    fn tag(&self, key: Key) -> Tag {
        if matches!(self.0.fault, Fault::PanicTag) {
            panic!("synthetic native color attachment panic");
        }
        match key {
            Key::Primaries | Key::Matrix => Tag::Bt709,
            Key::Transfer => Tag::Srgb,
        }
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
fn meta(index: i64, received: Instant) -> Meta {
    Meta {
        pts: Time {
            value: 90_000 + index * 3_003,
            scale: 90_000,
            flags: 1,
            epoch: 0,
        },
        duration: Time {
            value: 1_001,
            scale: 30_000,
            flags: 1,
            epoch: 0,
        },
        received,
        orientation: Orientation::Exif(6),
    }
}
fn frame(frame: &crate::ios_screen::frames::ordered::Frame, index: i64, value: u8, now: Instant) {
    assert_eq!(frame.bytes(), &[value; 24]);
    assert_eq!(frame.sequence(), index as u64 + 1);
    let actual = frame.meta();
    assert_eq!(
        (
            actual.pts.value,
            actual.pts.scale,
            actual.pts.flags,
            actual.pts.epoch
        ),
        (90_000 + index * 3_003, 90_000, 1, 0)
    );
    assert_eq!(
        (
            actual.duration.value,
            actual.duration.scale,
            actual.duration.flags,
            actual.duration.epoch
        ),
        (1_001, 30_000, 1, 0)
    );
    assert_eq!(actual.received, now);
    assert_eq!(actual.orientation, Orientation::Exif(6));
    assert_eq!(frame.color(), Color::Bt709Limited(Transfer::Srgb));
    assert_eq!(frame.chroma(), Chroma::Center);
}

#[test]
fn scoped_entry_does_not_construct_a_native_view_before_ack_or_for_audio_failed_unknown_or_late_samples()
 {
    let h = Harness::new();
    let mut owner = h.open(true);
    let cb = h.callback();
    assert!(!cb.borrowed(0, false, |_| panic!("pre-start native view")));
    cb.started(Ok(()));
    assert_eq!(owner.poll(), Phase::Running);
    for kind in [1, 2] {
        assert!(!cb.borrowed(kind, false, |_| panic!("audio native view")));
    }
    h.finish(owner, Ok(()));
    assert!(!cb.borrowed(0, false, |_| panic!("retired native view")));
    assert_eq!(h.port.failure(), None);
    for (kind, failed, error) in [(0, true, Error::Platform), (3, false, Error::Sample)] {
        let h = Harness::new();
        let owner = h.running(true);
        assert!(
            !h.callback()
                .borrowed(kind, failed, |_| panic!("invalid native view"))
        );
        h.finish(owner, Err(error));
    }
}

#[test]
fn borrowed_planes_leave_only_owned_packed_fifo_frames_with_raw_metadata_and_no_cadence_loss() {
    let h = Harness::new();
    let owner = h.running(true);
    let now = Instant::now();
    let counts = Arc::new(Counts::default());
    let mut allocations = Vec::new();
    for batch in 0..12 {
        for offset in 0..3 {
            let index = batch * 3 + offset;
            let sample = Sample::new(20 + index as u8, counts.clone());
            assert!(h.callback().borrowed(0, false, |video| {
                video.copy_original(|| sample.read(meta(index, now)))
            }));
            // The SDK sample and borrowed pixel view can die before consumption.
            drop(sample);
        }
        for offset in 0..3 {
            let index = batch * 3 + offset;
            let value = h.port.take().unwrap();
            frame(&value, index, 20 + index as u8, now);
            let pointer = value.bytes().as_ptr() as usize;
            if !allocations.contains(&pointer) {
                allocations.push(pointer);
            }
        }
    }
    assert_eq!(allocations.len(), 3);
    assert_eq!(counts.reads.load(Ordering::Acquire), 36);
    assert_eq!(counts.locks.load(Ordering::Acquire), 36);
    assert_eq!(counts.unlocks.load(Ordering::Acquire), 36);
    assert_eq!(counts.views_dropped.load(Ordering::Acquire), 36);
    assert_eq!(counts.samples_dropped.load(Ordering::Acquire), 36);
    h.finish(owner, Ok(()));
}

#[test]
fn second_original_copy_is_rejected_before_its_metadata_reader_even_when_error_is_swallowed() {
    let h = Harness::new();
    let owner = h.running(true);
    let counts = Arc::new(Counts::default());
    let sample = Sample::new(43, counts.clone());
    let now = Instant::now();
    assert!(!h.callback().borrowed(0, false, |video| {
        video.copy_original(|| sample.read(meta(0, now)))?;
        assert_eq!(
            video.copy_original::<Plane<'_>>(|| panic!("second native metadata reader")),
            Err(Error::Loss)
        );
        Ok(())
    }));
    assert_eq!(counts.reads.load(Ordering::Acquire), 1);
    assert_eq!(counts.locks.load(Ordering::Acquire), 1);
    assert_eq!(counts.unlocks.load(Ordering::Acquire), 1);
    frame(&h.port.take().unwrap(), 0, 43, now);
    h.finish(owner, Err(Error::Loss));
    let h = Harness::new();
    let owner = h.running(true);
    assert!(!h.callback().borrowed(0, false, |_| Ok(())));
    h.finish(owner, Err(Error::Loss));
}

#[test]
fn scoped_original_survives_normal_stop_before_reader_inside_reader_and_during_actual_unlock() {
    for stage in 0..3 {
        let h = Harness::new();
        let mut owner = h.running(true);
        let cb = h.callback();
        let counts = Arc::new(Counts::default());
        let copied_counts = counts.clone();
        let now = Instant::now();
        let (entered, wait) = mpsc::sync_channel(1);
        let (resume, proceed) = mpsc::sync_channel(1);
        let copy = thread::spawn(move || {
            let mut sample = Sample::new(51, copied_counts);
            let gate = if stage == 2 {
                sample.unlock_gate = Some((entered, proceed));
                None
            } else {
                Some((entered, proceed))
            };
            let result = cb.borrowed(0, false, |video| {
                if stage == 0 {
                    let (entered, proceed) = gate.as_ref().unwrap();
                    entered.send(()).unwrap();
                    proceed.recv_timeout(Duration::from_secs(5)).unwrap();
                }
                video.copy_original(|| {
                    if stage == 1 {
                        let (entered, proceed) = gate.as_ref().unwrap();
                        entered.send(()).unwrap();
                        proceed.recv_timeout(Duration::from_secs(5)).unwrap();
                    }
                    sample.read(meta(0, now))
                })
            });
            drop(sample);
            result
        });
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        owner.shared.close(None);
        assert_eq!(owner.poll(), Phase::Closing);
        cb_stopped(&h);
        assert_eq!(owner.poll(), Phase::Closing);
        assert!(h.occupied.load(Ordering::Acquire));
        assert_eq!(h.sdk.dropped.load(Ordering::Acquire), 0);
        assert!(
            !h.callback()
                .borrowed(0, false, |_| panic!("new video after stop"))
        );
        resume.send(()).unwrap();
        assert!(!copy.join().unwrap());
        assert_eq!(counts.reads.load(Ordering::Acquire), 1);
        assert_eq!(counts.locks.load(Ordering::Acquire), 1);
        assert_eq!(counts.unlocks.load(Ordering::Acquire), 1);
        assert_eq!(counts.views_dropped.load(Ordering::Acquire), 1);
        assert_eq!(counts.samples_dropped.load(Ordering::Acquire), 1);
        let held = h.port.take().unwrap();
        frame(&held, 0, 51, now);
        assert_eq!(owner.poll(), Phase::Closing);
        drop(held);
        assert_eq!(owner.poll(), Phase::Ended(Ok(())));
        assert_eq!(h.sdk.dropped.load(Ordering::Acquire), 1);
        assert!(!h.occupied.load(Ordering::Acquire));
    }
}
fn cb_stopped(h: &Harness) {
    h.callback().stopped(Ok(()));
}

#[test]
fn short_lifecycle_change_is_checked_before_native_reader_and_after_unlock_without_main_poll() {
    for after_unlock in [false, true] {
        let h = Harness::new();
        let mut owner = h.running(true);
        let now = Instant::now();
        let prefix = Sample::new(31, Arc::new(Counts::default()));
        assert!(
            h.callback()
                .borrowed(0, false, |v| v.copy_original(|| prefix.read(meta(0, now))))
        );
        let counts = Arc::new(Counts::default());
        if after_unlock {
            let cb = h.callback();
            let trace = counts.clone();
            let (entered, wait) = mpsc::sync_channel(1);
            let (resume, proceed) = mpsc::sync_channel(1);
            let copy = thread::spawn(move || {
                let mut sample = Sample::new(32, trace);
                sample.unlock_gate = Some((entered, proceed));
                cb.borrowed(0, false, |v| v.copy_original(|| sample.read(meta(1, now))))
            });
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            h.lifecycle.suspend();
            h.lifecycle.resume();
            resume.send(()).unwrap();
            assert!(!copy.join().unwrap());
            assert_eq!(counts.reads.load(Ordering::Acquire), 1);
            assert_eq!(counts.locks.load(Ordering::Acquire), 1);
            assert_eq!(counts.unlocks.load(Ordering::Acquire), 1);
            assert_eq!(counts.samples_dropped.load(Ordering::Acquire), 1);
        } else {
            assert!(!h.callback().borrowed(0, false, |v| {
                h.lifecycle.suspend();
                h.lifecycle.resume();
                assert_eq!(
                    v.copy_original::<Plane<'_>>(|| panic!("revoked metadata reader")),
                    Err(Error::Interrupted)
                );
                Ok(())
            }));
            assert_eq!(counts.reads.load(Ordering::Acquire), 0);
        }
        assert_eq!(h.port.failure(), Some(Error::Interrupted));
        assert_eq!(owner.poll(), Phase::Closing);
        cb_stopped(&h);
        frame(&h.port.take().unwrap(), 0, 31, now);
        assert!(h.port.take().is_none());
        assert_eq!(owner.poll(), Phase::Ended(Err(Error::Interrupted)));
        assert!(!h.occupied.load(Ordering::Acquire));
    }
}

#[test]
fn native_reader_pixel_failures_and_panics_release_the_borrow_and_keep_the_first_failure_visible() {
    for (fault, error, locks, unlocks, views) in [
        (Fault::Read, Error::Format, 0, 0, 0),
        (Fault::Lock, Error::PixelStatus(-7), 1, 0, 1),
        (Fault::Unlock, Error::PixelStatus(-9), 1, 1, 1),
        (Fault::NullPlane, Error::Format, 1, 1, 1),
        (Fault::PanicRead, Error::State, 0, 0, 0),
        (Fault::PanicInfo, Error::State, 0, 0, 1),
        (Fault::PanicTag, Error::State, 1, 1, 1),
    ] {
        let h = Harness::new();
        let owner = h.running(true);
        let counts = Arc::new(Counts::default());
        let mut sample = Sample::new(70, counts.clone());
        sample.fault = fault;
        assert!(!h.callback().borrowed(0, false, |v| {
            // Even swallowing a returned error cannot turn a failed read into
            // success. Panics propagate to the production SDK callback fence.
            let _ = v.copy_original(|| sample.read(meta(0, Instant::now())));
            Ok(())
        }));
        drop(sample);
        assert_eq!(h.port.failure(), Some(error));
        assert_eq!(counts.reads.load(Ordering::Acquire), 1);
        assert_eq!(counts.locks.load(Ordering::Acquire), locks);
        assert_eq!(counts.unlocks.load(Ordering::Acquire), unlocks);
        assert_eq!(counts.views_dropped.load(Ordering::Acquire), views);
        assert_eq!(counts.samples_dropped.load(Ordering::Acquire), 1);
        assert!(h.port.take().is_none());
        h.finish(owner, Err(error));
    }
}

#[test]
fn live_and_original_policies_cannot_be_substituted_and_live_still_suppresses_a_closing_copy() {
    let h = Harness::new();
    let owner = h.running(true);
    let pool = Pool::live(PLAN, 1).unwrap();
    assert!(!h.callback().borrowed(0, false, |v| {
        assert_eq!(
            v.copy_live::<Plane<'_>>(&pool, || panic!("original through live reader")),
            Err(Error::State)
        );
        Err(Error::State)
    }));
    h.finish(owner, Err(Error::State));
    let h = Harness::new();
    let owner = h.running(false);
    assert!(!h.callback().borrowed(0, false, |v| {
        assert_eq!(
            v.copy_original::<Plane<'_>>(|| panic!("live through original reader")),
            Err(Error::State)
        );
        Err(Error::State)
    }));
    h.finish(owner, Err(Error::State));
    let h = Harness::new();
    let owner = h.running(false);
    let cb = h.callback();
    assert!(!cb.borrowed(0, false, |v| {
        owner.shared.close(None);
        assert_eq!(
            v.copy_live::<Plane<'_>>(&pool, || panic!("closing live metadata reader")),
            Ok(false)
        );
        Ok(())
    }));
    h.finish(owner, Ok(()));
}

#[test]
fn malformed_original_time_is_rejected_before_pixel_lock_and_a_held_prefix_remains_readable() {
    let h = Harness::new();
    let owner = h.running(true);
    let now = Instant::now();
    let sample = Sample::new(81, Arc::new(Counts::default()));
    assert!(
        h.callback()
            .borrowed(0, false, |v| v.copy_original(|| sample.read(meta(0, now))))
    );
    let held = h.port.take().unwrap();
    let counts = Arc::new(Counts::default());
    let sample = Sample::new(82, counts.clone());
    let mut invalid = meta(1, now);
    invalid.pts.epoch = 1;
    assert!(
        !h.callback()
            .borrowed(0, false, |v| v.copy_original(|| sample.read(invalid)))
    );
    assert_eq!(counts.reads.load(Ordering::Acquire), 1);
    assert_eq!(counts.locks.load(Ordering::Acquire), 0);
    assert_eq!(counts.views_dropped.load(Ordering::Acquire), 1);
    frame(&held, 0, 81, now);
    drop(held);
    h.finish(owner, Err(Error::Time));
}
