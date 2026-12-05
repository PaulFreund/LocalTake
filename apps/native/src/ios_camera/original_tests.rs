//! Actual Slint choices through room freeze, source/owner threads and saved
//! original segments. Only the device registration and AVC encoder are fake.
use super::*;
use crate::{
    device_ui,
    media_recorder::Spec,
    media_take, source_choices,
    video_source::{
        self, State,
        macos::managed_test_source::{self as sdk, Probe},
    },
    video_worker::{self, codec::Synthetic},
};
use localtake_native_core::{
    PreparedTake, Quality, StartedTake, StoppedTake,
    originals::{Archive, SourceState},
};
use std::time::{Duration, Instant};
const UID: &str = "private-synthetic-camera-identifier";

struct Harness {
    app: StudioWindow,
    ui: Rc<Ui<Rc<Fake>>>,
    fake: Rc<Fake>,
    life: Lifecycle,
    selection: source_choices::Selection,
    devices: Rc<device_ui::DeviceUi>,
    probe: Arc<Probe>,
}
impl Harness {
    fn new() -> Self {
        let (app, metadata, fake, life, _) = setup();
        metadata.shutdown();
        drop(metadata);
        *fake.list.borrow_mut() = list(&[UID, "private-camera-b"]);
        let selection: source_choices::Selection = Default::default();
        let devices = device_ui::bind_with_selection(&app, selection.clone());
        let probe = Arc::new(Probe::default());
        let live = probe.clone();
        let original = probe.clone();
        let ui = bind_original_sources_with(
            &app,
            devices.clone(),
            life.clone(),
            fake.clone(),
            selection.clone(),
            (
                Arc::new(move |camera, room| live.ios_live_factory(camera, room)),
                Arc::new(move |camera, room| original.ios_factory(camera, room)),
            ),
        );
        Self {
            app,
            ui,
            fake,
            life,
            selection,
            devices,
            probe,
        }
    }
    fn choose(&self) {
        self.app.invoke_query_ios_cameras();
        self.app.invoke_authorize_camera(0);
        assert!(self.app.get_source_error().is_empty());
    }
    fn freeze(
        &self,
    ) -> (
        video_source::Factory,
        video_source::LiveFactory,
        source_choices::Consent,
    ) {
        let (mut specs, room) = source_choices::freeze(self.selection.clone()).unwrap();
        assert_eq!(specs.len(), 1);
        let Spec::IosCamera {
            source,
            live_source: Some(live),
            label,
            settings,
            ..
        } = specs.remove(0)
        else {
            panic!("The actual UI must preserve the iOS original route through freeze");
        };
        assert_eq!(label, "Kamera 1");
        assert_eq!(settings(Quality::P720).width, 1280);
        (source, live, room)
    }
}
impl Drop for Harness {
    fn drop(&mut self) {
        self.probe.release_stop();
        self.ui.shutdown();
        self.devices.join();
    }
}
async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
struct Recording {
    take: media_take::Take,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    input: video_worker::Input,
    codec: Synthetic,
    archive: Arc<Archive>,
    root: tempfile::TempDir,
}
impl Recording {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (plan, start, stop) = video_source::macos::original_tests::plans_with_span(400, 300);
        let codec = Synthetic::default();
        let take = media_take::Take::prepare(
            archive.clone(),
            plan.clone(),
            "Synthetic UI camera room".into(),
            vec![media_take::TrackSpec::IosCamera {
                label: "Kamera 1".into(),
                settings: sdk::settings(Quality::P720),
                orientation: Orientation::Sensor,
                codec: Some(codec.clone()),
            }],
        )
        .await
        .unwrap();
        until(|| take.updates().iter().all(media_take::Updates::prepared)).await;
        let media_take::Input::Video(input) = take.inputs().remove(0) else {
            panic!("iOS video input");
        };
        Self {
            take,
            plan,
            start,
            stop,
            input,
            codec,
            archive,
            root,
        }
    }
    fn open(
        &self,
        factory: &video_source::Factory,
    ) -> video_source::Result<(video_source::Source, tokio::sync::watch::Receiver<State>)> {
        factory(
            self.plan.clone(),
            sdk::settings(Quality::P720),
            self.input.clone(),
        )
    }
}
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn normal_ui_choice_saves_nine_original_frames_and_reopens_the_same_archive() {
    headless(|_| {
        runtime().block_on(async {
            let h = Harness::new();
            assert_eq!(h.fake.reads.get(), 0);
            assert_eq!(h.fake.queries.get(), 0);
            assert_eq!(h.fake.asks.get(), 0);
            h.app.invoke_authorize_camera(0);
            assert!(h.selection.lock().unwrap().specs().is_empty());
            h.choose();
            let (original, old_live, room) = h.freeze();
            assert_eq!(h.probe.prepared.load(Ordering::Acquire), 0);
            assert_eq!(h.probe.starts.load(Ordering::Acquire), 0);
            let mut p = Recording::new().await;
            let (mut source, state) = p.open(&original).unwrap();
            until(|| !matches!(*state.borrow(), State::Preparing)).await;
            assert_eq!(*state.borrow(), State::Prepared);
            p.take.start(p.start.clone()).unwrap();
            source.start(p.start.clone()).unwrap();
            until(|| h.probe.running()).await;
            let start = (p.start.local_start_ms() * 1000.).round() as u64;
            for index in 0..9 {
                let at = start + index * 1_000_000 / 30;
                tokio::time::sleep_until((p.plan.origin() + Duration::from_micros(at)).into())
                    .await;
                h.probe.sample(&p.plan, at, index);
                until(|| p.codec.trace.lock().unwrap().pixels.len() >= index as usize).await;
            }
            source.request_close();
            source.close().await.unwrap();
            let report = p.take.close(Some(p.stop.clone())).await.unwrap();
            assert!(
                report.complete && report.coverage_verified,
                "{:?}",
                report.issues
            );
            assert_eq!(p.take.statuses()[0].state, SourceState::Saved);
            assert_eq!(report.tracks[0].label, "Kamera 1");
            assert!(
                report.tracks[0]
                    .settings
                    .contains_key("nativeIosCameraInput")
            );
            assert!(!serde_json::to_string(&report).unwrap().contains(UID));
            assert_eq!(
                *p.codec.trace.lock().unwrap().pixels,
                (40..49).collect::<Vec<_>>()
            );
            for count in [&h.probe.stops, &h.probe.drains, &h.probe.disposed] {
                assert_eq!(count.load(Ordering::Acquire), 1);
            }
            drop(room);
            assert!(matches!(
                old_live(Instant::now()),
                Err(video_source::Error::Unavailable)
            ));
            drop(p.take);
            drop(p.input);
            drop(p.archive);
            let reopened = Archive::open(p.root.path())
                .unwrap()
                .scan(
                    report.recording.recording_id,
                    report.recording.participant_id,
                )
                .unwrap();
            assert!(reopened.complete && reopened.coverage_verified);
            assert_eq!(reopened.segments.len(), report.segments.len());
            assert_eq!(h.fake.asks.get(), 0);
        })
    });
}

#[test]
fn ui_shutdown_revokes_both_routes_but_actual_stop_drain_and_join_are_still_required() {
    headless(|_| {
        runtime().block_on(async {
            let h = Harness::new();
            h.choose();
            let (original, live, _room) = h.freeze();
            let mut p = Recording::new().await;
            let (mut source, state) = p.open(&original).unwrap();
            until(|| !matches!(*state.borrow(), State::Preparing)).await;
            assert_eq!(*state.borrow(), State::Prepared);
            h.probe.hold_stop();
            struct Release(Arc<Probe>);
            impl Drop for Release {
                fn drop(&mut self) {
                    self.0.release_stop();
                }
            }
            let _release = Release(h.probe.clone());
            h.ui.shutdown();
            assert!(matches!(
                live(Instant::now()),
                Err(video_source::Error::Unavailable)
            ));
            source.request_close();
            let result = {
                let closing = source.close();
                tokio::pin!(closing);
                tokio::select! {
                    _ = &mut closing => panic!("UI shutdown cannot prove a held native stop"),
                    _ = until(|| h.probe.stops.load(Ordering::Acquire) == 1) => {}
                }
                assert_eq!(h.probe.drains.load(Ordering::Acquire), 0);
                assert_eq!(h.probe.disposed.load(Ordering::Acquire), 0);
                h.probe.release_stop();
                closing.await
            };
            // Explicit close and the observed revocation race; both still require
            // the same real stop, drain and source-thread join.
            assert!(matches!(
                result,
                Ok(()) | Err(video_source::Error::Unavailable)
            ));
            assert_eq!(h.probe.drains.load(Ordering::Acquire), 1);
            assert_eq!(h.probe.disposed.load(Ordering::Acquire), 1);
            assert_eq!(h.probe.starts.load(Ordering::Acquire), 0);
            assert!(!p.take.close(None).await.unwrap().complete);
        })
    });
}

#[test]
fn fresh_same_uid_choice_never_revives_either_previous_room_factory() {
    headless(|_| {
        runtime().block_on(async {
            let h = Harness::new();
            h.choose();
            let (old, old_live, room) = h.freeze();
            drop(room);
            h.life.suspend();
            h.life.resume();
            h.app.invoke_refresh_camera_permission();
            h.app.invoke_authorize_camera(0);
            assert!(!h.selection.lock().unwrap().has_camera());
            assert!(source_choices::freeze(h.selection.clone()).is_none());
            *h.fake.list.borrow_mut() = list(&[UID]);
            h.app.invoke_query_ios_cameras();
            h.app.invoke_replace_camera(0, 0);
            assert!(h.app.get_source_error().is_empty());
            let (fresh, _, _room) = h.freeze();
            let mut p = Recording::new().await;
            assert!(matches!(
                p.open(&old),
                Err(video_source::Error::Unavailable)
            ));
            assert!(matches!(
                old_live(Instant::now()),
                Err(video_source::Error::Unavailable)
            ));
            assert_eq!(h.probe.prepared.load(Ordering::Acquire), 0);
            p.take.close(None).await.unwrap();
            let mut p = Recording::new().await;
            let (mut source, state) = p.open(&fresh).unwrap();
            until(|| !matches!(*state.borrow(), State::Preparing)).await;
            assert_eq!(*state.borrow(), State::Prepared);
            source.close().await.unwrap();
            assert_eq!(h.probe.prepared.load(Ordering::Acquire), 1);
            p.take.close(None).await.unwrap();
        })
    });
}

#[test]
fn original_camera_replace_and_remove_preserve_existing_microphone_consent() {
    headless(|_| {
        let h = Harness::new();
        h.selection
            .lock()
            .unwrap()
            .add(Kind::Input, "private-audio".into(), "Microphone".into())
            .unwrap();
        h.selection.lock().unwrap().choose_audio(true).unwrap();
        h.choose();
        h.app.invoke_choose_live(true);
        h.app.invoke_replace_camera(0, 1);
        assert!(!h.app.get_source_error().is_empty());
        h.app.invoke_replace_camera(1, 1);
        assert!(h.app.get_source_error().is_empty());
        // A replacement keeps the existing live choice.
        assert!(h.selection.lock().unwrap().live_requested());
        let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
        assert!(matches!(specs[1], Spec::IosCamera { .. }));
        h.app.invoke_remove_source(1);
        assert_eq!(h.selection.lock().unwrap().len(), 2);
        drop(room);
        h.app.invoke_remove_source(1);
        let choices = h.selection.lock().unwrap();
        assert_eq!(choices.len(), 1);
        assert!(choices.has_microphone() && choices.audio_requested());
        assert_eq!(h.fake.asks.get(), 0);
        assert_eq!(h.probe.prepared.load(Ordering::Acquire), 0);
    });
}

#[test]
fn original_camera_room_actions_keep_the_catalog_grant_and_only_edit_the_camera() {
    headless(|_| {
        let h = Harness::new();
        h.choose();
        h.selection
            .lock()
            .unwrap()
            .add(crate::devices::Kind::Input, "synthetic-fixed-mic".into(), "Mic".into())
            .unwrap();
        let (_, consent) = source_choices::freeze(h.selection.clone()).unwrap();
        let mut sources = consent.source_updates();
        sources.borrow_and_update();
        h.app.set_connected(true);
        h.app.set_source_choice_locked(true);
        h.app.set_recording_phase(1);
        let reads = h.fake.reads.get();
        h.app.invoke_query_ios_cameras();
        h.app.invoke_replace_camera(0, 1);
        h.app.invoke_remove_ios_room_camera(0);
        assert_eq!(h.fake.reads.get(), reads);
        assert!(!sources.has_changed().unwrap());

        h.app.set_recording_phase(2);
        let queries = h.fake.queries.get();
        *h.fake.list.borrow_mut() = list(&[UID, "private-camera-b"]);
        h.app.invoke_query_ios_cameras();
        assert_eq!(h.fake.queries.get(), queries + 1);
        assert!(h.selection.lock().unwrap().has_camera());
        assert!(!sources.has_changed().unwrap());
        h.app.invoke_remove_ios_room_camera(1);
        assert!(!h.app.get_source_error().is_empty());
        assert!(!sources.has_changed().unwrap());

        h.app.invoke_replace_camera(0, 1);
        assert!(h.app.get_source_error().is_empty(), "{}", h.app.get_source_error());
        assert_eq!(h.app.get_camera_source(), 0);
        assert_eq!(h.app.get_camera_choice(), 1);
        assert!(sources.has_changed().unwrap());
        sources.borrow_and_update();
        h.app.invoke_remove_ios_room_camera(0);
        assert_eq!(sources.borrow_and_update().len(), 1);
        assert!(h.selection.lock().unwrap().has_microphone());
        h.app.invoke_authorize_camera(0);
        assert!(h.app.get_source_error().is_empty(), "{}", h.app.get_source_error());
        assert_eq!(sources.borrow_and_update().len(), 2);
        drop(consent);
    });
}
