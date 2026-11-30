//! Actual private Take/Main/Choices/close composition; synthetic SDK and room
//! clock, owned pixels/structural AVC. No normal source readiness or UI start.
use super::*;
use crate::video_encoder::{Time, macos::ios_screen::original::fixture::Factory};
use crate::{
    ios_close::ScreenClose,
    ios_screen::{
        original::{scope::Scope, take::Take},
        process::{self, fixture as sdk},
    },
    media_take::FinalizerStage,
    source_choices,
};
use localtake_native_core::{
    Lifecycle, StartedTake, StoppedTake,
    live::Screen,
    originals::{Archive, Completion, OriginalError, Recording, Track},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(5);
#[derive(Default)]
struct Gate {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}
impl Gate {
    fn wait(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.changed.notify_all();
        let (state, timeout) = self
            .changed
            .wait_timeout_while(state, WAIT, |s| !s.1)
            .unwrap();
        assert!(
            !timeout.timed_out() && state.1,
            "draft finalizer barrier deadline"
        );
    }
    fn entered(&self) -> bool {
        self.state.lock().unwrap().0
    }
    fn open(&self) {
        self.state.lock().unwrap().1 = true;
        self.changed.notify_all();
    }
}
struct Case {
    root: tempfile::TempDir,
    archive: Arc<Archive>,
    main: Service<super::lifecycle_fixture::FakeCapture>,
    selection: Selection,
    consent: Option<source_choices::Consent>,
    lifecycle: Lifecycle,
    scope: Scope,
    recording: Recording,
    track: Track,
    start: StartedTake,
    stop: StoppedTake,
    control: Arc<sdk::Control>,
    codec: Factory,
    gate: Arc<Gate>,
    main_wakes: Arc<AtomicUsize>,
}
impl Case {
    async fn new(
        stage: FinalizerStage,
        panic_finalizer: bool,
        valid_stop: bool,
        pending: bool,
    ) -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (clock, prepared, start, _) = crate::media_take::tests::plans();
        let stop = start
            .stop(
                prepared.recording_id(),
                start.server_start_ms() + 100.,
                &clock,
            )
            .unwrap();
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let mut main = Service::new(selection.clone(), lifecycle.clone()).unwrap();
        let (_, mut consent) = source_choices::freeze(selection.clone()).unwrap();
        consent.bind_screen(Screen::default());
        consent.bind_ios_screen_scope(prepared.origin());
        let lease = main.prepare_original(sdk::PLAN).unwrap();
        let scope = lease.original();
        let gate = Arc::new(Gate::default());
        let held = gate.clone();
        let mut take = Take::prepare_test(
            archive.clone(),
            prepared,
            crate::video_worker::Spec {
                participant_name: "Synthetic Main draft".into(),
                label: "Own iOS draft".into(),
                settings: sdk::settings(),
            },
            move |at| {
                if at == stage {
                    held.wait();
                    assert!(
                        !panic_finalizer,
                        "synthetic finalizer panic after real publication"
                    );
                }
            },
        )
        .await
        .unwrap();
        let recording = take.recording().clone();
        let track = take.track().clone();
        let control = Arc::new(sdk::Control::default());
        control.pending_start.store(pending, Ordering::Release);
        let codec = Factory::default();
        let backend = control.clone();
        let factory = codec.clone();
        let chosen = selection.clone();
        let main_thread = thread::current().id();
        let main_wakes = Arc::new(AtomicUsize::new(0));
        let wakes = main_wakes.clone();
        let at = (start.local_start_ms() * 1000.).round() as u64;
        take.start(
            start.clone(),
            &scope,
            sdk::PLAN,
            move |p| backend.backend(p),
            Arc::new(move || {
                if thread::current().id() == main_thread {
                    assert!(chosen.try_lock().is_ok(), "draft wake under Choices mutex");
                    wakes.fetch_add(1, Ordering::AcqRel);
                }
            }),
            move || factory.create(sdk::settings()).map_err(|_| Error::Platform),
            move |_| {
                Ok(Time {
                    timestamp_us: at,
                    duration_us: 100_000,
                })
            },
        )
        .unwrap();
        if !pending {
            control.frame(true);
            sdk::wait(|| codec.0.lock().unwrap().inputs.len() == 2);
        }
        if valid_stop {
            take.request_close(Some(stop.clone())).unwrap();
        }
        main.original_started(lease, Ok(Box::new(take.into_main())))
            .unwrap();
        Self {
            root,
            archive,
            main,
            selection,
            consent: Some(consent),
            lifecycle,
            scope,
            recording,
            track,
            start,
            stop,
            control,
            codec,
            gate,
            main_wakes,
        }
    }
    fn completion_path(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
            .join("completion.json")
    }
    async fn until(&mut self, mut ready: impl FnMut(&Self) -> bool) {
        tokio::time::timeout(WAIT, async {
            loop {
                self.main.poll();
                if ready(self) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    async fn ack(&mut self) {
        self.until(|c| c.control.stop_pending()).await;
        self.control.stop_ack();
    }
    fn held(&mut self, published: bool) {
        assert!(self.gate.entered());
        assert_eq!(self.completion_path().exists(), published);
        assert_eq!(self.control.drops.load(Ordering::Acquire), 1);
        assert_eq!(self.codec.0.lock().unwrap().drops, 1);
        assert!(!process::sdk().load(Ordering::Acquire));
        assert!(process::media().load(Ordering::Acquire));
        assert_eq!(self.scope.phase(), Phase::Closing);
        assert!(!self.scope.ended());
        assert!(self.main.original.is_some());
        assert!(!self.main.poll());
        assert!(self.selection.lock().unwrap().locked());
        assert!(source_choices::freeze(self.selection.clone()).is_none());
        assert!(!self.main.prepare_original(sdk::PLAN).is_ok());
    }
    async fn finish(&mut self, expected: Result<()>, segments: usize) {
        self.gate.open();
        self.until(|c| c.scope.ended() && c.main.original.is_none())
            .await;
        assert_eq!(self.scope.phase(), Phase::Ended(expected));
        assert_eq!(self.main.result, expected);
        sdk::free();
        let report = self
            .archive
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        assert!(!report.complete);
        assert!(!report.coverage_verified);
        assert_eq!(report.segments.len(), segments);
        assert_eq!(report.recording.room_id, self.recording.room_id);
        assert_eq!(report.tracks[0].track_id, self.track.track_id);
        let trace = self.codec.0.lock().unwrap();
        assert_eq!(trace.creates, 1);
        assert_eq!(trace.drops, 1);
        assert_ne!(trace.threads[0], thread::current().id());
        assert!(trace.threads.iter().all(|t| *t == trace.threads[0]));
    }
    fn completion(&self) -> Completion {
        serde_json::from_slice(&std::fs::read(self.completion_path()).unwrap()).unwrap()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn main_keeps_room_waiter_identity_and_process_gate_after_completion_publication_until_real_finalizer_join()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, true, false).await;
    c.main.request_close();
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    let waiting = c.scope.clone();
    let waiter = tokio::spawn(async move { waiting.close().await });
    tokio::task::yield_now().await;
    assert!(!waiter.is_finished());
    let other = Scope::new(Instant::now(), Lifecycle::default());
    let attempted = Arc::new(sdk::Control::default());
    let probe = Arc::new(sdk::Probe::default());
    assert_eq!(
        attempted.original(&other, probe.clone()).err(),
        Some(Error::Busy)
    );
    assert_eq!(attempted.factories.load(Ordering::Acquire), 0);
    assert_eq!(probe.created.load(Ordering::Acquire), 0);
    let bytes = std::fs::read(c.completion_path()).unwrap();
    let done = c.completion();
    assert_eq!(done.sources[0].captured_seconds, 0.);
    assert_eq!(
        done.sources[0].state,
        localtake_native_core::originals::SourceState::Partial
    );
    assert_eq!(done.timing.unwrap().start_ms, c.start.local_start_ms());
    c.finish(Ok(()), 1).await;
    assert_eq!(waiter.await.unwrap(), Ok(()));
    assert_eq!(std::fs::read(c.completion_path()).unwrap(), bytes);
    assert!(c.main.poll());
    drop(c.consent.take());
    assert!(!c.selection.lock().unwrap().locked());
}

#[tokio::test(flavor = "current_thread")]
async fn normal_consent_retirement_waits_for_shared_finalizer_before_finish_and_releases_only_after_real_join()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new(FinalizerStage::BeforeFinish, false, true, false).await;
    let consent = c.consent.take().unwrap();
    let close = tokio::spawn(async move {
        let result = consent.close_ios_screen().await;
        drop(consent);
        result
    });
    tokio::task::yield_now().await;
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(false);
    assert!(!close.is_finished());
    assert!(c.selection.lock().unwrap().clear().is_err());
    assert!(matches!(
        c.archive.finish(
            &c.recording,
            &Completion {
                format_version: 1,
                recording_id: c.recording.recording_id,
                participant_id: c.recording.participant_id,
                finished_at: "2026-11-14T00:00:00Z".into(),
                sources: vec![
                    crate::ios_screen::original::archive::Output::default().source(&c.track)
                ],
                issues: vec![],
                timing: None
            }
        ),
        Err(OriginalError::Busy)
    ));
    c.finish(Ok(()), 1).await;
    assert_eq!(close.await.unwrap(), Ok(()));
    assert!(!c.selection.lock().unwrap().locked());
    assert_eq!(
        c.completion().timing.unwrap().stop_ms,
        c.stop.local_stop_ms()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn abandoned_consent_and_quiet_close_keep_identity_through_draft_finalizer_and_old_callbacks_cannot_rebind_fresh_scope()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false, false).await;
    let before = c.main_wakes.load(Ordering::Acquire);
    {
        let _choices = c.selection.lock().unwrap();
        c.scope.request_close();
    }
    assert_eq!(c.main_wakes.load(Ordering::Acquire), before);
    drop(c.consent.take());
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(c.completion().timing.is_none());
    c.finish(Err(Error::State), 1).await;
    assert!(!c.selection.lock().unwrap().locked());
    let (_, prepared, _, _) = crate::media_take::tests::plans();
    let (_, mut fresh) = source_choices::freeze(c.selection.clone()).unwrap();
    let screen = Screen::default();
    fresh.bind_screen(screen.clone());
    fresh.bind_ios_screen_scope(prepared.origin());
    let next = c.selection.lock().unwrap().ios_screen_room().unwrap();
    assert!(next.original().available());
    assert!(!next.original().is(&c.scope));
    c.scope.request_close();
    assert!(
        !c.control
            .cb()
            .sample(0, true, || panic!("old draft callback copied"))
    );
    c.main.poll();
    assert!(next.original().available());
    assert_eq!(next.original().phase(), Phase::Starting);
    assert!(!screen.state().active && !screen.state().enabled);
    drop(fresh);
    assert!(!c.selection.lock().unwrap().locked());
}

#[tokio::test(flavor = "current_thread")]
async fn actual_finalizer_panic_after_publication_really_joins_and_main_reports_failure_without_complete()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new(FinalizerStage::BeforeReturn, true, true, false).await;
    c.main.request_close();
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    let bytes = std::fs::read(c.completion_path()).unwrap();
    c.finish(Err(Error::Thread), 1).await;
    assert_eq!(std::fs::read(c.completion_path()).unwrap(), bytes);
    for _ in 0..3 {
        assert!(c.main.poll());
        assert_eq!(c.main.result, Err(Error::Thread));
    }
    drop(c.consent.take());
    assert!(!c.selection.lock().unwrap().locked());
}

#[tokio::test(flavor = "current_thread")]
async fn pending_sdk_start_interrupted_generation_still_needs_late_ack_and_finalizer_join_without_automatic_restart()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false, true).await;
    c.lifecycle.suspend();
    c.lifecycle.resume();
    c.until(|c| c.codec.0.lock().unwrap().drops == 1 && c.scope.phase() == Phase::Closing)
        .await;
    assert!(!c.control.stop_pending());
    assert_eq!(c.control.drops.load(Ordering::Acquire), 0);
    assert!(!c.gate.entered());
    assert!(!c.completion_path().exists());
    assert!(c.selection.lock().unwrap().locked());
    assert!(process::media().load(Ordering::Acquire));
    assert!(!c.control.frame(true));
    c.control.cb().started(Ok(()));
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(c.completion().timing.is_none());
    c.finish(Err(Error::Interrupted), 0).await;
    assert_eq!(c.control.opens.load(Ordering::Acquire), 1);
    assert!(!c.scope.available());
    drop(c.consent.take());
    assert!(!c.selection.lock().unwrap().locked());
}

#[derive(Clone)]
struct Clock(Rc<Cell<Duration>>);
struct Software(Clock);
impl slint::platform::Platform for Software {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Ok(
            slint::platform::software_renderer::MinimalSoftwareWindow::new(
                slint::platform::software_renderer::RepaintBufferType::NewBuffer,
            ),
        )
    }
    fn duration_since_start(&self) -> Duration {
        self.0.0.get()
    }
}
struct NoPicker;
impl crate::ios_documents::Presenter for NoPicker {
    fn present(
        &self,
        _: &slint::Window,
        _: &std::path::Path,
        _: crate::ios_documents::Completion,
    ) -> std::result::Result<(), ()> {
        panic!("no picker opens")
    }
    fn cancel(&self) {
        panic!("no picker active")
    }
}
#[test]
fn actual_headless_ios_finish_with_pumps_main_draft_past_published_completion_until_finalizer_really_joins()
 {
    thread::spawn(|| {
        let _serial = sdk::SERIAL.lock().unwrap();
        sdk::free();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let c = runtime.block_on(Case::new(FinalizerStage::BeforeReturn, false, true, false));
        let Case {
            root,
            archive,
            main,
            selection,
            mut consent,
            scope,
            recording,
            control,
            codec,
            gate,
            ..
        } = c;
        let clock = Clock(Rc::new(Cell::new(Duration::ZERO)));
        slint::platform::set_platform(Box::new(Software(clock.clone()))).unwrap();
        let app = crate::StudioWindow::new().unwrap();
        let screen = Rc::new(Ui {
            window: app.as_weak(),
            service: RefCell::new(main),
            polling: Cell::new(false),
            timer: slint::Timer::default(),
        });
        screen.arm_timer();
        let (commands, _) = tokio::sync::mpsc::channel(8);
        let picker = crate::bind(&app, commands);
        let lifecycle = Lifecycle::default();
        let documents = crate::ios_documents::bind_with(&app, picker, lifecycle, Rc::new(NoPicker));
        let session = Rc::new(RefCell::new(
            crate::session_close::SessionClose::without_session(),
        ));
        let close = crate::ios_close::bind_with_screen(&app, session, documents, screen.clone());
        let deadline = Instant::now() + WAIT;
        let mut ack = false;
        let mut held = false;
        close
            .finish_with(|| {
                assert!(Instant::now() < deadline, "headless draft close deadline");
                if !ack && control.stop_pending() {
                    control.stop_ack();
                    ack = true;
                }
                if !held && gate.entered() {
                    assert_eq!(scope.phase(), Phase::Closing);
                    assert!(!screen.poll_closed());
                    assert!(process::media().load(Ordering::Acquire));
                    assert_eq!(control.drops.load(Ordering::Acquire), 1);
                    assert_eq!(codec.0.lock().unwrap().drops, 1);
                    let path = root
                        .path()
                        .join("local")
                        .join(recording.recording_id.to_string())
                        .join(recording.participant_id.to_string())
                        .join("completion.json");
                    assert!(path.exists());
                    held = true;
                    gate.open();
                }
                clock.0.set(clock.0.get() + Duration::from_millis(25));
                slint::platform::update_timers_and_animations();
                thread::sleep(Duration::from_millis(1));
            })
            .unwrap();
        assert!(ack && held);
        assert_eq!(scope.phase(), Phase::Ended(Ok(())));
        assert!(screen.result().is_ok());
        assert!(!screen.timer.running());
        sdk::free();
        let report = archive
            .scan(recording.recording_id, recording.participant_id)
            .unwrap();
        assert!(!report.complete && !report.coverage_verified);
        assert_eq!(report.segments.len(), 1);
        drop(consent.take());
        assert!(!selection.lock().unwrap().locked());
        drop(close);
        drop(screen);
        drop(archive);
        assert!(Archive::open(root.path()).is_ok());
    })
    .join()
    .unwrap();
}

#[test]
fn persisted_capture_window_json_retains_exact_binary64_values_in_typed_and_value_readers() {
    // Fixed A1 failure and nearby representable values; no random clock input.
    let seed = "1009.0227000000001".parse::<f64>().unwrap();
    let values = [-8_i64, -2, -1, 0, 1, 2, 8]
        .map(|delta| f64::from_bits(seed.to_bits().checked_add_signed(delta).unwrap()));
    for start in values {
        let stop = start + 100.;
        let completion = Completion {
            format_version: 1,
            recording_id: uuid::Uuid::new_v4(),
            participant_id: uuid::Uuid::new_v4(),
            finished_at: "2026-11-14T00:00:00Z".into(),
            sources: Vec::new(),
            issues: Vec::new(),
            timing: Some(localtake_native_core::originals::CaptureWindow {
                start_ms: start,
                stop_ms: stop,
            }),
        };
        let bytes = serde_json::to_vec(&completion).unwrap();
        let restored: Completion = serde_json::from_slice(&bytes).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored.recording_id, completion.recording_id);
        assert_eq!(restored.participant_id, completion.participant_id);
        let window = restored.timing.unwrap();
        assert_eq!(window.start_ms.to_bits(), start.to_bits());
        assert_eq!(window.stop_ms.to_bits(), stop.to_bits());
        assert_eq!(
            value["timing"]["startMs"].as_f64().unwrap().to_bits(),
            start.to_bits()
        );
        assert_eq!(
            value["timing"]["stopMs"].as_f64().unwrap().to_bits(),
            stop.to_bits()
        );
    }
}
