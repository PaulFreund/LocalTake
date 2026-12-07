use super::*;
#[path = "portrait_uhd_tests.rs"]
mod portrait_uhd_tests;
use std::{
    sync::{atomic::AtomicUsize, mpsc},
    time::Instant,
};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn at(value: i64) -> Time {
    Time {
        value,
        scale: 30,
        flags: 1,
        epoch: 0,
    }
}
fn pool() -> Arc<Pool> {
    Pool::new(Layout::new(settings()).unwrap()).unwrap()
}
fn push(pool: &Arc<Pool>, value: i64) -> Result<bool> {
    pool.fill(at(value), |out| {
        out.fill(value as u8);
        Ok(Color::Unknown)
    })
}
fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < end, "synthetic source deadline");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn uid_requires_exact_bounded_non_control_text_without_a_default() {
    for value in ["", "a\0b", "a\nb", "\u{7f}"] {
        assert!(!valid_id(value));
    }
    assert!(valid_id("camera:ä"));
    assert!(valid_id(&"📷".repeat(2048)));
    assert!(!valid_id(&"📷".repeat(2049)));
}
#[test]
fn time_comparison_is_exact_and_preserves_source_rational_values() {
    let time = Time {
        value: 9_007_199_254_740_993,
        scale: 1_000_000_000,
        ..at(0)
    };
    let p = pool();
    p.arm().unwrap();
    assert!(
        p.fill(time, |out| {
            out.fill(7);
            Ok(Color::Unknown)
        })
        .unwrap()
    );
    let read = p.take().unwrap();
    assert_eq!(read.timestamp(), time);
    assert_eq!(read.bytes(), vec![7; 384]);
    assert_eq!(
        at(1).compare(Time {
            value: 2,
            scale: 60,
            ..at(0)
        }),
        Ok(std::cmp::Ordering::Equal)
    );
    assert_eq!(
        Time {
            value: i64::MAX,
            scale: 1,
            ..at(0)
        }
        .compare(at(1)),
        Ok(std::cmp::Ordering::Greater)
    );
    for invalid in [
        Time { value: -1, ..at(0) },
        Time { scale: 0, ..at(0) },
        Time { scale: -1, ..at(0) },
        Time { epoch: 1, ..at(0) },
        Time { flags: 0, ..at(0) },
        Time { flags: 2, ..at(0) },
        Time { flags: 5, ..at(0) },
        Time { flags: 7, ..at(0) },
    ] {
        assert!(!invalid.valid());
        assert_eq!(invalid.compare(at(1)), Err(Error::Time));
    }
    // Valid and rounded (MacBook camera): accepted and still ordered.
    let rounded = Time { flags: 3, ..at(0) };
    assert!(rounded.valid() && rounded.rounded());
    assert_eq!(rounded.compare(at(1)), Ok(std::cmp::Ordering::Less));
}
#[test]
fn duplicate_or_reversed_pts_closes_the_current_pool_without_reopening() {
    for later in [
        at(0),
        at(1),
        Time {
            value: 2,
            scale: 60,
            ..at(0)
        },
    ] {
        let p = pool();
        p.arm().unwrap();
        push(&p, 1).unwrap();
        assert_eq!(
            p.fill(later, |_| panic!("invalid time must precede copy")),
            Err(Error::Time)
        );
        assert!(p.take().is_none());
        assert_eq!(p.arm(), Err(Error::Time));
        assert!(!push(&p, 5).unwrap());
        let next = pool();
        next.arm().unwrap();
        assert!(push(&next, 1).unwrap());
    }
}
#[test]
fn nv12_copy_uses_active_rows_and_keeps_padding_and_source_bytes_separate() {
    let layout = Layout::new(settings()).unwrap();
    let mut y = vec![238; 32 * 16];
    let mut uv = vec![239; 24 * 8];
    for r in 0..16 {
        for c in 0..16 {
            y[r * 32 + c] = (r * 16 + c) as u8;
        }
    }
    for r in 0..8 {
        for c in 0..16 {
            uv[r * 24 + c] = (100 + r + c) as u8;
        }
    }
    let before = (y.clone(), uv.clone());
    let mut out = vec![0; layout.bytes];
    assert_eq!(layout.extents(0, 32, 24), Ok((496, 184)));
    layout.copy(&y, 32, &uv, 24, &mut out).unwrap();
    for r in 0..16 {
        assert_eq!(&out[r * 16..(r + 1) * 16], &y[r * 32..r * 32 + 16]);
    }
    for r in 0..8 {
        assert_eq!(
            &out[256 + r * 16..256 + (r + 1) * 16],
            &uv[r * 24..r * 24 + 16]
        );
    }
    assert_eq!(out[255], 255);
    assert_eq!(out[383], 122);
    assert_eq!((y, uv), before);
}
#[test]
fn nv12_copy_does_not_read_uninitialized_row_padding() {
    use std::mem::MaybeUninit;

    let layout = Layout::new(settings()).unwrap();
    let mut y = [MaybeUninit::<u8>::uninit(); 32 * 16];
    let mut uv = [MaybeUninit::<u8>::uninit(); 24 * 8];
    for row in y.chunks_exact_mut(32) {
        row[..16].fill(MaybeUninit::new(16));
    }
    for row in uv.chunks_exact_mut(24) {
        row[..16].fill(MaybeUninit::new(128));
    }
    assert_eq!(layout.extents(0, 32, 24), Ok((496, 184)));
    let mut output = vec![0; layout.bytes];
    unsafe {
        layout.copy_active_rows(y.as_ptr().cast(), 32, uv.as_ptr().cast(), 24, &mut output)
    }.unwrap();
    assert!(output[..256].iter().all(|byte| *byte == 16));
    assert!(output[256..].iter().all(|byte| *byte == 128));
}

#[test]
fn format_and_native_plane_extents_reject_overflow_padding_and_short_planes() {
    let l = Layout::new(settings()).unwrap();
    for (size, y, uv) in [
        (frame::MAX_NATIVE_BYTES + 1, 16, 16),
        (100, 16, 16),
        (383, 16, 16),
        (4096, 15, 16),
        (4096, 16, 15),
        (frame::MAX_NATIVE_BYTES, usize::MAX, 16),
        (frame::MAX_NATIVE_BYTES, 16, frame::MAX_STRIDE + 1),
    ] {
        assert_eq!(l.extents(size, y, uv), Err(Error::Format));
    }
    let max = Layout::new(Settings {
        width: 3840,
        height: 2160,
        rate_num: 60,
        ..settings()
    })
    .unwrap();
    assert_eq!(max.bytes, 12_441_600);
    assert!(max.extents(frame::MAX_NATIVE_BYTES, 8192, 8192).is_ok());
    let portrait = Layout::new(Settings {
        width: 2160,
        height: 3840,
        ..settings()
    })
    .unwrap();
    assert_eq!(portrait.extents(0, 8192, 8192), Err(Error::Format));
    assert!(
        Layout::new(Settings {
            width: 3841,
            ..settings()
        })
        .is_err()
    );
    assert!(
        Layout::new(Settings {
            height: 3842,
            ..settings()
        })
        .is_err()
    );
    assert!(
        Layout::new(Settings {
            rate_num: 61,
            ..settings()
        })
        .is_err()
    );
    let mut out = vec![0; 384];
    assert_eq!(
        l.copy(&[0; 255], 16, &[0; 128], 16, &mut out),
        Err(Error::Format)
    );
    assert_eq!(
        l.copy(&[0; 256], 16, &[0; 127], 16, &mut out),
        Err(Error::Format)
    );
    assert_eq!(
        l.copy(&[0; 256], 16, &[0; 128], 16, &mut out[..383]),
        Err(Error::Format)
    );
}
#[test]
fn requested_period_must_fit_a_positive_exact_native_duration_range() {
    let l = Layout::new(settings()).unwrap();
    assert!(l.supported_by(
        Time {
            value: 1,
            scale: 60,
            ..at(0)
        },
        Time {
            value: 1,
            scale: 15,
            ..at(0)
        }
    ));
    assert!(l.supported_by(
        at(1),
        Time {
            value: 2,
            scale: 60,
            ..at(0)
        }
    ));
    for (min, max) in [
        (at(0), at(2)),
        (at(2), at(1)),
        (
            Time {
                value: 1,
                scale: 60,
                ..at(0)
            },
            Time {
                value: 1,
                scale: 60,
                ..at(0)
            },
        ),
        (Time { flags: 2, ..at(1) }, at(2)),
        (at(1), Time { epoch: 1, ..at(2) }),
    ] {
        assert!(!l.supported_by(min, max));
    }
}
#[test]
fn silence_watchdog_never_replaces_the_native_timestamp_with_arrival_time() {
    let p = pool();
    p.arm().unwrap();
    let started = Instant::now() - Duration::from_secs(3);
    assert_eq!(p.health(started), Err(Error::Timeout));
    assert!(push(&p, 1).unwrap());
    assert_eq!(p.health(started), Ok(()));
    assert_eq!(p.take().unwrap().timestamp(), at(1));
}
#[test]
fn three_held_reads_bound_memory_and_released_buffers_are_reused() {
    let p = pool();
    p.arm().unwrap();
    let mut reads = Vec::new();
    let mut pointers = Vec::new();
    for n in 1..=3 {
        assert!(push(&p, n).unwrap());
        let r = p.take().unwrap();
        pointers.push(r.bytes().as_ptr() as usize);
        reads.push(r);
    }
    assert!(
        !p.fill(at(4), |_| panic!("all three owned slots are leased"))
            .unwrap()
    );
    drop(reads.remove(0));
    assert!(push(&p, 5).unwrap());
    let r = p.take().unwrap();
    assert!(pointers.contains(&(r.bytes().as_ptr() as usize)));
    assert_eq!(r.timestamp(), at(5));
    p.close();
    assert_eq!(reads[0].bytes(), vec![2; 384]);
    assert!(p.take().is_none());
}
#[test]
fn latest_replaces_older_ready_data_and_never_copies_before_arm_or_after_close() {
    let p = pool();
    assert!(!p.fill(at(0), |_| panic!("not armed")).unwrap());
    p.arm().unwrap();
    push(&p, 1).unwrap();
    push(&p, 2).unwrap();
    let read = p.take().unwrap();
    assert_eq!(read.timestamp(), at(2));
    assert_eq!(read.bytes(), vec![2; 384]);
    assert!(p.take().is_none());
    p.close();
    assert!(!p.fill(at(3), |_| panic!("closed")).unwrap());
}
#[test]
fn close_during_copy_prevents_publish_and_fences_late_callbacks() {
    let p = pool();
    p.arm().unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let q = p.clone();
    let worker = thread::spawn(move || {
        q.fill(at(1), |out| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            out.fill(9);
            Ok(Color::Unknown)
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    p.close();
    release_tx.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), Ok(false));
    assert!(p.take().is_none());
    assert!(!push(&p, 2).unwrap());
}
#[test]
fn concurrent_callbacks_cannot_publish_out_of_order_or_cross_pool_identity() {
    let p = pool();
    p.arm().unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let q = p.clone();
    let worker = thread::spawn(move || {
        q.fill(at(1), |_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(Color::Unknown)
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(push(&p, 2), Err(Error::State));
    release_tx.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), Ok(false));
    assert!(p.take().is_none());
    let next = pool();
    next.arm().unwrap();
    assert!(push(&next, 1).unwrap());
    assert!(!push(&p, 3).unwrap());
    assert_eq!(next.take().unwrap().timestamp(), at(1));
}
#[test]
fn copy_failure_and_panic_return_owned_buffers_and_can_only_end_the_pool() {
    let p = pool();
    p.arm().unwrap();
    assert_eq!(p.fill(at(1), |_| Err(Error::Format)), Err(Error::Format));
    assert!(p.take().is_none());
    assert_eq!(p.health(Instant::now()), Err(Error::Format));
    let p = pool();
    p.arm().unwrap();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || p.fill(at(1), |_| panic!("synthetic copy unwind"))
        ))
        .is_err()
    );
    // The delegate catches this boundary and marks the exact old pool failed.
    p.fail(Error::State);
    assert_eq!(p.health(Instant::now()), Err(Error::State));
    assert!(p.take().is_none());
}

#[derive(Default)]
struct Shared {
    callback: Mutex<Option<Callback>>,
    events: Mutex<Vec<(&'static str, thread::ThreadId)>>,
    fault: AtomicBool,
    mode: usize,
    checks: AtomicUsize,
    stop_entered: Mutex<Option<mpsc::Sender<()>>>,
    stop_release: Mutex<Option<mpsc::Receiver<()>>>,
    drops: AtomicUsize,
}
struct Fake(Arc<Shared>);
impl Shared {
    fn event(&self, name: &'static str) {
        self.events
            .lock()
            .unwrap()
            .push((name, thread::current().id()));
    }
    fn callback(&self) -> Callback {
        self.callback.lock().unwrap().as_ref().unwrap().clone()
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.0.event("drop");
        self.0.drops.fetch_add(1, Ordering::AcqRel);
    }
}
impl Registration for Fake {
    fn prepare(&mut self, id: &str, _: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "chosen-camera");
        self.0.event("prepare");
        *self.0.callback.lock().unwrap() = Some(callback);
        if self.0.mode == 1 {
            Err(Error::Permission)
        } else {
            Ok(())
        }
    }
    fn check(&mut self) -> Result<()> {
        self.0.event("check");
        let n = self.0.checks.fetch_add(1, Ordering::AcqRel);
        if self.0.fault.load(Ordering::Acquire)
            || (self.0.mode == 2 && n == 0)
            || (self.0.mode == 4 && n == 1)
        {
            Err(Error::Changed)
        } else {
            Ok(())
        }
    }
    fn start(&mut self) -> Result<()> {
        self.0.event("start");
        assert!(
            !self
                .0
                .callback()
                .fill(at(0), |_| panic!("frame during start must be discarded"))
                .unwrap()
        );
        if self.0.mode == 3 {
            Err(Error::Format)
        } else {
            Ok(())
        }
    }
    fn stop(&mut self) -> Result<()> {
        self.0.event("stop");
        if let Some(tx) = self.0.stop_entered.lock().unwrap().take() {
            tx.send(()).unwrap();
        }
        if let Some(rx) = self.0.stop_release.lock().unwrap().take() {
            rx.recv_timeout(Duration::from_secs(3))
                .map_err(|_| Error::State)?;
        }
        if self.0.mode == 5 {
            return Err(Error::State);
        }
        if self.0.mode == 7 {
            panic!("synthetic native stop unwind");
        }
        Ok(())
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.event("detach-drain");
        if self.0.mode == 6 {
            Err(Error::State)
        } else {
            Ok(())
        }
    }
}
fn spawn(shared: Arc<Shared>, occupied: Arc<AtomicBool>) -> Owner {
    Owner::spawn_with("chosen-camera".into(), settings(), occupied, move || {
        Fake(shared)
    })
    .unwrap()
}
fn running(owner: &Owner) {
    wait(|| owner.phase() == Phase::Running);
}
fn deliver(callback: &Callback, at: Time, byte: u8) {
    // Production callbacks may drop rather than wait for a contended pool.
    wait(|| {
        callback
            .fill(at, |out| {
                out.fill(byte);
                Ok(Color::Unknown)
            })
            .unwrap()
    });
}
#[test]
fn owned_thread_prepares_checks_starts_and_retires_native_objects_in_order() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let main = thread::current().id();
    let mut owner = spawn(shared.clone(), occupied.clone());
    running(&owner);
    let callback = shared.callback();
    deliver(&callback, at(1), 42);
    let read = owner.latest().unwrap();
    assert_eq!(read.bytes(), vec![42; 384]);
    assert_eq!(read.timestamp(), at(1));
    assert_eq!(owner.join(), Ok(()));
    assert_eq!(owner.join(), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(shared.drops.load(Ordering::Acquire), 1);
    assert_eq!(owner.phase(), Phase::Ended(Ok(())));
    let events = shared.events.lock().unwrap();
    let names = events.iter().map(|e| e.0).collect::<Vec<_>>();
    assert_eq!(&names[..4], &["prepare", "check", "start", "check"]);
    assert_eq!(&names[names.len() - 3..], &["stop", "detach-drain", "drop"]);
    assert!(events.iter().all(|e| e.1 != main && e.1 == events[0].1));
    assert!(
        !callback
            .fill(at(2), |_| panic!("retired native callback"))
            .unwrap()
    );
    assert_eq!(read.bytes(), vec![42; 384]);
}
#[test]
fn failed_prepare_check_start_and_post_start_check_all_retire_partial_ownership() {
    for mode in 1..=4 {
        let shared = Arc::new(Shared {
            mode,
            ..Shared::default()
        });
        let occupied = Arc::new(AtomicBool::new(false));
        let mut owner = spawn(shared.clone(), occupied.clone());
        wait(|| owner.is_finished());
        assert!(owner.join().is_err());
        assert!(!occupied.load(Ordering::Acquire));
        assert_eq!(shared.drops.load(Ordering::Acquire), 1);
        assert!(owner.latest().is_none());
        let names = shared
            .events
            .lock()
            .unwrap()
            .iter()
            .map(|e| e.0)
            .collect::<Vec<_>>();
        assert_eq!(&names[names.len() - 3..], &["stop", "detach-drain", "drop"]);
    }
}
#[test]
fn process_slot_waits_for_native_stop_and_for_the_actual_thread_join() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        stop_entered: Mutex::new(Some(entered_tx)),
        stop_release: Mutex::new(Some(release_rx)),
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = spawn(shared.clone(), occupied.clone());
    running(&owner);
    owner.request_stop();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!owner.is_finished());
    assert!(occupied.load(Ordering::Acquire));
    assert!(matches!(
        Owner::spawn_with(
            "chosen-camera".into(),
            settings(),
            occupied.clone(),
            || -> Fake { panic!("occupied slot must not construct") }
        ),
        Err(Error::Busy)
    ));
    release_tx.send(()).unwrap();
    wait(|| owner.is_finished());
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(shared.drops.load(Ordering::Acquire), 1);
    assert_eq!(owner.join(), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn owner_drop_waits_for_native_stop_before_releasing_the_process_slot() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        stop_entered: Mutex::new(Some(entered_tx)),
        stop_release: Mutex::new(Some(release_rx)),
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let owner = spawn(shared, occupied.clone());
    running(&owner);
    let closer = thread::spawn(move || drop(owner));
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!closer.is_finished());
    assert!(occupied.load(Ordering::Acquire));
    release_tx.send(()).unwrap();
    closer.join().unwrap();
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn unknown_stop_drain_or_thread_outcome_keeps_native_and_process_authority() {
    for mode in [5, 6, 7] {
        let shared = Arc::new(Shared {
            mode,
            ..Shared::default()
        });
        let occupied = Arc::new(AtomicBool::new(false));
        let mut owner = spawn(shared.clone(), occupied.clone());
        running(&owner);
        assert!(owner.join().is_err());
        assert!(occupied.load(Ordering::Acquire));
        assert_eq!(shared.drops.load(Ordering::Acquire), 0);
        assert!(owner.latest().is_none());
        assert!(
            !shared
                .callback()
                .fill(at(1), |_| panic!("retained stale callback"))
                .unwrap()
        );
    }
}
#[test]
fn observed_device_permission_or_format_failure_ends_without_reopening() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = spawn(shared.clone(), occupied);
    running(&owner);
    shared.fault.store(true, Ordering::Release);
    wait(|| owner.is_finished());
    assert_eq!(owner.join(), Err(Error::Changed));
    assert_eq!(shared.drops.load(Ordering::Acquire), 1);
    let shared = Arc::new(Shared::default());
    let mut owner = spawn(shared.clone(), Arc::new(AtomicBool::new(false)));
    running(&owner);
    let callback = shared.callback();
    deliver(&callback, at(2), 0);
    wait(|| match callback.fill(at(1), |_| Ok(Color::Unknown)) {
        Err(Error::Time) => true,
        Ok(false) => false,
        other => panic!("unexpected timestamp admission: {other:?}"),
    });
    wait(|| owner.is_finished());
    assert_eq!(owner.join(), Err(Error::Time));
}
