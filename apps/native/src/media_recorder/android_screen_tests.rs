//! Test-only entry into the real private Recorder with a projection channel.
#[path = "android_screen_sequence.rs"]
pub(crate) mod sequence;
use super::*;
use crate::{android_screen_frame::room::Channel, video_worker::codec::Synthetic};
use localtake_native_core::originals::{Archive, Completion, Recording, Report};
use std::{fs, path::PathBuf};
pub(crate) struct Fixture {
    take: Take,
    pub(crate) recording: Recording,
    root: tempfile::TempDir,
    archive: Option<Arc<Archive>>,
    camera: Option<Arc<video_source::macos::managed_test_source::Probe>>,
    plan: PreparedTake,
    start: Option<StartedTake>,
    camera_samples: u64,
}
pub(crate) struct Finished {
    pub(crate) snapshot: RecorderSnapshot,
    pub(crate) report: Report,
    pub(crate) completion: Completion,
}
pub(crate) fn release_layout(channel: Channel) {
    let spec = Spec::AndroidScreen {
        source: channel,
        label: "Synthetic Android screen".into(),
        codec: None,
    };
    drop(SourcePlan::new(vec![spec], None).unwrap());
}
pub(crate) fn release_layout_with_unobserved_update(first: Channel, latest: Channel) {
    let spec = |source| Spec::AndroidScreen {
        source,
        label: "Synthetic Android screen".into(),
        codec: None,
    };
    let initial = vec![spec(first)];
    let (updates, changes) = watch::channel(Arc::new(initial.clone()));
    let layout = SourcePlan::new(initial, Some(changes)).unwrap();
    updates.send_replace(Arc::new(vec![spec(latest)]));
    drop(layout);
}
impl Fixture {
    pub(crate) async fn new(
        channel: Channel,
        plan: PreparedTake,
        codec: Synthetic,
        mixed: bool,
    ) -> Self {
        Self::new_with_screen(channel, plan, codec, mixed, None).await
    }
    pub(crate) async fn new_with_screen(
        channel: Channel, plan: PreparedTake, codec: Synthetic, mixed: bool,
        screen: Option<localtake_native_core::live::Screen>,
    ) -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = Spec::AndroidScreen {
            source: channel,
            label: "Synthetic Android screen".into(),
            codec: Some(codec),
        }
        .with_original_mute(Arc::new(std::sync::atomic::AtomicBool::new(true)));
        let mut specs = vec![spec];
        let camera =
            mixed.then(|| Arc::new(video_source::macos::managed_test_source::Probe::default()));
        if let Some(camera) = &camera {
            specs.push(Spec::MacCamera {
                device_id: None,
                source: camera.factory(),
                live_source: None,
                settings: video_source::macos::managed_test_source::settings,
                label: "Synthetic camera".into(),
                codec: Some(Default::default()),
            });
        }
        let mut take = Take::default();
        take.screen_handle = screen;
        take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
        let tracks = take.tracks().unwrap().unwrap();
        assert!(matches!(
            tracks[0],
            media_take::TrackSpec::AndroidScreen { .. }
        ));
        let worker =
            media_take::Take::prepare(archive.clone(), plan.clone(), "Synthetic".into(), tracks)
                .await
                .unwrap();
        let recording = worker.recording.clone();
        assert_eq!(
            worker.tracks[0].settings["nativeAndroidScreenConsentRevision"],
            7
        );
        assert_eq!(
            worker.tracks[0].kind,
            localtake_native_core::originals::Kind::Screen
        );
        assert!(matches!(
            worker.inputs()[0],
            media_take::Input::AndroidScreen(_)
        ));
        take.attach(worker, &Default::default(), &Default::default())
            .unwrap();
        Self {
            take,
            recording,
            root,
            archive: Some(archive),
            camera,
            plan,
            start: None,
            camera_samples: 0,
        }
    }
    pub(crate) fn prepared(&self) -> bool {
        self.take.prepared()
    }
    pub(crate) fn start(&mut self, start: StartedTake) -> Result<(), String> {
        self.take.start(start.clone())?;
        self.start = Some(start);
        Ok(())
    }
    pub(crate) fn camera_sample(&mut self) {
        if let Some(camera) = &self.camera {
            let start = self.start.as_ref().unwrap();
            camera.sample(
                &self.plan,
                (start.local_start_ms() * 1000.).round() as u64
                    + self.camera_samples * 1_000_000 / 30,
                self.camera_samples,
            );
            self.camera_samples += 1;
        }
    }
    pub(crate) fn camera_codec(&self) -> Synthetic {
        self.take
            .slots
            .iter()
            .find_map(|slot| match &slot.spec {
                Spec::MacCamera { codec, .. } => codec.clone(),
                _ => None,
            })
            .unwrap()
    }
    pub(crate) fn camera_running(&self) -> bool {
        self.camera.as_ref().is_none_or(|c| c.running())
    }
    pub(crate) fn path(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
            .join("completion.json")
    }
    pub(crate) async fn finish(&mut self, stop: Option<StoppedTake>) -> Finished {
        let (updates, _) = watch::channel(RecorderSnapshot::default());
        self.take.finish(&updates, stop, String::new(), true).await;
        assert!(self.take.worker.is_none());
        let snapshot = updates.borrow().clone();
        assert_eq!(snapshot.phase, Phase::Finished);
        let completion = serde_json::from_slice(&fs::read(self.path()).unwrap()).unwrap();
        let report = self
            .archive
            .as_ref()
            .unwrap()
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        drop(self.archive.take());
        let reopened = Archive::open(self.root.path()).unwrap();
        let read = reopened
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        assert_eq!(read.complete, report.complete);
        assert_eq!(read.segments.len(), report.segments.len());
        for (a, b) in read.segments.iter().zip(&report.segments) {
            assert_eq!(a.sha256, b.sha256);
        }
        Finished {
            snapshot,
            report,
            completion,
        }
    }
}
