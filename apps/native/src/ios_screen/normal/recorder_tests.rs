//! Real private prepared Take/Main/room/recorder composition, with an owned
//! synthetic SDK, pixels and AVC. No native source or normal Recorder Spec.
use super::*;
use crate::{
    ios_screen::{
        original::{
            scope::Scope,
            take::{Take, recorder::Recorder},
        },
        process::{self, fixture as sdk},
    },
    media_take::FinalizerStage,
    source_choices,
    video_encoder::{Time, macos::ios_screen::original::fixture::Factory},
};
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    live::Screen,
    originals::{Archive, Completion, Recording, Report, SourceState, Track},
    recording::Phase as RecorderPhase,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Instant,
};

const WAIT: Duration = Duration::from_secs(5);
mod io_tests;
mod next_take_tests;
#[derive(Default)]
struct Gate(Mutex<(bool, bool)>, Condvar);
impl Gate {
    fn wait(&self) {
        let mut state = self.0.lock().unwrap();
        state.0 = true;
        self.1.notify_all();
        let (state, timeout) = self.1.wait_timeout_while(state, WAIT, |s| !s.1).unwrap();
        assert!(
            !timeout.timed_out() && state.1,
            "recorder finalizer deadline"
        );
    }
    fn entered(&self) -> bool {
        self.0.lock().unwrap().0
    }
    fn open(&self) {
        self.0.lock().unwrap().1 = true;
        self.1.notify_all();
    }
}
struct Case {
    clock: localtake_native_core::SessionClock,
    root: tempfile::TempDir,
    archive: Arc<Archive>,
    main: Service<super::lifecycle_fixture::FakeCapture>,
    selection: Selection,
    consent: Option<source_choices::Consent>,
    lifecycle: Lifecycle,
    scope: Scope,
    recording: Recording,
    track: Track,
    prepared: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    recorder: Option<Recorder>,
    control: Arc<sdk::Control>,
    codec: Factory,
    gate: Arc<Gate>,
    opens: Rc<Cell<usize>>,
    wakes: Arc<AtomicUsize>,
}
impl Case {
    async fn new(stage: FinalizerStage, pending: bool, fail: bool) -> Self {
        sdk::free();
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
        let take = Take::prepare_test(
            archive.clone(),
            prepared.clone(),
            crate::video_worker::Spec {
                participant_name: "Synthetic recorder bridge".into(),
                label: "Own draft".into(),
                settings: sdk::settings(),
            },
            move |at| {
                if at == stage {
                    held.wait();
                }
            },
        )
        .await
        .unwrap();
        let recording = take.recording().clone();
        let track = take.track().clone();
        let control = Arc::new(sdk::Control::default());
        control.pending_start.store(pending, Ordering::Release);
        control.preflight_error.store(fail, Ordering::Release);
        let codec = Factory::default();
        let backend = control.clone();
        let factory = codec.clone();
        let opens = Rc::new(Cell::new(0));
        let opened = opens.clone();
        let owner_thread = thread::current().id();
        let wakes = Arc::new(AtomicUsize::new(0));
        let notified = wakes.clone();
        let chosen = selection.clone();
        let wake: crate::ios_screen::Wake = Arc::new(move || {
            if thread::current().id() == owner_thread {
                assert!(
                    chosen.try_lock().is_ok(),
                    "recorder wake under Choices lock"
                );
            }
            notified.fetch_add(1, Ordering::AcqRel);
        });
        let owner_wake = wake.clone();
        let proposed_end = (stop.local_stop_ms() * 1000.).round() as u64;
        let (owner, recorder) = take
            .connect_main(scope.clone(), wake, move |take, start, scope| {
                assert_eq!(thread::current().id(), owner_thread);
                opened.set(opened.get() + 1); // Rc proves the opener is Main-only.
                let at = (start.local_start_ms() * 1000.).round() as u64;
                let duration_us = u32::try_from(proposed_end - at).unwrap();
                take.start(
                    start,
                    scope,
                    sdk::PLAN,
                    move |permit| backend.backend(permit),
                    owner_wake,
                    move || factory.create(sdk::settings()).map_err(|_| Error::Platform),
                    move |_| {
                        Ok(Time {
                            timestamp_us: at,
                            duration_us,
                        })
                    },
                )
            })
            .unwrap_or_else(|(error, _take)| panic!("connect failed: {error:?}"));
        main.original_started(lease, Ok(Box::new(owner))).unwrap();
        Self {
            clock,
            root,
            archive,
            main,
            selection,
            consent: Some(consent),
            lifecycle,
            scope,
            recording,
            track,
            prepared,
            start,
            stop,
            recorder: Some(recorder),
            control,
            codec,
            gate,
            opens,
            wakes,
        }
    }
    fn recorder(&self) -> &Recorder {
        self.recorder.as_ref().unwrap()
    }
    fn completion_path(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
            .join("completion.json")
    }
    fn completion(&self) -> Completion {
        serde_json::from_slice(&std::fs::read(self.completion_path()).unwrap()).unwrap()
    }
    async fn until(&mut self, ready: impl Fn(&Self) -> bool) {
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
    async fn start_on_recorder_thread(&mut self) {
        let recorder = self.recorder.take().unwrap();
        let start = self.start.clone();
        let before = self.wakes.load(Ordering::Acquire);
        self.recorder = Some(
            thread::spawn(move || {
                recorder.start(start.clone()).unwrap();
                for _ in 0..256 {
                    assert_eq!(recorder.start(start.clone()), Err(Error::State));
                }
                recorder
            })
            .join()
            .unwrap(),
        );
        assert_eq!(self.wakes.load(Ordering::Acquire), before + 1);
        self.main.poll();
        assert_eq!(self.opens.get(), 1);
        assert!(!self.recorder().updates().borrow().snapshot.source_ready);
    }
    async fn frame(&mut self) {
        self.control.frame(true);
        self.until(|c| c.codec.0.lock().unwrap().inputs.len() == 2)
            .await;
    }
    async fn ack(&mut self) {
        self.until(|c| c.control.stop_pending()).await;
        self.control.stop_ack();
    }
    fn held(&self, published: bool) {
        assert!(self.gate.entered());
        assert_eq!(self.completion_path().exists(), published);
        assert_eq!(self.scope.phase(), crate::ios_screen::Phase::Closing);
        assert!(!self.scope.ended());
        assert!(self.main.original.is_some());
        assert!(self.selection.lock().unwrap().locked());
        assert!(source_choices::freeze(self.selection.clone()).is_none());
    }
    async fn finish(&mut self, expected: Result<()>, segments: usize) {
        self.gate.open();
        self.until(|c| c.main.original.is_none()).await;
        assert_eq!(self.main.result, expected);
        assert!(self.scope.ended());
        let report = self
            .archive
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        assert_eq!(report.segments.len(), segments);
        assert!(!report.complete);
        assert!(!report.coverage_verified);
        let completion = self.completion();
        assert!(completion.sources.iter().all(|s| matches!(
            s.state,
            SourceState::Partial | SourceState::Failed
        ) && s.captured_seconds == 0.));
        if let Some(consent) = &mut self.consent {
            let _ = consent.close_ios_screen().await;
            self.consent.take();
            assert!(!self.selection.lock().unwrap().locked());
        }
        assert!(self.main.poll());
        sdk::free();
    }
    fn report(&self) -> Report {
        self.recorder()
            .updates()
            .borrow()
            .report
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .clone()
    }
}

#[tokio::test]
async fn recorder_thread_valid_start_stop_reaches_actual_main_and_report_join_without_early_readiness()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    let mut updates = c.recorder().updates();
    assert_eq!(
        updates.borrow_and_update().snapshot.phase,
        RecorderPhase::Prepared
    );
    assert_eq!(updates.borrow().snapshot.token, Some(c.prepared.token()));
    for _ in 0..20 {
        c.main.poll();
    }
    assert!(!updates.has_changed().unwrap());
    assert_eq!(c.opens.get(), 0);
    assert!(!c.scope.available());
    sdk::free();
    c.start_on_recorder_thread().await;
    c.frame().await;
    let recorder = c.recorder.take().unwrap();
    let stop = c.stop.clone();
    let recorder = thread::spawn(move || {
        recorder.stop(stop).unwrap();
        recorder
    })
    .join()
    .unwrap();
    c.main.request_close(); // This must not replace the already published Stop.
    let close = tokio::spawn(async move { recorder.close().await });
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(process::media().load(Ordering::Acquire));
    assert!(!process::sdk().load(Ordering::Acquire));
    let state = updates.borrow_and_update().clone();
    assert_eq!(state.snapshot.phase, RecorderPhase::Finalizing);
    assert!(state.report.is_none());
    assert!(!state.snapshot.source_ready);
    assert!(!close.is_finished());
    let bytes = std::fs::read(c.completion_path()).unwrap();
    let timing = c.completion().timing.unwrap();
    assert_eq!(
        timing.start_ms.to_bits(),
        c.start.local_start_ms().to_bits()
    );
    assert_eq!(timing.stop_ms.to_bits(), c.stop.local_stop_ms().to_bits());
    c.finish(Ok(()), 1).await;
    let report = close.await.unwrap().unwrap();
    assert!(!report.complete && !report.coverage_verified);
    assert_eq!(report.recording.recording_id, c.prepared.recording_id());
    assert_eq!(updates.borrow().snapshot.phase, RecorderPhase::Finished);
    assert!(!updates.borrow().snapshot.source_ready);
    assert_eq!(std::fs::read(c.completion_path()).unwrap(), bytes);
}

#[tokio::test]
async fn queued_start_then_stop_before_main_dispatch_never_opens_sdk_and_still_joins_finalizer() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    c.recorder().start(c.start.clone()).unwrap();
    c.recorder().stop(c.stop.clone()).unwrap();
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert_eq!(c.opens.get(), 0);
    assert_eq!(c.control.factories.load(Ordering::Acquire), 0);
    assert!(c.recorder().updates().borrow().report.is_none());
    assert!(c.completion().timing.is_none());
    sdk::free();
    c.finish(Ok(()), 0).await;
    assert_eq!(c.report().recording.recording_id, c.prepared.recording_id());
    assert_eq!(c.recorder().start(c.start.clone()), Err(Error::State));
}

#[tokio::test]
async fn dropped_prepared_recorder_keeps_consent_waiter_and_archive_owned_until_real_finalizer_join()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeFinish, false, false).await;
    let updates = c.recorder().updates();
    c.recorder.take();
    let consent = c.consent.take().unwrap();
    let close = tokio::spawn(async move { consent.close_ios_screen().await });
    c.until(|c| c.gate.entered()).await;
    c.held(false);
    assert!(!close.is_finished());
    assert_eq!(c.opens.get(), 0);
    assert!(updates.borrow().report.is_none());
    sdk::free();
    // The finalizer still owns its real capture lease before Archive::finish.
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
                timing: None,
            }
        ),
        Err(localtake_native_core::originals::OriginalError::Busy)
    ));
    c.finish(Ok(()), 0).await;
    close.await.unwrap().unwrap();
    assert!(!c.selection.lock().unwrap().locked());
    assert!(updates.borrow().report.is_some());
}

#[tokio::test]
async fn foreign_start_is_inert_and_foreign_stop_closes_once_without_relabeling_valid_prefix() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    let (_, _, foreign_start, foreign_stop) = crate::media_take::tests::plans();
    assert_eq!(c.recorder().start(foreign_start), Err(Error::State));
    c.main.poll();
    assert_eq!(c.opens.get(), 0);
    c.start_on_recorder_thread().await;
    c.frame().await;
    assert_eq!(c.recorder().stop(foreign_stop), Err(Error::State));
    assert_eq!(c.recorder().stop(c.stop.clone()), Err(Error::State));
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(c.completion().timing.is_none());
    c.finish(Err(Error::State), 1).await;
    assert_eq!(c.report().recording.recording_id, c.prepared.recording_id());
}

#[tokio::test]
async fn pending_sdk_start_interrupted_and_resumed_cannot_publish_recorder_report_before_late_ack_and_join()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, true, false).await;
    c.start_on_recorder_thread().await;
    c.lifecycle.suspend();
    c.lifecycle.resume();
    c.recorder().request_close();
    let deadline = Instant::now() + Duration::from_millis(30);
    while Instant::now() < deadline {
        c.main.poll();
        assert!(c.recorder().updates().borrow().report.is_none());
        tokio::task::yield_now().await;
    }
    assert_eq!(c.control.opens.load(Ordering::Acquire), 1);
    assert!(!c.control.stop_pending());
    c.control.cb().started(Ok(()));
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    c.finish(Err(Error::Interrupted), 0).await;
    assert_eq!(c.opens.get(), 1);
    assert!(c.report().segments.is_empty());
}

#[tokio::test]
async fn failed_main_opener_retires_prepared_reservation_only_after_actual_finalizer_report() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, true).await;
    c.start_on_recorder_thread().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert_eq!(c.control.drops.load(Ordering::Acquire), 1);
    assert!(c.recorder().updates().borrow().report.is_none());
    sdk::free();
    c.finish(Err(Error::Unavailable), 0).await;
    assert!(c.completion().timing.is_none());
    assert!(c.report().segments.is_empty());
}
