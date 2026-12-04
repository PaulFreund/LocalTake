//! Original mode through the existing fake main-owned SDK, real source joiner,
//! strict non-Send codec fixture, encoded-store thread and hash-checked Archive.
#[path = "original_tests/observer_tests.rs"]
mod observer_tests;
#[path = "original_tests/preview_tests.rs"]
mod preview_tests;
#[path = "original_tests/static_tests.rs"]
mod static_tests;
use super::*;
use crate::{
    macos_screen::stream::original::OriginalConsent,
    video_encoder::macos::screen::session_fixture::Factory,
    video_worker::{self, Binding, Spec, Worker, macos_screen as writer},
};
use localtake_native_core::{
    PreparedTake, RecorderTake, SessionClock, StartedTake, StoppedTake,
    originals::{Archive, CaptureWindow, Completion, Kind, Recording, Report, SourceState, Track},
};
fn timing(
    lead: u64,
    span: u64,
) -> (
    PreparedTake,
    StartedTake,
    StoppedTake,
    SessionClock,
    RecorderTake,
) {
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-sck-original-source");
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms();
        let ticket = clock.probe(now).unwrap();
        assert!(clock.accept(
            ticket,
            now + 100.,
            now + 100.,
            now,
            "synthetic-sck-original-source"
        ));
    }
    let participant = uuid::Uuid::new_v4();
    let mut take = RecorderTake {
        id: uuid::Uuid::new_v4(),
        command_id: uuid::Uuid::new_v4(),
        created_at: "2026-11-09T19:00:00.000Z".into(),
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
    (plan, start, stop, clock, take)
}
fn plans(lead: u64, span: u64) -> (PreparedTake, StartedTake, StoppedTake) {
    let (plan, start, stop, ..) = timing(lead, span);
    (plan, start, stop)
}
struct Basic {
    worker: Worker,
    input: video_worker::Input,
    status: tokio::sync::watch::Receiver<video_worker::Status>,
    archive: Arc<Archive>,
    root: tempfile::TempDir,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    recording: Recording,
    track: Track,
    factory: Factory,
    clock: SessionClock,
    take: RecorderTake,
    span: u64,
}
impl Basic {
    fn new(span: u64) -> Self {
        let (plan, start, stop, clock, take) = timing(250, span);
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = Spec {
            participant_name: "Synthetic".into(),
            label: "Synthetic original source".into(),
            settings: settings(),
        };
        let (recording, track) = writer::metadata(&plan, &spec, 7).unwrap();
        let factory = Factory::new(settings());
        let (worker, input, status) = Worker::spawn_test_macos_screen_track(
            archive.clone(),
            plan.clone(),
            spec,
            Binding {
                recording: recording.clone(),
                track: track.clone(),
            },
            7,
            factory.clone(),
        )
        .unwrap();
        wait(|| status.borrow().state == video_worker::State::Prepared);
        Self {
            worker,
            input,
            status,
            archive,
            root,
            plan,
            start,
            stop,
            recording,
            track,
            factory,
            clock,
            take,
            span,
        }
    }
    fn reschedule(&mut self) {
        // Choose the test's recording window after its owners are prepared,
        // matching room readiness rather than racing synthetic preparation.
        self.take.start_at = Some(self.clock.now_ms() + 100. + 250.);
        self.start = self.plan.start(&self.take, &self.clock).unwrap();
        self.stop = self
            .start
            .stop(
                self.take.id,
                self.start.server_start_ms() + self.span as f64,
                &self.clock,
            )
            .unwrap();
    }
    fn stop_after_capture(&mut self) {
        self.stop_after_capture_with_lead(0.);
    }
    fn stop_after_capture_with_lead(&mut self, lead_ms: f64) {
        // This successful fixture issues its stop after its acquisitions, not
        // at a stale deadline chosen before native/worker preparation. Keep
        // the same authentic start and pinned affine room-clock mapping.
        // Retain the requested window while it is still ahead. If processing
        // has outlived it, issue stop now: do not add another whole window of
        // held presentations to a fixture that asserts acquisition counts.
        let local = self.stop.local_stop_ms().max(self.clock.now_ms() + lead_ms);
        let mapping = self.plan.clock();
        let server =
            mapping.local_ms + mapping.offset_ms + (local - mapping.local_ms) * mapping.drift;
        self.stop = self.start.stop(self.take.id, server, &self.clock).unwrap();
    }
    fn finish(&mut self, saved: bool, frames: u64) -> Report {
        let out = self.worker.close_blocking().unwrap();
        assert_eq!(out.status.frames, frames);
        assert_eq!(
            out.status.state,
            if saved {
                video_worker::State::Saved
            } else {
                video_worker::State::Partial
            }
        );
        assert!(out.report.is_none());
        let source = out.source.unwrap();
        assert_eq!(source.kind, Kind::Screen);
        assert_eq!(
            source.state,
            if saved {
                SourceState::Saved
            } else {
                SourceState::Partial
            }
        );
        assert!(source.warning.is_none());
        assert_eq!(self.factory.drops(), 1);
        let report = self
            .archive
            .finish(
                &self.recording,
                &Completion {
                    format_version: 1,
                    recording_id: self.recording.recording_id,
                    participant_id: self.recording.participant_id,
                    finished_at: "2026-11-09T19:10:00.000Z".into(),
                    sources: vec![source],
                    issues: out
                        .status
                        .error
                        .map(|e| vec![e.to_string()])
                        .unwrap_or_default(),
                    timing: Some(CaptureWindow {
                        start_ms: self.start.local_start_ms(),
                        stop_ms: self.stop.local_stop_ms(),
                    }),
                },
            )
            .unwrap();
        assert_eq!(report.complete, saved, "{:?}", report.issues);
        report
    }
}
fn probe(origin: Instant) -> Arc<Probe> {
    let shared = Shared::timed_at(91, plan(), origin);
    shared.lock().registered = true;
    Arc::new(Probe {
        shared,
        main: thread::current().id(),
        origin,
        starts: AtomicUsize::new(0),
        stops: AtomicUsize::new(0),
        disposed: AtomicUsize::new(0),
        hold_start: AtomicBool::new(false),
        hold_stop: AtomicBool::new(false),
        stop_error: AtomicBool::new(false),
        hold_retire: AtomicBool::new(false),
    })
}
struct H {
    source: Source<Fake>,
    control: Control,
    p: Arc<Probe>,
    b: Basic,
}
impl H {
    fn new(span: u64) -> Self {
        let mut b = Basic::new(span);
        let p = probe(b.plan.origin());
        let sdk = p.clone();
        let source = Source::prepare_original_with(
            move || Ok(Fake(sdk, Rc::new(()))),
            plan(),
            settings(),
            b.plan.clone(),
            OriginalConsent::granted(7, true).unwrap(),
            b.input.clone(),
            &AtomicUsize::new(0),
        )
        .unwrap();
        b.reschedule();
        let control = source.control();
        Self {
            source,
            control,
            p,
            b,
        }
    }
    fn begin(&mut self) {
        self.control.start_original(self.b.start.clone()).unwrap();
        running(&mut self.source);
        wait(|| {
            self.b.plan.origin().elapsed().as_secs_f64() * 1000. >= self.b.start.local_start_ms()
        });
    }
    fn emit(&self, n: u8) {
        assert!(self.p.emit([n, 20, 30, 255], Color::Srgb));
        wait(|| self.p.shared.pool.synthetic_originals_taken());
    }
    fn stopped(&mut self) -> Result<()> {
        self.b.stop_after_capture();
        self.stopped_at_planned_time()
    }
    fn stopped_at_planned_time(&mut self) -> Result<()> {
        self.control.stop_original(self.b.stop.clone()).unwrap();
        end(&mut self.source)
    }
}
#[test]
fn original_prepare_is_inert_and_cannot_start_as_live() {
    let h = H::new(180);
    thread::sleep(Duration::from_millis(10));
    assert_eq!(h.p.starts.load(Ordering::Acquire), 0);
    assert!(h.p.shared.pool.ordered());
    assert!(h.control.start(Arc::new(View::default())).is_err());
    assert!(h.control.stop_original(h.b.stop.clone()).is_err());
    assert_eq!(h.p.starts.load(Ordering::Acquire), 0);
}
#[test]
fn original_start_requires_its_authentic_take_and_bounds_sdk_warmup() {
    authentic_start_with_main_delay(Duration::ZERO);
}
#[test]
fn original_start_after_delayed_validation_checks_actual_sdk_call_time() {
    authentic_start_with_main_delay(Duration::from_millis(400));
}
fn authentic_start_with_main_delay(delay: Duration) {
    struct Witness(Fake, Rc<std::cell::Cell<Option<Instant>>>);
    impl Driver for Witness {
        fn reader(&self) -> Result<Reader> {
            self.0.reader()
        }
        fn start(&mut self) -> Result<()> {
            self.1.set(Some(Instant::now()));
            self.0.start()
        }
        fn progress(&mut self) -> Progress {
            self.0.progress()
        }
        fn stop(&mut self) -> Progress {
            self.0.stop()
        }
    }
    struct Timed {
        source: Source<Witness>,
        control: Control,
        p: Arc<Probe>,
        b: Basic,
    }
    let mut b = Basic::new(180);
    let p = probe(b.plan.origin());
    let sdk = p.clone();
    let called = Rc::new(std::cell::Cell::new(None));
    let witness = called.clone();
    let source = Source::prepare_original_with(
        move || Ok(Witness(Fake(sdk, Rc::new(())), witness)),
        plan(),
        settings(),
        b.plan.clone(),
        OriginalConsent::granted(7, true).unwrap(),
        b.input.clone(),
        &AtomicUsize::new(0),
    )
    .unwrap();
    b.reschedule();
    let control = source.control();
    let mut h = Timed {
        source,
        control,
        p,
        b,
    };
    let (_, foreign, _) = plans(60, 180);
    thread::sleep(delay);
    assert!(h.control.start_original(foreign).is_err());
    // These causal assertions precede the authentic command. Being scheduled
    // off CPU after a valid command is not evidence of an early SDK start.
    assert_ne!(h.source.progress(), Progress::Running);
    assert_eq!(h.p.starts.load(Ordering::Acquire), 0);
    h.b.reschedule();
    let deadline = h.b.plan.origin() + Duration::from_secs_f64(h.b.start.local_start_ms() / 1000.);
    let authorized = Instant::now();
    h.control.start_original(h.b.start.clone()).unwrap();
    assert!(h.control.start_original(h.b.start.clone()).is_err());
    wait(|| h.source.progress() == Progress::Running);
    assert_eq!(h.p.starts.load(Ordering::Acquire), 1);
    assert!(
        called.get().unwrap() >= authorized
            && called.get().unwrap() + Duration::from_millis(500) >= deadline,
        "actual SDK start preceded its authentic authorization or warmup window"
    );
}
#[test]
fn original_stop_rejects_foreign_take_and_duplicate_command() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    let (_, _, foreign) = plans(60, 180);
    assert!(h.control.stop_original(foreign).is_err());
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    assert!(h.control.stop_original(h.b.stop.clone()).is_err());
    assert_eq!(end(&mut h.source), Ok(()));
    h.b.finish(true, 1);
}
#[test]
fn original_source_saves_measured_intervals_and_reopens_the_real_archive() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    h.emit(30);
    assert_eq!(h.stopped(), Ok(()));
    assert!(h.control.worker_joined());
    assert_eq!(h.p.disposed.load(Ordering::Acquire), 1);
    let report = h.b.finish(true, 3);
    let inputs = h.b.factory.inputs();
    assert_eq!(inputs.len(), 4);
    for pair in inputs[1..].windows(2) {
        assert_eq!(
            pair[0].0.timestamp_us + u64::from(pair[0].0.duration_us),
            pair[1].0.timestamp_us
        );
    }
    assert_eq!(
        inputs[3].0.timestamp_us + u64::from(inputs[3].0.duration_us),
        (h.b.stop.local_stop_ms() * 1000.).round() as u64
    );
    let H { source, b, .. } = h;
    drop(source);
    let Basic {
        worker,
        archive,
        root,
        recording,
        ..
    } = b;
    drop(worker);
    drop(archive);
    let reopened = Archive::open(root.path()).unwrap();
    let again = reopened
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert!(again.complete);
    assert_eq!(again.segments, report.segments);
}
#[test]
fn successful_stop_is_issued_after_slow_acquisitions_with_the_same_authentic_start() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    let old_stop = h.b.stop.local_stop_ms();
    // Reproduce a slow main/SDK turn that outlives the pre-preparation window.
    // The negative late-stop cases below deliberately keep that old window.
    thread::sleep(Duration::from_millis(220));
    h.emit(200);
    assert!(h.b.clock.now_ms() > old_stop);
    let start = h.b.start.local_start_ms();
    assert_eq!(h.stopped(), Ok(()));
    assert_eq!(h.b.stop.started().local_start_ms(), start);
    assert!(h.b.stop.local_stop_ms() > old_stop);
    wait(|| h.b.status.borrow().state == video_worker::State::Saved);
    let inputs = h.b.factory.inputs();
    let frames = inputs.len() as u64 - 1;
    assert!(frames >= 2);
    assert_ne!(inputs[1].2, inputs.last().unwrap().2);
    for pair in inputs[1..].windows(2) {
        assert_eq!(
            pair[0].0.timestamp_us + u64::from(pair[0].0.duration_us),
            pair[1].0.timestamp_us
        );
    }
    h.b.finish(true, frames);
}
#[test]
fn static_single_original_waits_for_authentic_stop_not_sdk_duration_or_idle() {
    static_single_after_main_delay(Duration::from_millis(220));
}
fn static_single_after_main_delay(delay: Duration) -> u64 {
    let mut h = H::new(180);
    // Keep the prime-only observation causal even when Main is descheduled
    // across a periodic hold. This gates only the synthetic codec, not clocks.
    let encode = h.b.factory.block_encode(2);
    h.begin();
    let checked = Instant::now();
    let at = checked.duration_since(h.p.origin).as_nanos() as u64;
    let (low, high) = fact(h.p.origin, at, checked).local_bounds_ns();
    let first_us = (low + (high - low) / 2) / 1000;
    assert!(h.p.emit_at([10, 20, 30, 255], Color::Srgb, at, checked));
    wait(|| h.p.shared.pool.synthetic_originals_taken());
    assert_eq!(h.b.factory.inputs().len(), 1); // prime only
    assert!(!h.p.shared.pool.frame_status(1).unwrap());
    assert_eq!(h.p.shared.pool.dropped(), 0);
    thread::sleep(delay);
    // Neither the SDK duration nor idle or valid periodic holds grant a stop.
    // Observe this before issuing the authentic command, independently of
    // scheduling between its issue and the next Main turn.
    assert_ne!(h.source.progress(), Progress::Ended(Ok(())));
    assert_eq!(h.p.stops.load(Ordering::Acquire), 0);
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    let stop_us = (h.b.stop.local_stop_ms() * 1000.).round() as u64;
    let frames = (stop_us - first_us).div_ceil(500_000);
    assert!(frames >= 1);
    encode.open();
    assert_eq!(end(&mut h.source), Ok(()));
    h.b.finish(true, frames);
    let inputs = h.b.factory.inputs();
    // Independent contract oracle: exact immutable acquisition time, bounded
    // contiguous holds, one final tail, unchanged pixels and exact stop. The
    // expected frame count is not derived from the encoder's output length.
    for (index, (time, _, pixels)) in inputs[1..].iter().enumerate() {
        let timestamp = first_us + index as u64 * 500_000;
        assert_eq!(time.timestamp_us, timestamp);
        assert_eq!(
            u64::from(time.duration_us),
            (stop_us - timestamp).min(500_000)
        );
        assert_eq!(pixels, &inputs[1].2);
    }
    let last = inputs.last().unwrap().0;
    assert_eq!(last.timestamp_us + u64::from(last.duration_us), stop_us);
    assert!(h.b.factory.inputs()[1].0.duration_us > 33_333);
    frames
}
#[test]
fn turn277_static_one_acquisition_after_slow_main_has_complete_archive() {
    assert!(static_single_after_main_delay(Duration::from_millis(720)) >= 2);
}
#[test]
fn sdk_stop_completion_without_actual_owner_retirement_cannot_finish_writer() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.p.hold_retire.store(true, Ordering::Release);
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    wait(|| {
        h.source.progress();
        h.p.shared.lock().progress() == Progress::Ended(Ok(()))
    });
    assert_eq!(h.control.progress(), Progress::Closing);
    assert!(!h.control.worker_joined());
    assert_eq!(h.b.factory.inputs().len(), 1);
    h.p.hold_retire.store(false, Ordering::Release);
    h.p.retire();
    assert_eq!(end(&mut h.source), Ok(()));
    h.b.finish(true, 1);
}
#[derive(Default)]
struct Latch {
    entered: AtomicBool,
    open: Mutex<bool>,
    wake: Condvar,
}
impl Latch {
    fn release(&self) {
        *self.open.lock().unwrap() = true;
        self.wake.notify_all();
    }
    fn hold(&self) {
        self.entered.store(true, Ordering::Release);
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.wake.wait(open).unwrap();
        }
    }
}
struct Release(Arc<Latch>);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.release();
    }
}
struct Tls(Arc<Latch>);
impl Drop for Tls {
    fn drop(&mut self) {
        self.0.hold();
    }
}
thread_local! {static TLS:std::cell::RefCell<Option<Tls>>=const{std::cell::RefCell::new(None)};}
#[test]
fn actual_source_tls_exit_and_join_precede_writer_stop_and_completion() {
    let mut h = H::new(180);
    let latch = Arc::new(Latch::default());
    let release = Release(latch.clone());
    let gate = latch.clone();
    h.control.set_exit_hook(Arc::new(move || {
        TLS.with(|slot| *slot.borrow_mut() = Some(Tls(gate.clone())))
    }));
    h.begin();
    h.emit(10);
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    wait(|| {
        h.source.progress();
        latch.entered.load(Ordering::Acquire)
    });
    assert!(!h.control.worker_joined());
    let completion = Completion {
        format_version: 1,
        recording_id: h.b.recording.recording_id,
        participant_id: h.b.recording.participant_id,
        finished_at: "2026-11-09T19:10:00.000Z".into(),
        sources: vec![],
        issues: vec![],
        timing: Some(CaptureWindow {
            start_ms: h.b.start.local_start_ms(),
            stop_ms: h.b.stop.local_stop_ms(),
        }),
    };
    assert!(matches!(
        h.b.archive.finish(&h.b.recording, &completion),
        Err(localtake_native_core::originals::OriginalError::Busy)
    ));
    assert!(!matches!(
        h.b.status.borrow().state,
        video_worker::State::Saved | video_worker::State::Partial | video_worker::State::Failed
    ));
    release.0.release();
    assert_eq!(end(&mut h.source), Ok(()));
    h.b.finish(true, 1);
}
#[test]
fn original_source_abort_preserves_only_intervals_already_measured_by_next_frame() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    h.control.stop();
    assert!(end(&mut h.source).is_err());
    h.b.finish(false, 1);
}
#[test]
fn early_abort_cannot_use_a_future_authorized_stop_as_capture_evidence() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    h.control.stop_original(h.b.stop.clone()).unwrap();
    h.source.stop();
    assert!(end(&mut h.source).is_err());
    h.b.finish(false, 1);
}
#[test]
fn original_blank_and_loss_keep_measured_prefix_partial() {
    for status in [2, 3, 5, 91] {
        let mut h = H::new(180);
        h.begin();
        h.emit(10);
        h.emit(20);
        let error = h.p.shared.pool.frame_status(status).unwrap_err();
        h.p.shared.fail(error);
        assert!(end(&mut h.source).is_err());
        h.b.finish(false, 1);
    }
}
#[test]
fn stop_failure_retains_sdk_ownership_and_never_saves_original_take() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    h.p.stop_error.store(true, Ordering::Release);
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    wait(|| matches!(h.source.progress(), Progress::Retained(Error::Platform)));
    wait(|| {
        h.source.progress();
        h.control.worker_joined()
    });
    assert_eq!(h.p.disposed.load(Ordering::Acquire), 0);
    h.b.finish(false, 1);
}
#[test]
fn delayed_sdk_stop_drains_admitted_frames_without_rejecting_their_age() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    h.p.hold_stop.store(true, Ordering::Release);
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    wait(|| {
        h.source.progress();
        h.p.stops.load(Ordering::Acquire) == 1
    });
    assert!(!h.control.worker_joined());
    thread::sleep(Duration::from_millis(1100));
    h.p.shared.lock().stopped(Ok(()));
    h.p.hold_stop.store(false, Ordering::Release);
    assert_eq!(end(&mut h.source), Ok(()));
    h.b.finish(true, 2);
}
#[test]
fn last_static_interval_is_explicitly_held_within_existing_codec_bound() {
    let mut h = H::new(1200);
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 4);
}
#[test]
fn original_codec_failure_stops_the_same_sdk_owner_and_preserves_prefix() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    wait(|| h.b.factory.inputs().len() == 2);
    h.b.factory.fail_encode();
    h.emit(30);
    assert!(end(&mut h.source).is_err());
    h.b.finish(false, 1);
}
#[test]
fn observed_original_uses_existing_process_worker_retirement_reservation() {
    let mut b = Basic::new(180);
    let registry = Arc::new(crate::macos_screen::Registry::default());
    let retirement = registry.retirement();
    let p = probe(b.plan.origin());
    let sdk = p.clone();
    let mut source = Source::prepare_original_observed(
        move || Ok(Fake(sdk, Rc::new(()))),
        plan(),
        settings(),
        b.plan.clone(),
        OriginalConsent::granted(7, true).unwrap(),
        b.input.clone(),
        &AtomicUsize::new(0),
        &retirement,
    )
    .unwrap();
    let control = source.control();
    b.reschedule();
    retirement.close();
    assert!(!retirement.workers_joined());
    control.start_original(b.start.clone()).unwrap();
    running(&mut source);
    wait(|| b.plan.origin().elapsed().as_secs_f64() * 1000. >= b.start.local_start_ms());
    thread::sleep(Duration::from_millis(5));
    assert!(p.emit([10, 20, 30, 255], Color::Srgb));
    wait(|| p.shared.pool.synthetic_originals_taken());
    b.stop_after_capture();
    control.stop_original(b.stop.clone()).unwrap();
    assert_eq!(end(&mut source), Ok(()));
    assert!(retirement.workers_joined());
    b.finish(true, 1);
}
#[test]
fn duplicate_original_binding_fails_before_another_sdk_factory_is_called() {
    let h = H::new(180);
    let creates = AtomicUsize::new(0);
    let result = Source::<Fake>::prepare_original_with(
        || {
            creates.fetch_add(1, Ordering::AcqRel);
            Err(Error::Platform)
        },
        plan(),
        settings(),
        h.b.plan.clone(),
        OriginalConsent::granted(7, true).unwrap(),
        h.b.input.clone(),
        &AtomicUsize::new(0),
    );
    assert!(result.is_err());
    assert_eq!(creates.load(Ordering::Acquire), 0);
}
#[test]
fn terminal_capture_loss_keeps_measured_prefix_and_cannot_become_saved() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    h.p.shared.pool.skip();
    h.p.shared.fail(Error::Loss);
    assert_eq!(end(&mut h.source), Err(Error::Loss));
    let report = h.b.finish(false, 1);
    assert!(report.issues.contains(&Error::Loss.to_string()));
}
#[test]
fn failed_original_alpha_qualification_stops_source_and_preserves_prefix() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    assert!(h.p.emit([10, 20, 30, 0], Color::Srgb));
    assert_eq!(end(&mut h.source), Err(Error::Alpha));
    let report = h.b.finish(false, 1);
    assert!(report.issues.contains(&Error::Alpha.to_string()));
}
#[test]
fn late_stop_cannot_relabel_an_already_submitted_interval() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    thread::sleep(Duration::from_millis(200));
    h.emit(20);
    wait(|| h.b.factory.inputs().len() == 2);
    assert_eq!(h.stopped_at_planned_time(), Err(Error::Time));
    let report = h.b.finish(false, 1);
    assert!(report.issues.contains(&Error::Time.to_string()));
}
#[test]
fn dropping_main_source_joins_original_worker_and_preserves_partial_archive() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    h.emit(20);
    let H {
        source,
        control,
        p,
        mut b,
    } = h;
    drop(source);
    wait(|| control.worker_joined());
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
    b.finish(false, 1);
}
#[test]
fn writer_completion_before_source_join_publication_is_not_a_source_failure() {
    let mut h = H::new(180);
    let latch = Arc::new(Latch::default());
    let release = Release(latch.clone());
    let gate = latch.clone();
    h.control.set_publish_hook(Arc::new(move || gate.hold()));
    h.begin();
    h.emit(10);
    h.b.stop_after_capture();
    h.control.stop_original(h.b.stop.clone()).unwrap();
    wait(|| {
        h.source.progress();
        latch.entered.load(Ordering::Acquire)
    });
    wait(|| h.b.status.borrow().state == video_worker::State::Saved);
    wait(|| h.b.input.macos_screen_source_error().is_some());
    assert!(!h.control.worker_joined());
    assert_eq!(h.source.progress(), Progress::Closing);
    release.0.release();
    assert_eq!(end(&mut h.source), Ok(()));
    h.b.finish(true, 1);
}
