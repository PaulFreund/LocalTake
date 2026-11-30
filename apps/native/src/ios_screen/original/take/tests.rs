use super::*;
use crate::ios_screen::process::{self, fixture as sdk};
use crate::video_encoder::macos::ios_screen::original::fixture::{Factory, Gate};
use localtake_native_core::{
    Lifecycle,
    originals::{Completion, OriginalError},
};
use std::{path::PathBuf, sync::atomic::Ordering, thread, time::Duration};

struct Case {
    root: tempfile::TempDir,
    archive: Arc<Archive>,
    take: Take<sdk::Fake>,
    prepared: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    scope: Scope,
    control: Arc<sdk::Control>,
    codec: Factory,
}
impl Case {
    async fn new() -> Self {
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
        let take = Take::prepare(
            archive.clone(),
            prepared.clone(),
            Spec {
                participant_name: "Synthetic draft take".into(),
                label: "iOS draft screen".into(),
                settings: sdk::settings(),
            },
        )
        .await
        .unwrap();
        let scope = Scope::new(prepared.origin(), Lifecycle::default());
        Self {
            root,
            archive,
            take,
            prepared,
            start,
            stop,
            scope,
            control: Arc::new(sdk::Control::default()),
            codec: Factory::default(),
        }
    }
    fn boot(&mut self, proposed: impl FnMut(&Frame) -> Result<Time> + Send + 'static) {
        let control = self.control.clone();
        let codec = self.codec.clone();
        self.take
            .start(
                self.start.clone(),
                &self.scope,
                sdk::PLAN,
                move |p| control.backend(p),
                Arc::new(|| {}),
                move || codec.create(sdk::settings()).map_err(|_| Error::Platform),
                proposed,
            )
            .unwrap();
        self.control.frame(true);
        sdk::wait(|| self.codec.0.lock().unwrap().inputs.len() == 2);
    }
    fn ordinary(&mut self) {
        let at = (self.start.local_start_ms() * 1000.).round() as u64;
        self.boot(move |_| {
            Ok(Time {
                timestamp_us: at,
                duration_us: 100_000,
            })
        });
    }
    fn completion_path(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.prepared.recording_id().to_string())
            .join(self.prepared.participant_id().to_string())
            .join("completion.json")
    }
    fn busy(&self) {
        assert!(!self.completion_path().exists());
        assert!(matches!(
            self.archive.finish(
                self.take.recording(),
                &Completion {
                    format_version: 1,
                    recording_id: self.prepared.recording_id(),
                    participant_id: self.prepared.participant_id(),
                    finished_at: "2026-11-14T00:00:00Z".into(),
                    sources: vec![Output::default().source(self.take.track())],
                    issues: vec![],
                    timing: None,
                }
            ),
            Err(OriginalError::Busy)
        ));
    }
    fn ack(&mut self) {
        sdk::wait(|| {
            self.take.poll();
            self.control.stop_pending()
        });
        self.control.stop_ack();
    }
    fn finish(&mut self) -> Report {
        let mut result = None;
        sdk::wait(|| {
            result = self.take.poll();
            result.is_some()
        });
        let report = result.unwrap().unwrap();
        assert!(!report.complete);
        assert!(!report.coverage_verified);
        assert_eq!(report.recording.recording_id, self.prepared.recording_id());
        assert_eq!(
            report.recording.participant_id,
            self.prepared.participant_id()
        );
        assert_eq!(report.recording.room_id, Some(self.prepared.room_id()));
        assert_eq!(report.tracks.len(), 1);
        assert_eq!(report.tracks[0].track_id, self.take.track().track_id);
        assert!(
            report.tracks[0]
                .settings
                .contains_key("nativeIosScreenDraft")
        );
        assert_eq!(self.take.status().captured_seconds, 0.);
        assert_ne!(self.take.status().state, SourceState::Saved);
        sdk::free();
        report
    }
    fn completed(&self) -> Completion {
        serde_json::from_slice(&std::fs::read(self.completion_path()).unwrap()).unwrap()
    }
    fn codec_joined(&self) {
        let trace = self.codec.0.lock().unwrap();
        assert_eq!(trace.creates, 1);
        assert_eq!(trace.drops, 1);
        assert!(!trace.threads.is_empty());
        assert!(trace.threads.iter().all(|t| *t == trace.threads[0]));
        assert_ne!(trace.threads[0], thread::current().id());
        assert_eq!(self.control.drops.load(Ordering::Acquire), 1);
    }
}
struct Held(Arc<Gate>);
impl Drop for Held {
    fn drop(&mut self) {
        let mut state = self.0.0.lock().unwrap();
        state.0 = true;
        self.0.1.notify_all();
        let (state, timeout) = self
            .0
            .1
            .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
            .unwrap();
        assert!(
            !timeout.timed_out() && state.1,
            "draft take held consumer destructor deadline"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn shared_take_finalizer_waits_for_actual_consumer_join_even_after_stored_output_and_sdk_end()
{
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new().await;
    let gate = Arc::new(Gate::default());
    let held = Held(gate.clone());
    let at = (c.start.local_start_ms() * 1000.).round() as u64;
    c.boot(move |_| {
        let _keep = &held;
        Ok(Time {
            timestamp_us: at,
            duration_us: 100_000,
        })
    });
    c.take.request_close(Some(c.stop.clone())).unwrap();
    c.ack();
    sdk::wait(|| {
        c.take.poll();
        gate.entered() && c.control.drops.load(Ordering::Acquire) == 1
    });
    assert_eq!(c.codec.0.lock().unwrap().drops, 1);
    assert_eq!(c.take.output.lock().unwrap().as_ref().unwrap().segments, 1);
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!c.scope.ended());
    assert_eq!(c.take.status().state, SourceState::Finalizing);
    assert!(c.take.poll().is_none());
    c.busy();
    gate.open();
    let report = c.finish();
    c.codec_joined();
    assert_eq!(report.segments.len(), 1);
    assert_eq!(c.take.phase(), Some(Phase::Ended(Ok(()))));
    assert_eq!(c.take.status().state, SourceState::Partial);
    assert_eq!(c.take.status().saved_seconds, 0.1);
    let done = c.completed();
    assert_eq!(done.sources, vec![c.take.status()]);
    assert_eq!(done.timing.unwrap().start_ms, c.start.local_start_ms());
    assert!(c.scope.ended());
}

#[tokio::test(flavor = "current_thread")]
async fn joined_store_output_cannot_finalize_take_before_the_real_sdk_stop_reply() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new().await;
    c.ordinary();
    c.take.request_close(Some(c.stop.clone())).unwrap();
    sdk::wait(|| {
        c.take.poll();
        c.take.output.lock().unwrap().is_some() && c.control.stop_pending()
    });
    assert_eq!(c.codec.0.lock().unwrap().drops, 1);
    assert_eq!(c.control.drops.load(Ordering::Acquire), 0);
    assert!(process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(c.take.poll().is_none());
    c.busy();
    c.control.stop_ack();
    assert_eq!(c.finish().segments.len(), 1);
    c.codec_joined();
    assert_eq!(c.completed().sources[0].state, SourceState::Partial);
}

#[tokio::test(flavor = "current_thread")]
async fn foreign_start_and_room_fail_before_sdk_factory_then_original_binding_survives_finalization()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new().await;
    let (_, other, foreign, _) = crate::media_take::tests::plans();
    let wrong_scope = Scope::new(other.origin(), Lifecycle::default());
    let before =
        std::fs::read(c.completion_path().parent().unwrap().join("recording.json")).unwrap();
    for (start, scope) in [(foreign, &c.scope), (c.start.clone(), &wrong_scope)] {
        let control = c.control.clone();
        let codec = c.codec.clone();
        assert_eq!(
            c.take.start(
                start,
                scope,
                sdk::PLAN,
                move |p| control.backend(p),
                Arc::new(|| {}),
                move || codec.create(sdk::settings()).map_err(|_| Error::Platform),
                |_| Err(Error::State)
            ),
            Err(Error::State)
        );
    }
    assert_eq!(c.control.factories.load(Ordering::Acquire), 0);
    assert_eq!(c.codec.0.lock().unwrap().creates, 0);
    assert_eq!(
        std::fs::read(c.completion_path().parent().unwrap().join("recording.json")).unwrap(),
        before
    );
    c.ordinary();
    c.take.request_close(Some(c.stop.clone())).unwrap();
    c.ack();
    assert_eq!(c.finish().segments.len(), 1);
    c.codec_joined();
    let done = c.completed();
    assert_eq!(done.recording_id, c.prepared.recording_id());
    assert_eq!(done.participant_id, c.prepared.participant_id());
    assert_eq!(done.sources[0].track_id, c.take.track().track_id);
}

#[tokio::test(flavor = "current_thread")]
async fn invalid_stop_closes_and_saves_the_bound_prefix_without_fabricating_a_capture_window() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new().await;
    c.ordinary();
    let (_, _, _, foreign) = crate::media_take::tests::plans();
    assert_eq!(c.take.request_close(Some(foreign)), Err(Error::State));
    // A later good Stop cannot rewrite an already closing take.
    c.take.request_close(Some(c.stop.clone())).unwrap();
    c.ack();
    assert_eq!(c.finish().segments.len(), 1);
    c.codec_joined();
    assert!(matches!(c.take.phase(), Some(Phase::Ended(Err(_)))));
    let done = c.completed();
    assert!(done.timing.is_none());
    assert!(
        done.issues
            .iter()
            .any(|s| s.contains("ohne gültigen gemeinsamen Stop"))
    );
    assert_eq!(done.sources[0].state, SourceState::Partial);
    assert_eq!(done.sources[0].captured_seconds, 0.);
}

#[tokio::test(flavor = "current_thread")]
async fn proposal_panic_really_joins_codec_and_store_then_persists_failed_after_sdk_retirement() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new().await;
    let control = c.control.clone();
    let codec = c.codec.clone();
    c.take
        .start(
            c.start.clone(),
            &c.scope,
            sdk::PLAN,
            move |p| control.backend(p),
            Arc::new(|| {}),
            move || codec.create(sdk::settings()).map_err(|_| Error::Platform),
            |_| panic!("synthetic proposed-time failure"),
        )
        .unwrap();
    c.control.frame(true);
    sdk::wait(|| {
        c.take.poll();
        c.codec.0.lock().unwrap().drops == 1 && c.control.stop_pending()
    });
    assert!(c.take.output.lock().unwrap().is_none());
    assert!(c.take.poll().is_none());
    c.busy();
    c.control.stop_ack();
    assert!(c.finish().segments.is_empty());
    c.codec_joined();
    assert_eq!(c.take.phase(), Some(Phase::Ended(Err(Error::Thread))));
    assert_eq!(c.take.status().state, SourceState::Failed);
    assert_eq!(c.completed().sources[0].state, SourceState::Failed);
}

#[tokio::test(flavor = "current_thread")]
async fn unstarted_draft_uses_standard_finalizer_and_repeated_polls_preserve_immutable_completion()
{
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let mut c = Case::new().await;
    assert_eq!(c.take.request_close(None), Err(Error::State));
    assert!(c.finish().segments.is_empty());
    assert_eq!(c.take.status().state, SourceState::Failed);
    assert_eq!(c.control.factories.load(Ordering::Acquire), 0);
    assert_eq!(c.codec.0.lock().unwrap().creates, 0);
    let before = std::fs::read(c.completion_path()).unwrap();
    for _ in 0..5 {
        assert!(c.take.poll().unwrap().is_ok());
    }
    assert_eq!(std::fs::read(c.completion_path()).unwrap(), before);
    assert!(c.completed().timing.is_none());
    let Case {
        root,
        archive,
        take,
        ..
    } = c;
    // All actual finalizer handles joined: reopening is immediately possible.
    drop(take);
    drop(archive);
    assert!(Archive::open(root.path()).is_ok());
}
