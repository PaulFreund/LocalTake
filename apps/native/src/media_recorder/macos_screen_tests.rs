//! Test-only access to the real private multitrack recorder, no source stub.
use super::*;
use crate::{macos_screen::room::Channel, video_encoder::macos::screen::session_fixture::Factory};
use localtake_native_core::originals::{Archive, Completion, Recording, Report};
use std::{fs, path::PathBuf};

pub(crate) struct Fixture {
    take: Take,
    pub(crate) plan: PreparedTake,
    pub(crate) recording: Recording,
    root: tempfile::TempDir,
    archive: Option<Arc<Archive>>,
    camera: Option<Arc<video_source::macos::managed_test_source::Probe>>,
    camera_start: Option<StartedTake>,
    camera_samples: u64,
}
pub(crate) struct Finished {
    pub(crate) snapshot: RecorderSnapshot,
    pub(crate) report: Report,
    pub(crate) completion: Completion,
}
pub(crate) fn release_layout(channel: Channel) {
    let spec = Spec::MacScreen {
        source: channel,
        settings: video_source::macos::managed_test_source::settings,
        label: "Synthetic screen".into(),
        codec: None,
    };
    drop(SourcePlan::new(vec![spec], None).unwrap());
}
impl Fixture {
    pub(crate) async fn new(
        channel: Channel,
        plan: PreparedTake,
        settings: fn(Quality) -> Settings,
        codec: Factory,
        screen: localtake_native_core::live::Screen,
    ) -> Self {
        Self::new_with_camera(channel, plan, settings, codec, screen, false).await
    }
    pub(crate) async fn new_with_camera(
        channel: Channel,
        plan: PreparedTake,
        settings: fn(Quality) -> Settings,
        codec: Factory,
        screen: localtake_native_core::live::Screen,
        mixed: bool,
    ) -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = Spec::MacScreen {
            source: channel,
            settings,
            label: "Synthetic screen".into(),
            codec: Some(codec),
        }
        .with_original_mute(Arc::new(std::sync::atomic::AtomicBool::new(true)));
        let mut take = Take::default();
        take.screen_handle = Some(screen);
        let camera =
            mixed.then(|| Arc::new(video_source::macos::managed_test_source::Probe::default()));
        let mut specs = vec![spec];
        if let Some(camera) = &camera {
            specs.push(Spec::MacCamera {
                device_id: None,
                live_source: None,
                source: camera.factory(),
                settings: video_source::macos::managed_test_source::settings,
                label: "Synthetic camera".into(),
                codec: Some(Default::default()),
            });
        }
        take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
        let specs = take.tracks().unwrap().unwrap();
        assert!(matches!(specs[0], media_take::TrackSpec::MacScreen { .. }));
        let worker =
            media_take::Take::prepare(archive.clone(), plan.clone(), "Synthetic".into(), specs)
                .await
                .unwrap();
        let recording = worker.recording.clone();
        assert_eq!(
            worker.tracks[0].kind,
            localtake_native_core::originals::Kind::Screen
        );
        assert_eq!(worker.tracks[0].clock, plan.clock().original());
        assert_eq!(
            worker.tracks[0].settings["nativeMacScreenInput"],
            crate::video_worker::macos_screen::MARKER
        );
        assert_eq!(
            worker.tracks[0].settings["nativeMacScreenConsentRevision"],
            7
        );
        assert!(matches!(
            worker.inputs()[0],
            media_take::Input::MacScreen(_)
        ));
        take.attach(worker, &Default::default(), &Default::default())
            .unwrap();
        Self {
            take,
            plan,
            recording,
            root,
            archive: Some(archive),
            camera,
            camera_start: None,
            camera_samples: 0,
        }
    }
    pub(crate) fn prepared(&self) -> bool {
        self.take.prepared()
    }
    pub(crate) fn live_screen(&self) -> localtake_native_core::live::Screen {
        self.take.screen_handle.clone().unwrap()
    }
    pub(crate) fn start(&mut self, start: StartedTake) -> Result<(), String> {
        self.take.start(start.clone())?;
        self.camera_start = Some(start);
        Ok(())
    }
    pub(crate) fn camera_running(&self) -> bool {
        self.camera.as_ref().is_none_or(|c| c.running())
    }
    pub(crate) fn camera_codec(&self) -> Option<crate::video_worker::codec::Synthetic> {
        self.take.slots.iter().find_map(|slot| match &slot.spec {
            Spec::MacCamera { codec, .. } => codec.clone(),
            _ => None,
        })
    }
    pub(crate) fn camera_sample(&mut self) {
        if let Some(camera) = &self.camera {
            let at = (self.camera_start.as_ref().unwrap().local_start_ms() * 1000.).round() as u64;
            camera.sample(
                &self.plan,
                at + self.camera_samples * 1_000_000 / 30,
                self.camera_samples,
            );
            self.camera_samples += 1;
        }
    }
    pub(crate) fn input(&self) -> crate::video_worker::Input {
        let media_take::Input::MacScreen(input) =
            self.take.worker.as_ref().unwrap().inputs().remove(0)
        else {
            unreachable!()
        };
        input
    }
    pub(crate) fn completion_path(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
            .join("completion.json")
    }
    pub(crate) async fn finish(mut self, stop: Option<StoppedTake>) -> Finished {
        let (updates, _) = watch::channel(RecorderSnapshot::default());
        self.take.finish(&updates, stop, String::new(), true).await;
        assert!(self.take.worker.is_none());
        let snapshot = updates.borrow().clone();
        assert_eq!(snapshot.phase, Phase::Finished);
        let completion =
            serde_json::from_slice(&fs::read(self.completion_path()).unwrap()).unwrap();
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
