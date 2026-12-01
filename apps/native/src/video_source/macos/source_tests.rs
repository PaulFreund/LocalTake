use super::super::{
    Capture, Color, Control, Error as SourceError, Mailbox, Observer, Source, State, Transfer,
};
use super::*;
use std::sync::{atomic::AtomicUsize, mpsc};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < end, "synthetic source deadline");
        thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Default)]
struct Shared {
    callback: Mutex<Option<Callback>>,
    prepares: AtomicUsize,
    checks: AtomicUsize,
    starts: AtomicUsize,
    stops: AtomicUsize,
    drains: AtomicUsize,
    drops: AtomicUsize,
    fault: AtomicBool,
    mode: usize,
    stop_entered: Mutex<Option<mpsc::Sender<()>>>,
    stop_release: Mutex<Option<mpsc::Receiver<()>>>,
}
impl Shared {
    fn callback(&self) -> Callback {
        self.callback.lock().unwrap().as_ref().unwrap().clone()
    }
    fn running(&self) {
        wait(|| self.callback().0.phase() == Phase::Running);
    }
}
struct Fake(Arc<Shared>);
impl Drop for Fake {
    fn drop(&mut self) {
        self.0.drops.fetch_add(1, Ordering::AcqRel);
    }
}
impl Registration for Fake {
    fn prepare(&mut self, id: &str, _: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "explicit-camera");
        self.0.prepares.fetch_add(1, Ordering::AcqRel);
        *self.0.callback.lock().unwrap() = Some(callback);
        if self.0.mode == 1 {
            Err(Error::Permission)
        } else {
            Ok(())
        }
    }
    fn check(&mut self) -> Result<()> {
        self.0.checks.fetch_add(1, Ordering::AcqRel);
        if self.0.fault.load(Ordering::Acquire) {
            Err(Error::Changed)
        } else {
            Ok(())
        }
    }
    fn start(&mut self) -> Result<()> {
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        if self.0.mode == 2 {
            Err(Error::Format)
        } else {
            Ok(())
        }
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stops.fetch_add(1, Ordering::AcqRel);
        if let Some(tx) = self.0.stop_entered.lock().unwrap().take() {
            tx.send(()).unwrap();
        }
        if let Some(rx) = self.0.stop_release.lock().unwrap().take() {
            rx.recv_timeout(Duration::from_secs(3))
                .map_err(|_| Error::State)?;
        }
        if self.0.mode == 3 {
            Err(Error::State)
        } else {
            Ok(())
        }
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.drains.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
fn owner(
    shared: Arc<Shared>,
    occupied: Arc<AtomicBool>,
    settings: Settings,
    wake: Wake,
) -> Result<Owner> {
    Owner::prepare_with(
        "explicit-camera".into(),
        settings,
        occupied,
        move || Fake(shared),
        wake,
    )
}
fn spawn(
    shared: Arc<Shared>,
    occupied: Arc<AtomicBool>,
    native_settings: Settings,
) -> (Source, tokio::sync::watch::Receiver<State>, Instant) {
    let origin = Instant::now() - Duration::from_secs(1);
    let (source, state) = Source::spawn_live(origin, settings(), move |control| {
        source::run(control, move |wake| {
            owner(shared, occupied, native_settings, wake)
        })
    })
    .unwrap();
    (source, state, origin)
}
fn ready(state: &tokio::sync::watch::Receiver<State>) {
    wait(|| *state.borrow() == State::Prepared);
}
fn ended(state: &tokio::sync::watch::Receiver<State>) -> super::super::Result<()> {
    wait(|| matches!(*state.borrow(), State::Ended(_)));
    match *state.borrow() {
        State::Ended(result) => result,
        _ => unreachable!(),
    }
}
#[derive(Default)]
struct Observed {
    frames: Vec<(Settings, Color, u64, Vec<u8>)>,
    closed: bool,
    closes: usize,
}
#[derive(Default)]
struct View(Mutex<Observed>);
impl Observer for View {
    fn frame(&self, s: Settings, c: Color, at: u64, bytes: &[u8]) {
        let mut view = self.0.lock().unwrap();
        assert!(!view.closed, "frame after observer close");
        view.frames.push((s, c, at, bytes.to_vec()));
    }
    fn close(&self) {
        let mut view = self.0.lock().unwrap();
        view.closed = true;
        view.closes += 1;
    }
}
fn time(value: i64) -> Time {
    Time {
        value,
        scale: 1_000_000_000,
        flags: 1,
        epoch: 0,
    }
}
fn stamp(origin: Instant, target: u64, width: u64) -> Stamp {
    let before = Instant::now();
    let elapsed = before.duration_since(origin).as_nanos() as i64;
    let anchor = clock::Anchor::new(
        origin,
        before,
        time(100_000_000_000 + elapsed),
        before + Duration::from_nanos(width),
    )
    .unwrap();
    anchor
        .map(
            time(20_000_000_000 + target as i64),
            clock::Relation {
                rate: 1.,
                source_anchor: time(20_000_000_000),
                host_anchor: time(100_000_000_000),
            },
            before + Duration::from_nanos(width),
        )
        .unwrap()
}
fn emit(shared: &Shared, origin: Instant, color: Color, byte: u8) {
    let stamp = stamp(origin, origin.elapsed().as_nanos() as u64, 0);
    wait(|| {
        shared
            .callback()
            .fill_timed(stamp, |out| {
                out.fill(byte);
                Ok(color)
            })
            .unwrap()
    });
}
fn color() -> Color {
    Color::Bt709Limited(Transfer::Bt709)
}
#[test]
fn deferred_owner_waits_without_prepared_polling_and_checks_again_after_start() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = owner(
        shared.clone(),
        occupied.clone(),
        settings(),
        Arc::new(|| {}),
    )
    .unwrap();
    wait(|| owner.phase() == Phase::Prepared);
    let checks = shared.checks.load(Ordering::Acquire);
    thread::sleep(Duration::from_millis(20));
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.checks.load(Ordering::Acquire), checks);
    owner.start().unwrap();
    shared.running();
    assert!(owner.start().is_err());
    assert!(shared.checks.load(Ordering::Acquire) > checks);
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(owner.join(), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn prepared_source_close_never_starts_sdk_or_publishes_a_frame() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, origin) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert!(
        !shared
            .callback()
            .fill_timed(
                stamp(origin, origin.elapsed().as_nanos() as u64, 0),
                |_| panic!("prepared callback must not copy")
            )
            .unwrap()
    );
    drop(source);
    assert_eq!(ended(&state), Ok(()));
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn source_requires_explicit_distinct_start_and_borrows_exact_qualified_frame() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, origin) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    let view = Arc::new(View::default());
    assert!(view.0.lock().unwrap().frames.is_empty());
    source.start_live(view.clone()).unwrap();
    assert!(source.start_live(view.clone()).is_err());
    shared.running();
    emit(&shared, origin, color(), 37);
    wait(|| view.0.lock().unwrap().frames.len() == 1);
    let frame = view.0.lock().unwrap().frames[0].clone();
    assert!(frame.0 == settings());
    assert_eq!(frame.1, color());
    assert_eq!(frame.3, vec![37; 384]);
    assert!(frame.2 >= 1_000_000);
    drop(source);
    assert_eq!(ended(&state), Ok(()));
    let view = view.0.lock().unwrap();
    assert!(view.closed);
    assert_eq!(view.closes, 1);
    assert_eq!(shared.starts.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn permission_or_format_change_during_prepared_wait_prevents_sdk_start() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, _) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    shared.fault.store(true, Ordering::Release);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    assert_eq!(ended(&state), Err(SourceError::Unavailable));
    drop(source);
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert!(view.0.lock().unwrap().closed);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn failed_native_preparation_ends_source_without_publishing_prepared() {
    let shared = Arc::new(Shared {
        mode: 1,
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, _) = spawn(shared.clone(), occupied.clone(), settings());
    assert_eq!(ended(&state), Err(SourceError::Unavailable));
    drop(source);
    assert_eq!(shared.prepares.load(Ordering::Acquire), 1);
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.drops.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn prepared_callback_failure_wakes_source_and_retires_without_sdk_start() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, _) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    shared.callback().fail(Error::Time);
    assert_eq!(ended(&state), Err(SourceError::Timestamp));
    drop(source);
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn failed_native_start_closes_the_actual_source_and_observer() {
    let shared = Arc::new(Shared {
        mode: 2,
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, _) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    assert_eq!(ended(&state), Err(SourceError::Input));
    drop(source);
    assert_eq!(shared.starts.load(Ordering::Acquire), 1);
    assert!(view.0.lock().unwrap().frames.is_empty());
    assert!(view.0.lock().unwrap().closed);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn unstamped_frame_or_callback_clock_failure_cannot_reach_observer() {
    for native_fault in [false, true] {
        let shared = Arc::new(Shared::default());
        let occupied = Arc::new(AtomicBool::new(false));
        let (source, state, origin) = spawn(shared.clone(), occupied.clone(), settings());
        ready(&state);
        let view = Arc::new(View::default());
        source.start_live(view.clone()).unwrap();
        shared.running();
        if native_fault {
            shared.callback().fail(Error::Time);
        } else {
            // Live drops single frames from the future; a persistent fault
            // ends the source and names the failed check.
            for n in 0..60 {
                let at = time(20_000_000_000 + n * 33_000_000 + origin.elapsed().as_nanos() as i64);
                wait(|| {
                    shared
                        .callback()
                        .fill(at, |out| {
                            out.fill(7);
                            Ok(color())
                        })
                        .unwrap()
                });
            }
        }
        let end = ended(&state);
        if native_fault {
            assert_eq!(end, Err(SourceError::Timestamp));
        } else {
            // Either the drop limit names the check or the no-picture
            // watchdog ends first; never a delivered frame.
            assert!(
                matches!(
                    end,
                    Err(SourceError::Timeout)
                        | Err(SourceError::Platform("Kamera-Zeitstempel in der Zukunft", _))
                ),
                "{end:?}"
            );
        }
        drop(source);
        assert!(view.0.lock().unwrap().frames.is_empty());
        assert!(view.0.lock().unwrap().closed);
        assert!(!occupied.load(Ordering::Acquire));
    }
}
#[test]
fn unsupported_encoder_color_is_dropped_without_relabeling_or_delivery() {
    // 01.12.: the first MacBook pictures are tagged sRGB; the live picture
    // drops them and continues with the 709 stream instead of failing.
    for unsupported in [
        Color::Unknown,
        Color::Bt601Limited(Transfer::Bt709),
        Color::Bt709Limited(Transfer::Srgb),
        Color::Bt709Full(Transfer::Bt709),
    ] {
        let shared = Arc::new(Shared::default());
        let occupied = Arc::new(AtomicBool::new(false));
        let (source, state, origin) = spawn(shared.clone(), occupied.clone(), settings());
        ready(&state);
        let view = Arc::new(View::default());
        source.start_live(view.clone()).unwrap();
        shared.running();
        emit(&shared, origin, unsupported, 11);
        thread::sleep(Duration::from_millis(30));
        emit(&shared, origin, color(), 12);
        wait(|| !view.0.lock().unwrap().frames.is_empty());
        assert!(!matches!(*state.borrow(), State::Ended(_)));
        drop(source);
        let observed = view.0.lock().unwrap();
        assert!(
            observed
                .frames
                .iter()
                .all(|f| f.1 == color() && f.3[0] == 12)
        );
        assert!(!occupied.load(Ordering::Acquire));
    }
}
#[test]
fn actual_frame_dimensions_and_duration_must_match_control_settings() {
    for native_settings in [
        Settings {
            width: 32,
            ..settings()
        },
        Settings {
            height: 32,
            ..settings()
        },
        Settings {
            rate_num: 25,
            ..settings()
        },
    ] {
        let shared = Arc::new(Shared::default());
        let occupied = Arc::new(AtomicBool::new(false));
        let (source, state, origin) = spawn(shared.clone(), occupied.clone(), native_settings);
        ready(&state);
        let view = Arc::new(View::default());
        source.start_live(view.clone()).unwrap();
        shared.running();
        emit(&shared, origin, color(), 9);
        assert_eq!(ended(&state), Err(SourceError::Input));
        drop(source);
        assert!(view.0.lock().unwrap().frames.is_empty());
        assert!(!occupied.load(Ordering::Acquire));
    }
}
fn control(origin: Instant, view: Arc<View>) -> Control {
    let control = Control {
        mailbox: Arc::new(Mailbox::default()),
        plan: Capture::Live(origin),
        settings: settings(),
        updates: tokio::sync::watch::channel(State::Prepared).0,
    };
    control.mailbox.commands.lock().unwrap().observer = Some(view);
    control
}
#[test]
fn interval_crossing_start_is_skipped_midpoint_is_floored_and_collisions_fail() {
    let origin = Instant::now() - Duration::from_secs(1);
    let view = Arc::new(View::default());
    let control = control(origin, view.clone());
    let start_us = (origin.elapsed().as_nanos() as u64 + 50_000) / 1000;
    let mut delivery = source::Delivery {
        start_us,
        last_us: None,
        dropped: 0,
    };
    let pool = Pool::new(Layout::new(settings()).unwrap()).unwrap();
    pool.arm().unwrap();
    for (target, width, expected) in [
        (start_us * 1000 - 1000, 2000, Ok(false)),
        (start_us * 1000 + 100, 1800, Ok(true)),
        // A colliding live frame is dropped, not delivered and not fatal.
        (start_us * 1000 + 110, 1800, Ok(false)),
    ] {
        pool.fill_timed(stamp(origin, target, width), |out| {
            out.fill(17);
            Ok(color())
        })
        .unwrap();
        let read = pool.take().unwrap();
        assert_eq!(delivery.frame(&control, &read), expected);
    }
    let view = view.0.lock().unwrap();
    assert_eq!(view.frames.len(), 1);
    assert_eq!(view.frames[0].2, start_us + 1);
    assert_eq!(view.frames[0].3, vec![17; 384]);
}
#[tokio::test]
async fn cancelled_source_close_keeps_actual_native_join_and_slot_until_completion() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        stop_entered: Mutex::new(Some(entered_tx)),
        stop_release: Mutex::new(Some(release_rx)),
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, _) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    shared.running();
    source.request_close();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(view.0.lock().unwrap().closed);
    assert!(
        tokio::time::timeout(Duration::from_millis(20), source.close())
            .await
            .is_err()
    );
    assert!(occupied.load(Ordering::Acquire));
    assert!(!matches!(*state.borrow(), State::Ended(_)));
    release_tx.send(()).unwrap();
    assert_eq!(source.close().await, Ok(()));
    assert_eq!(ended(&state), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(shared.drops.load(Ordering::Acquire), 1);
}
#[test]
fn uncertain_native_retirement_has_priority_and_keeps_process_authority() {
    let shared = Arc::new(Shared {
        mode: 3,
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, origin) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    shared.running();
    emit(&shared, origin, Color::Unknown, 1);
    assert_eq!(ended(&state), Err(SourceError::Thread));
    drop(source);
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(shared.drains.load(Ordering::Acquire), 0);
    assert_eq!(shared.drops.load(Ordering::Acquire), 0);
    assert!(view.0.lock().unwrap().closed);
}
#[test]
fn dropping_source_waits_for_native_stop_and_does_not_reuse_its_slot() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        stop_entered: Mutex::new(Some(entered_tx)),
        stop_release: Mutex::new(Some(release_rx)),
        ..Shared::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, _) = spawn(shared.clone(), occupied.clone(), settings());
    ready(&state);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    shared.running();
    let closer = thread::spawn(move || drop(source));
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!closer.is_finished());
    assert!(occupied.load(Ordering::Acquire));
    assert!(view.0.lock().unwrap().closed);
    release_tx.send(()).unwrap();
    closer.join().unwrap();
    assert_eq!(ended(&state), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
    assert!(
        !shared
            .callback()
            .fill(time(22_000_000_000), |_| panic!("retired callback"))
            .unwrap()
    );
}
#[test]
fn stopped_control_never_constructs_a_native_owner() {
    let origin = Instant::now();
    let control = control(origin, Arc::new(View::default()));
    control.stop();
    assert_eq!(source::run(control, |_| panic!("already stopped")), Ok(()));
}
#[test]
fn producer_notification_panic_cannot_unwind_through_capture_or_retirement() {
    let pool = Pool::with_wake(
        Layout::new(settings()).unwrap(),
        Some(Arc::new(|| panic!("synthetic notification failure"))),
    )
    .unwrap();
    pool.prepare().unwrap();
    pool.arm().unwrap();
    let origin = Instant::now() - Duration::from_secs(1);
    assert!(
        pool.fill_timed(
            stamp(origin, origin.elapsed().as_nanos() as u64, 0),
            |out| {
                out.fill(5);
                Ok(color())
            }
        )
        .unwrap()
    );
    let read = pool.take().unwrap();
    assert_eq!(read.bytes(), vec![5; 384]);
    pool.close();
    assert_eq!(pool.phase(), Phase::Closing);
}
