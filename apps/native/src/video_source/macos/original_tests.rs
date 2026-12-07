use super::super::{Color, Error as SourceError, Observer, Source, State, Transfer};
use super::*;
use crate::video_worker::macos_camera::tests::{InputProbe, persist_prefix};
use localtake_native_core::{PreparedTake, RecorderTake, SessionClock, StartedTake, StoppedTake};
use std::sync::{atomic::AtomicUsize, mpsc};
pub(crate) fn plans(lead: u64) -> (PreparedTake, StartedTake, StoppedTake) {
    plans_with_span(lead, 1000)
}
pub(crate) fn plans_with_span(lead: u64, span: u64) -> (PreparedTake, StartedTake, StoppedTake) {
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-mac-original-clock");
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms();
        let t = clock.probe(now).unwrap();
        assert!(clock.accept(
            t,
            now + 100.,
            now + 100.,
            now,
            "synthetic-mac-original-clock"
        ));
    }
    let participant = uuid::Uuid::new_v4();
    let mut take = RecorderTake {
        id: uuid::Uuid::new_v4(),
        command_id: uuid::Uuid::new_v4(),
        created_at: "2026-11-09T09:00:00.000Z".into(),
        phase: "preparing".into(),
        participants: vec![participant],
        ready: vec![],
        excluded: Default::default(),
        start_at: None,
        stop_at: None,
        markers: Vec::new(),
    };
    let plan = clock
        .prepare_take(uuid::Uuid::new_v4(), participant, take.clone())
        .unwrap();
    take.phase = "recording".into();
    take.ready.push(participant);
    take.start_at = Some(clock.now_ms() + 100. + lead as f64);
    let start = plan.start(&take, &clock).unwrap();
    let stop = start
        .stop(take.id, start.server_start_ms() + span as f64, &clock)
        .unwrap();
    (plan, start, stop)
}
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn duration() -> Time {
    Time {
        value: 1,
        scale: 30,
        flags: 1,
        epoch: 0,
    }
}
pub(crate) fn fact(origin: Instant, local: u64, raw: Time, width: u64) -> Stamp {
    let before = Instant::now();
    let elapsed = before.duration_since(origin).as_nanos() as i64;
    let host = |value| Time {
        value,
        scale: 1_000_000_000,
        flags: 1,
        epoch: 0,
    };
    let anchor = clock::Anchor::new(
        origin,
        before,
        host(100_000_000_000 + elapsed),
        before + Duration::from_nanos(width),
    )
    .unwrap();
    anchor
        .map(
            raw,
            clock::Relation {
                rate: 1.,
                source_anchor: raw,
                host_anchor: host(100_000_000_000 + local as i64),
            },
            before + Duration::from_nanos(width),
        )
        .unwrap_or_else(|error| {
            panic!(
                "synthetic clock map rejected: error={error:?} planned_ns={local} observed_ns={elapsed} bracket_width_ns={width} age_ns={} raw={raw:?}",
                i128::from(elapsed) - i128::from(local)
            )
        })
}
fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < end, "synthetic ordered-source deadline");
        thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Default)]
struct Shared {
    callback: Mutex<Option<Callback>>,
    starts: AtomicUsize,
    checks: AtomicUsize,
    stops: AtomicUsize,
    drains: AtomicUsize,
    changed: AtomicBool,
    mode: usize,
    entered: Mutex<Option<mpsc::Sender<()>>>,
    release: Mutex<Option<mpsc::Receiver<()>>>,
    check_gate: Mutex<Option<(mpsc::Sender<Instant>, mpsc::Receiver<()>)>>,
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
impl Registration for Fake {
    fn prepare(&mut self, id: &str, _: Layout, cb: Callback) -> Result<()> {
        assert_eq!(id, "explicit-original-camera");
        assert!(cb.original());
        *self.0.callback.lock().unwrap() = Some(cb);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        if let Some((entered, release)) = self.0.check_gate.lock().unwrap().take() {
            entered.send(Instant::now()).unwrap();
            release
                .recv_timeout(Duration::from_secs(3))
                .map_err(|_| Error::State)?;
        }
        self.0.checks.fetch_add(1, Ordering::AcqRel);
        if self.0.changed.load(Ordering::Acquire) {
            Err(Error::Changed)
        } else {
            Ok(())
        }
    }
    fn start(&mut self) -> Result<()> {
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        if self.0.mode == 4 {
            self.0.callback().dropped();
        }
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stops.fetch_add(1, Ordering::AcqRel);
        if self.0.mode == 5 {
            self.0.callback().dropped();
        }
        if let Some(tx) = self.0.entered.lock().unwrap().take() {
            tx.send(()).unwrap();
        }
        if let Some(rx) = self.0.release.lock().unwrap().take() {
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
fn spawn(
    shared: Arc<Shared>,
    occupied: Arc<AtomicBool>,
    lead: u64,
) -> (
    Source,
    tokio::sync::watch::Receiver<State>,
    InputProbe,
    PreparedTake,
    StartedTake,
    StoppedTake,
) {
    let (plan, start, stop) = plans(lead);
    let probe = InputProbe::new(&plan, settings());
    let (source, state) = Source::spawn(plan.clone(), settings(), probe.input(), move |control| {
        original::run(control, move |wake| {
            Owner::prepare_original_with(
                "explicit-original-camera".into(),
                settings(),
                occupied,
                move || Fake(shared),
                wake,
            )
        })
    })
    .unwrap();
    wait(|| *state.borrow() == State::Prepared);
    (source, state, probe, plan, start, stop)
}
fn ended(state: &tokio::sync::watch::Receiver<State>) -> super::super::Result<()> {
    wait(|| matches!(*state.borrow(), State::Ended(_)));
    match *state.borrow() {
        State::Ended(r) => r,
        _ => unreachable!(),
    }
}
fn emit(
    shared: &Shared,
    origin: Instant,
    at: u64,
    index: u64,
    d: Time,
    color: Color,
) -> Result<bool> {
    if let Some(wait) = Duration::from_nanos(at).checked_sub(origin.elapsed()) {
        thread::sleep(wait);
    }
    let stamp = fact(
        origin,
        at,
        Time {
            value: 60 + index as i64,
            scale: 30,
            flags: 1,
            epoch: 0,
        },
        0,
    );
    shared.callback().fill_original(stamp, d, |b| {
        b.fill(10 + index as u8);
        Ok(color)
    })
}
fn color() -> Color {
    Color::Bt709Limited(Transfer::Bt709)
}
#[test]
fn prepared_original_has_no_polling_or_sdk_start_and_can_close_without_start() {
    let s = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, p, _, _, _) = spawn(s.clone(), occupied.clone(), 60);
    let checks = s.checks.load(Ordering::Acquire);
    thread::sleep(Duration::from_millis(25));
    assert_eq!(s.starts.load(Ordering::Acquire), 0);
    assert_eq!(s.checks.load(Ordering::Acquire), checks);
    assert!(p.open());
    drop(source);
    assert_eq!(ended(&state), Ok(()));
    assert!(!p.open());
    assert_eq!(p.fault(), None);
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(s.drains.load(Ordering::Acquire), 1);
}
#[test]
fn scheduled_original_start_rejects_foreign_token_and_never_starts_hardware_early() {
    let s = Arc::new(Shared::default());
    let (source, state, p, _, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 250);
    let (_, other, _) = plans(0);
    assert_eq!(source.start(other), Err(SourceError::Input));
    assert_eq!(p.fault(), None);
    p.start(start.clone());
    let checks = s.checks.load(Ordering::Acquire);
    let deadline =
        start.prepared().origin() + Duration::from_secs_f64(start.local_start_ms() / 1000.);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *s.check_gate.lock().unwrap() = Some((entered_tx, release_rx));
    source.start(start).unwrap();
    // Observe the real preflight boundary instead of assuming the test thread
    // returns within a fixed fraction of the scheduled start delay.
    let entered = entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(entered >= deadline);
    thread::sleep(Duration::from_millis(25));
    assert_eq!(s.starts.load(Ordering::Acquire), 0);
    assert_eq!(s.checks.load(Ordering::Acquire), checks);
    source.request_close();
    wait(|| matches!(s.callback().0.phase(), Phase::Closing | Phase::Ended(_)));
    release_tx.send(()).unwrap();
    drop(source);
    assert_eq!(ended(&state), Ok(()));
    assert!(!p.open());
    assert_eq!(s.starts.load(Ordering::Acquire), 0);
}
#[test]
fn actual_original_source_delivers_ordered_nv12_to_worker_and_reopens_persisted_provenance() {
    let s = Arc::new(Shared::default());
    let (source, state, p, plan, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 30);
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    let base = plan.origin().elapsed().as_nanos() as u64 + 1_000_000;
    for i in 0..3 {
        assert!(
            emit(
                &s,
                plan.origin(),
                base + i * 1_000_000_000 / 30,
                i,
                duration(),
                color()
            )
            .unwrap()
        );
    }
    wait(|| p.pictures().len() >= 2);
    drop(source);
    assert_eq!(ended(&state), Ok(()));
    assert_eq!(p.fault(), None);
    assert!(!p.open());
    let pictures = p.pictures();
    assert_eq!(pictures.len(), 3);
    for (i, pic) in pictures.iter().enumerate() {
        assert_eq!(pic.origin.sequence, i as u64 + 1);
        assert_eq!(pic.origin.stamp.source().scale, 30);
        assert!(pic.bytes.iter().all(|b| *b == 10 + i as u8));
    }
    assert!(persist_prefix(&p, &plan));
}
#[test]
fn sdk_drop_terminates_source_but_seals_accepted_original_prefix_as_partial() {
    let s = Arc::new(Shared::default());
    let (source, state, p, plan, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 20);
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    let base = plan.origin().elapsed().as_nanos() as u64 + 1_000_000;
    for i in 0..2 {
        assert!(
            emit(
                &s,
                plan.origin(),
                base + i * 1_000_000_000 / 30,
                i,
                duration(),
                color()
            )
            .unwrap()
        );
    }
    wait(|| p.pictures().len() == 1);
    s.callback().dropped();
    assert_eq!(
        ended(&state),
        Err(SourceError::Worker(crate::video_worker::Error::Interrupted))
    );
    drop(source);
    assert_eq!(p.pictures().len(), 2);
    assert_eq!(p.fault(), Some(crate::video_worker::Error::Interrupted));
    assert!(!persist_prefix(&p, &plan));
}
struct HeldView {
    entered: Mutex<Option<mpsc::Sender<()>>>,
    release: Mutex<Option<mpsc::Receiver<()>>>,
}
impl Observer for HeldView {
    fn frame(&self, _: Settings, _: Color, _: u64, _: &[u8]) {
        if let Some(tx) = self.entered.lock().unwrap().take() {
            tx.send(()).unwrap();
        }
        if let Some(rx) = self.release.lock().unwrap().take() {
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
        }
    }
    fn close(&self) {}
}
#[test]
fn blocked_consumer_overflows_three_owned_slots_without_replacing_admitted_pictures() {
    let s = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, p, plan, start, _) = spawn(s.clone(), occupied.clone(), 20);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    source
        .observe(Arc::new(HeldView {
            entered: Mutex::new(Some(entered_tx)),
            release: Mutex::new(Some(release_rx)),
        }))
        .unwrap();
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    let base = plan.origin().elapsed().as_nanos() as u64 + 1_000_000;
    assert!(emit(&s, plan.origin(), base, 0, duration(), color()).unwrap());
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    for i in 1..3 {
        assert!(
            emit(
                &s,
                plan.origin(),
                base + i * 1_000_000_000 / 30,
                i,
                duration(),
                color()
            )
            .unwrap()
        );
    }
    assert!(
        !emit(
            &s,
            plan.origin(),
            base + 100_000_000,
            3,
            duration(),
            color()
        )
        .unwrap()
    );
    assert!(occupied.load(Ordering::Acquire));
    release_tx.send(()).unwrap();
    assert_eq!(
        ended(&state),
        Err(SourceError::Worker(crate::video_worker::Error::Interrupted))
    );
    drop(source);
    assert_eq!(p.pictures().len(), 3);
    assert!(!occupied.load(Ordering::Acquire));
    assert!(!persist_prefix(&p, &plan));
}
#[test]
fn missing_sdk_duration_wrong_duration_or_color_cannot_reach_original_worker() {
    for mode in 0..3 {
        let s = Arc::new(Shared::default());
        let (source, state, p, plan, start, _) =
            spawn(s.clone(), Arc::new(AtomicBool::new(false)), 20);
        p.start(start.clone());
        source.start(start).unwrap();
        s.running();
        let at = plan.origin().elapsed().as_nanos() as u64;
        if mode == 0 {
            let stamp = fact(
                plan.origin(),
                at,
                Time {
                    value: 60,
                    scale: 30,
                    flags: 1,
                    epoch: 0,
                },
                0,
            );
            s.callback()
                .fill_timed(stamp, |b| {
                    b.fill(0);
                    Ok(color())
                })
                .unwrap();
        } else {
            // Once a picture is admitted, a wrong duration or color is terminal
            // (before that, see the warm-up test below).
            assert!(emit(&s, plan.origin(), at, 0, duration(), color()).unwrap());
            let d = if mode == 1 {
                Time {
                    value: 1,
                    scale: 60,
                    ..duration()
                }
            } else {
                duration()
            };
            assert!(
                emit(
                    &s,
                    plan.origin(),
                    at + 1_000_000_000 / 30,
                    1,
                    d,
                    if mode == 2 { Color::Unknown } else { color() }
                )
                .unwrap()
            );
        }
        assert_eq!(
            ended(&state),
            Err(if mode == 0 {
                SourceError::Timestamp
            } else {
                SourceError::Input
            })
        );
        drop(source);
        assert!(p.pictures().len() <= 1);
        assert!(p.fault().is_some());
    }
}
#[test]
fn startup_pictures_with_srgb_tag_or_odd_duration_are_skipped_before_the_first_picture() {
    // MacBook Air camera, 01.12.: after startRunning the first pictures carry
    // an sRGB transfer tag and 1/60 s, then 709 with 3333/100000 s.
    let s = Arc::new(Shared::default());
    let (source, state, p, plan, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 20);
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    let base = plan.origin().elapsed().as_nanos() as u64 + 1_000_000;
    let warmup = Time {
        value: 1,
        scale: 60,
        ..duration()
    };
    let rounded = Time {
        value: 3333,
        scale: 100_000,
        flags: 3,
        ..duration()
    };
    assert!(
        emit(
            &s,
            plan.origin(),
            base,
            0,
            warmup,
            Color::Bt709Limited(Transfer::Srgb)
        )
        .unwrap()
    );
    for i in 1..4 {
        assert!(
            emit(
                &s,
                plan.origin(),
                base + i * 1_000_000_000 / 30,
                i,
                rounded,
                color()
            )
            .unwrap()
        );
    }
    wait(|| p.pictures().len() >= 2);
    drop(source);
    assert_eq!(ended(&state), Ok(()));
    assert_eq!(p.fault(), None);
    let pictures = p.pictures();
    assert_eq!(pictures.len(), 3);
    for (i, pic) in pictures.iter().enumerate() {
        assert!(pic.bytes.iter().all(|b| *b == 11 + i as u8));
    }
}
#[test]
fn missing_picture_in_raw_pts_is_terminal_and_keeps_the_valid_pending_picture() {
    let s = Arc::new(Shared::default());
    let (source, state, p, plan, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 20);
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    let base = plan.origin().elapsed().as_nanos() as u64 + 1_000_000;
    assert!(emit(&s, plan.origin(), base, 0, duration(), color()).unwrap());
    assert!(
        emit(
            &s,
            plan.origin(),
            base + 2_000_000_000 / 30,
            2,
            duration(),
            color()
        )
        .unwrap()
    );
    assert_eq!(ended(&state), Err(SourceError::Timestamp));
    drop(source);
    assert_eq!(p.pictures().len(), 1);
    assert!(!persist_prefix(&p, &plan));
}
#[test]
fn startup_sdk_drop_before_clock_binding_cannot_fabricate_complete_originals() {
    let s = Arc::new(Shared {
        mode: 4,
        ..Default::default()
    });
    let (source, state, p, _, start, _) = spawn(s, Arc::new(AtomicBool::new(false)), 20);
    p.start(start.clone());
    source.start(start).unwrap();
    assert_eq!(
        ended(&state),
        Err(SourceError::Worker(crate::video_worker::Error::Interrupted))
    );
    drop(source);
    assert!(p.pictures().is_empty());
    assert!(p.fault().is_some());
}
#[test]
fn device_change_before_scheduled_start_fails_worker_without_starting_sdk() {
    let s = Arc::new(Shared::default());
    let (source, state, p, _, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 20);
    s.changed.store(true, Ordering::Release);
    p.start(start.clone());
    source.start(start).unwrap();
    assert_eq!(ended(&state), Err(SourceError::Unavailable));
    drop(source);
    assert_eq!(s.starts.load(Ordering::Acquire), 0);
    assert!(p.fault().is_some());
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_original_close_keeps_source_worker_barrier_and_actual_device_join() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let s = Arc::new(Shared {
        entered: Mutex::new(Some(entered_tx)),
        release: Mutex::new(Some(release_rx)),
        ..Default::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, p, _, start, stop) = spawn(s.clone(), occupied.clone(), 20);
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    source.request_close();
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(15), source.close())
            .await
            .is_err()
    );
    assert!(p.open());
    assert!(occupied.load(Ordering::Acquire));
    release_tx.send(()).unwrap();
    source.close().await.unwrap();
    assert_eq!(ended(&state), Ok(()));
    assert!(!p.open());
    assert!(!occupied.load(Ordering::Acquire));
    p.input().stop(stop).unwrap();
}
#[test]
fn uncertain_native_retirement_keeps_device_authority_and_marks_original_worker_failed() {
    let s = Arc::new(Shared {
        mode: 3,
        ..Default::default()
    });
    let occupied = Arc::new(AtomicBool::new(false));
    let (source, state, p, _, _, _) = spawn(s, occupied.clone(), 20);
    drop(source);
    assert_eq!(ended(&state), Err(SourceError::Thread));
    assert!(occupied.load(Ordering::Acquire));
    assert!(p.fault().is_some());
    assert!(!p.open());
}
#[test]
fn sdk_drop_reported_only_during_stop_still_marks_saved_prefix_partial() {
    let s = Arc::new(Shared {
        mode: 5,
        ..Default::default()
    });
    let (source, state, p, plan, start, _) = spawn(s.clone(), Arc::new(AtomicBool::new(false)), 20);
    let (entered_tx, entered_rx) = mpsc::channel();
    source
        .observe(Arc::new(HeldView {
            entered: Mutex::new(Some(entered_tx)),
            release: Mutex::new(None),
        }))
        .unwrap();
    p.start(start.clone());
    source.start(start).unwrap();
    s.running();
    let at = plan.origin().elapsed().as_nanos() as u64 + 1_000_000;
    assert!(emit(&s, plan.origin(), at, 0, duration(), color()).unwrap());
    // Wait for Source to hold the picture before close. SDK stop alone emits
    // the loss; the ordinary admission fence has already been closed by then.
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    drop(source);
    assert_eq!(
        ended(&state),
        Err(SourceError::Worker(crate::video_worker::Error::Interrupted))
    );
    assert_eq!(p.pictures().len(), 1);
    assert!(!persist_prefix(&p, &plan));
}
