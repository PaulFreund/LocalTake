//! Private room owner over the real guarded iOS source/codec/store threads.
//! SDK registration and AVC output are explicitly synthetic; no camera opens.
use super::*;
use crate::{
    video_source::{
        ios::Camera,
        macos::managed_test_source::{self as source, Probe},
    },
    video_worker,
};
use localtake_native_core::{
    Lifecycle,
    originals::{Archive, Completion, Report},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[cfg(any(windows, target_os = "macos"))]
#[path = "ios_camera_tests/devices.rs"]
mod devices;

async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
struct Fixture {
    // Retire the managed take before its camera authority and temporary files.
    take: Take,
    _camera: Camera,
    room: Arc<AtomicBool>,
    probe: Arc<Probe>,
    companion: Option<Arc<Probe>>,
    codecs: Vec<video_worker::codec::Synthetic>,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    recording: localtake_native_core::originals::Recording,
    root: tempfile::TempDir,
    archive: Option<Arc<Archive>>,
    updates: watch::Sender<RecorderSnapshot>,
}
impl Fixture {
    async fn prepared(mixed: bool, mute: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (plan, start, stop) = video_source::macos::original_tests::plans_with_span(400, 300);
        let camera = Camera::selected(
            "private-synthetic-camera-identifier".into(),
            Lifecycle::default(),
        )
        .unwrap();
        let room = Arc::new(AtomicBool::new(true));
        let probe = Arc::new(Probe::default());
        let codec = video_worker::codec::Synthetic::default();
        let mut specs = vec![
            Spec::IosCamera {
                device_id: None,
                source: probe.ios_factory(&camera, room.clone()),
                live_source: None,
                settings: source::settings,
                orientation: video_source::ios::orientation::Orientation::Sensor,
                // Platform selection must not depend on a misleading display label.
                label: "Mac camera label".into(),
                codec: Some(codec.clone()),
            }
            .with_original_mute(Arc::new(AtomicBool::new(mute))),
        ];
        let companion = mixed.then(|| Arc::new(Probe::default()));
        let mut codecs = vec![codec];
        if let Some(p) = &companion {
            let codec = video_worker::codec::Synthetic::default();
            specs.push(Spec::MacCamera {
                device_id: None,
                live_source: None,
                source: p.factory(),
                settings: source::settings,
                label: "iOS camera label".into(),
                codec: Some(codec.clone()),
            });
            codecs.push(codec);
        }
        let mut take = Take::default();
        take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
        let tracks = take.tracks().unwrap().unwrap();
        assert!(matches!(tracks[0], media_take::TrackSpec::IosCamera { .. }));
        let worker = media_take::Take::prepare(
            archive.clone(),
            plan.clone(),
            "Synthetic room owner".into(),
            tracks,
        )
        .await
        .unwrap();
        assert_eq!(worker.tracks[0].clock, plan.clock().original());
        assert_eq!(
            worker.tracks[0].settings["nativeIosCameraInput"],
            video_worker::macos_camera::MARKER
        );
        assert_eq!(
            worker.tracks[0].settings["nativeIosCameraOrientation"],
            "sensor-rotation0-unmirrored-no-display-transform"
        );
        assert!(
            !worker.tracks[0]
                .settings
                .contains_key("nativeMacCameraInput")
        );
        if mixed {
            assert_ne!(worker.tracks[0].track_id, worker.tracks[1].track_id);
            assert_eq!(
                worker.tracks[1].settings["nativeMacCameraInput"],
                video_worker::macos_camera::MARKER
            );
            assert!(
                !worker.tracks[1]
                    .settings
                    .contains_key("nativeIosCameraInput")
            );
        }
        let recording = worker.recording.clone();
        take.attach(worker, &Default::default(), &Default::default())
            .unwrap();
        until(|| take.prepared()).await;
        assert_eq!(probe.starts.load(Ordering::Acquire), 0);
        assert!(codecs.iter().all(|c| c.trace.lock().unwrap().primed == 1));
        let (updates, _) = watch::channel(RecorderSnapshot::default());
        Self {
            take,
            _camera: camera,
            room,
            probe,
            companion,
            codecs,
            plan,
            start,
            stop,
            recording,
            root,
            archive: Some(archive),
            updates,
        }
    }
    fn base(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
    }
    fn completion(&self) -> Completion {
        serde_json::from_slice(&fs::read(self.base().join("completion.json")).unwrap()).unwrap()
    }
    async fn start(&mut self) {
        self.take.start(self.start.clone()).unwrap();
        until(|| self.probe.running() && self.companion.as_ref().is_none_or(|p| p.running())).await;
        assert_eq!(self.probe.starts.load(Ordering::Acquire), 1);
    }
    async fn frames(&self, count: u64) {
        let start = (self.start.local_start_ms() * 1000.).round() as u64;
        for n in 0..count {
            let at = start + n * 1_000_000 / 30;
            tokio::time::sleep_until((self.plan.origin() + Duration::from_micros(at)).into()).await;
            self.probe.sample(&self.plan, at, n);
            if let Some(p) = &self.companion {
                p.sample(&self.plan, at, n);
            }
            until(|| {
                self.codecs
                    .iter()
                    .all(|c| c.trace.lock().unwrap().pixels.len() >= n as usize)
            })
            .await;
        }
    }
    async fn finish(&mut self) -> Report {
        self.take
            .finish(&self.updates, Some(self.stop.clone()), String::new(), true)
            .await;
        assert_eq!(self.updates.borrow().phase, Phase::Finished);
        for probe in std::iter::once(&self.probe).chain(self.companion.iter()) {
            assert_eq!(probe.stops.load(Ordering::Acquire), 1);
            assert_eq!(probe.drains.load(Ordering::Acquire), 1);
            assert_eq!(probe.disposed.load(Ordering::Acquire), 1);
        }
        assert!(
            self.codecs
                .iter()
                .all(|c| c.trace.lock().unwrap().dropped == 1)
        );
        self.archive
            .as_ref()
            .unwrap()
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap()
    }
    fn reopen(&mut self) -> Report {
        assert!(self.take.worker.is_none());
        drop(self.archive.take());
        let archive = Arc::new(Archive::open(self.root.path()).unwrap());
        let report = archive
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        self.archive = Some(archive);
        report
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.probe.release_stop();
        if let Some(p) = &self.companion {
            p.release_stop();
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn explicit_ios_room_original_uses_ios_worker_and_persists_shared_completion() {
    let mut f = Fixture::prepared(false, false).await;
    f.start().await;
    f.frames(9).await;
    let report = f.finish().await;
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(report.tracks.len(), 1);
    assert_eq!(f.codecs[0].trace.lock().unwrap().pixels.len(), 9);
    assert_eq!(f.completion().sources[0].state, SourceState::Saved);
    // Compare the persisted JSON representation. A JSON read can round the
    // binary f64 by one ULP; it must still encode this exact declared window.
    let expected = localtake_native_core::originals::CaptureWindow {
        start_ms: f.start.local_start_ms(),
        stop_ms: f.stop.local_stop_ms(),
    };
    let expected = serde_json::from_slice::<localtake_native_core::originals::CaptureWindow>(
        &serde_json::to_vec(&expected).unwrap(),
    )
    .unwrap();
    assert_eq!(f.completion().timing, Some(expected));
    assert!(
        !fs::read_to_string(f.base().join("recording.json"))
            .unwrap()
            .contains("private-synthetic-camera-identifier")
    );
    let reopened = f.reopen();
    assert!(reopened.complete && reopened.coverage_verified);
    assert_eq!(reopened.segments.len(), report.segments.len());
    assert_eq!(reopened.tracks[0].settings, report.tracks[0].settings);
}

#[tokio::test(flavor = "current_thread")]
async fn explicit_ios_and_mac_tracks_keep_distinct_metadata_under_one_completion() {
    let mut f = Fixture::prepared(true, false).await;
    f.start().await;
    f.frames(9).await;
    let report = f.finish().await;
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(f.completion().sources.len(), 2);
    assert!(
        f.completion()
            .sources
            .iter()
            .all(|s| s.state == SourceState::Saved)
    );
    assert!(
        f.codecs
            .iter()
            .all(|c| c.trace.lock().unwrap().pixels.len() == 9)
    );
    assert_eq!(report.recording.track_ids.len(), 2);
    let reopened = f.reopen();
    assert!(reopened.complete && reopened.coverage_verified);
    assert_eq!(reopened.tracks.len(), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn room_revocation_preserves_admitted_ios_prefix_as_partial_after_join_and_reopen() {
    let mut f = Fixture::prepared(false, false).await;
    f.start().await;
    f.frames(3).await;
    f.room.store(false, Ordering::Release);
    until(|| f.take.slots[0].provider.as_ref().unwrap().ended().is_some()).await;
    let report = f.finish().await;
    assert!(!report.complete);
    assert_eq!(f.completion().sources[0].state, SourceState::Partial);
    assert!(f.completion().sources[0].error.is_some());
    assert_eq!(f.codecs[0].trace.lock().unwrap().pixels.len(), 3);
    let reopened = f.reopen();
    assert!(!reopened.complete);
    assert_eq!(reopened.segments.len(), report.segments.len());
}

#[tokio::test(flavor = "current_thread")]
async fn cancelled_ios_finish_keeps_completion_behind_actual_sdk_drain_and_join() {
    let mut f = Fixture::prepared(false, false).await;
    f.start().await;
    f.frames(9).await;
    f.probe.hold_stop();
    {
        let end = f
            .take
            .finish(&f.updates, Some(f.stop.clone()), String::new(), true);
        tokio::pin!(end);
        // Cancel only after the actual SDK stop entered the held gate. Test
        // scheduler delays cannot substitute for observing that barrier.
        tokio::select! {
            _ = &mut end => panic!("completion before held SDK stop released"),
            _ = until(|| f.probe.stops.load(Ordering::Acquire) == 1) => {},
        }
    }
    assert_eq!(f.updates.borrow().phase, Phase::Finalizing);
    assert_eq!(f.probe.stops.load(Ordering::Acquire), 1);
    assert_eq!(f.probe.drains.load(Ordering::Acquire), 0);
    assert_eq!(f.codecs[0].trace.lock().unwrap().finished, 0);
    assert!(!f.base().join("completion.json").exists());
    f.probe.release_stop();
    let report = f.finish().await;
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert!(f.reopen().complete);
}

#[tokio::test(flavor = "current_thread")]
async fn ios_original_mute_changes_only_original_pixels_and_persists_warning() {
    let mut f = Fixture::prepared(false, true).await;
    f.start().await;
    f.frames(9).await;
    let report = f.finish().await;
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    let trace = f.codecs[0].trace.lock().unwrap();
    assert_eq!(trace.pixels.len(), 9);
    assert!(trace.pixels.iter().all(|p| *p == 16));
    drop(trace);
    assert!(
        f.completion().sources[0]
            .warning
            .as_ref()
            .unwrap()
            .contains('9')
    );
    assert!(f.reopen().complete);
}

#[tokio::test(flavor = "current_thread")]
async fn foreign_start_cannot_arm_ios_room_source_or_complete_empty_originals() {
    let mut f = Fixture::prepared(false, false).await;
    let (_, foreign, _) = video_source::macos::original_tests::plans_with_span(400, 300);
    assert!(f.take.start(foreign).is_err());
    assert_eq!(f.probe.starts.load(Ordering::Acquire), 0);
    drop(std::mem::take(&mut f.take));
    assert_eq!(f.probe.drains.load(Ordering::Acquire), 1);
    assert_eq!(f.probe.disposed.load(Ordering::Acquire), 1);
    assert_eq!(f.codecs[0].trace.lock().unwrap().dropped, 1);
    assert!(!f.reopen().complete);
    assert!(f.reopen().segments.is_empty());
}
