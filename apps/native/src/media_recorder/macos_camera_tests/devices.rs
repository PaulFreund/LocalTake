use super::*;
use crate::{audio_source::macos_input, macos_camera, source_choices};
use localtake_native_core::{
    Command, Credentials, Endpoint, Lifecycle, SavedRoom, Snapshot, Store,
};
use std::{
    sync::{Mutex, atomic::AtomicBool},
    time::Instant,
};
use tokio::sync::mpsc;

struct Room {
    commands: mpsc::Sender<recording::Input>,
    snapshots: watch::Receiver<RecorderSnapshot>,
    shutdown: watch::Sender<bool>,
    core: mpsc::Sender<Command>,
    actor: tokio::task::JoinHandle<()>,
    _socket: tokio::net::TcpStream,
}
impl Room {
    async fn start(
        root: &std::path::Path,
        archive: Arc<Archive>,
        plan: PreparedTake,
        initial: Vec<Spec>,
        selections: watch::Receiver<Arc<Vec<Spec>>>,
    ) -> Self {
        let profile = root.join("profile");
        let store = Arc::new(Store::open(&profile, &root.join("locks")).unwrap());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let room = SavedRoom {
            version: 1,
            endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap()))
                .unwrap(),
            name: "Synthetic Mac device changes".into(),
            credentials: Credentials {
                room_id: plan.room_id(),
                participant_id: plan.participant_id(),
                token: "synthetic-only".into(),
                invite_token: None,
            },
        };
        fs::write(
            profile.join("rooms").join(format!("{}.json", room.key())),
            serde_json::to_vec(&room).unwrap(),
        )
        .unwrap();
        let (created, mut opened) = mpsc::channel(1);
        let factory: recording::Factory = Arc::new(move |mut scope| {
            scope.origin = plan.origin();
            scope.archive = Some(archive.clone());
            let (commands_tx, commands) = mpsc::channel(4);
            let (shutdown_tx, shutdown) = watch::channel(false);
            let (updates, snapshots) = watch::channel(RecorderSnapshot::default());
            assert!(
                created
                    .try_send((commands_tx, snapshots, shutdown_tx))
                    .is_ok()
            );
            let initial = initial.clone();
            let changes = selections.clone();
            Recorder::spawn(scope, move |scope, core_io| async move {
                let _core_io = core_io;
                let io = recording::Io {
                    commands,
                    shutdown,
                    updates,
                };
                run_with_sources(scope, io, initial, None, Some(changes)).await;
            })
        });
        let (core, inputs) = mpsc::channel(4);
        let (updates, _) = watch::channel(Snapshot::default());
        let actor = tokio::spawn(localtake_native_core::run_with_recorder(
            store, inputs, updates, factory,
        ));
        core.send(Command::Resume { key: room.key() })
            .await
            .unwrap();
        let (commands, snapshots, shutdown) =
            tokio::time::timeout(Duration::from_secs(5), opened.recv())
                .await
                .unwrap()
                .unwrap();
        let socket = tokio::time::timeout(Duration::from_secs(5), listener.accept())
            .await
            .unwrap()
            .unwrap()
            .0;
        Self {
            commands,
            snapshots,
            shutdown,
            core,
            actor,
            _socket: socket,
        }
    }
    async fn wait(&mut self, ready: impl FnMut(&RecorderSnapshot) -> bool) -> RecorderSnapshot {
        let snapshot = tokio::time::timeout(Duration::from_secs(5), self.snapshots.wait_for(ready))
            .await
            .ok()
            .and_then(Result::ok)
            .map(|state| state.clone());
        snapshot.unwrap_or_else(|| {
            panic!(
                "synthetic recorder snapshot: {:?}",
                *self.snapshots.borrow()
            )
        })
    }
    async fn close(self) {
        self.shutdown.send_replace(true);
        self.core.send(Command::Shutdown).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), self.actor)
            .await
            .unwrap()
            .unwrap();
    }
}

fn camera(
    id: &str,
    probe: Arc<Probe>,
    captured_admission: Arc<Mutex<Option<macos_camera::Admission>>>,
) -> macos_camera::Camera {
    macos_camera::Camera::new(
        id.into(),
        Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |_, admission| {
            *captured_admission.lock().unwrap() = Some(admission);
            macos_camera::Routes {
                original: probe.factory(),
                live: Arc::new(|_| Err(video_source::Error::Unavailable)),
            }
        }),
    )
    .unwrap()
}

fn microphone(id: &str, fail_preparation: bool) -> macos_input::Input {
    let settings = crate::audio_worker::Settings {
        sample_rate: 48_000,
        channels: 1,
    };
    macos_input::Input::new(
        id.into(),
        settings,
        Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |_, settings, capture, admission| {
            if fail_preparation {
                return Err(audio_source::Error::Unavailable);
            }
            let audio_source::Capture::Recording(plan) = capture else {
                return Err(audio_source::Error::State);
            };
            audio_source::Source::spawn(plan, move |control| {
                admission.check()?;
                control.prepared(audio_source::Format::float(settings)?)?;
                let Some(start) = control.wait_start() else {
                    return Ok(());
                };
                let first = control.plan.origin()
                    + Duration::from_secs_f64(start.take.local_start_ms() / 1000.);
                let clock = crate::audio_worker::SampleClock::new(&start.take, settings, 0, first)?;
                if !control.wait_until(first) || !control.running()? {
                    return Ok(());
                }
                for block in 0..500 {
                    if !control.wait_until(first + Duration::from_millis((block + 1) * 10)) {
                        return Ok(());
                    }
                    admission.check()?;
                    start.samples.samples(&clock, block * 480, vec![0.1; 480])?;
                }
                Err(audio_source::Error::Timeout)
            })
        }),
    )
    .unwrap()
}

fn with_fixture_codec(specs: &[Spec], codec: &video_worker::codec::Synthetic) -> Vec<Spec> {
    let mut specs = specs.to_vec();
    for spec in &mut specs {
        if let Spec::MacCamera {
            settings,
            codec: current,
            ..
        } = spec
        {
            *settings = source::settings;
            *current = Some(codec.clone());
        }
    }
    specs
}

async fn frames(
    probe: &Probe,
    plan: &PreparedTake,
    codec: &video_worker::codec::Synthetic,
    first: u64,
    indices: std::ops::Range<u64>,
) {
    for index in indices {
        let at = first + index * 1_000_000 / 30;
        tokio::time::sleep_until((plan.origin() + Duration::from_micros(at)).into()).await;
        probe.sample(plan, at, index);
        until(|| codec.trace.lock().unwrap().pixels.len() >= index as usize).await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn scoped_mac_devices_change_during_one_verified_take() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path().join("archive")).unwrap());
    let (plan, start, _) = video_source::macos::original_tests::plans(800);
    let selection: source_choices::Selection = Default::default();
    let (old, next) = (Arc::new(Probe::default()), Arc::new(Probe::default()));
    let old_admission = Arc::new(Mutex::new(None));
    let next_admission = Arc::new(Mutex::new(None));
    let (old_codec, next_codec) = (Default::default(), Default::default());
    {
        let mut choices = selection.lock().unwrap();
        choices
            .set_macos_camera(
                None,
                camera("private-old-camera", old.clone(), old_admission.clone()),
                "Old".into(),
            )
            .unwrap();
        choices.choose_live(false).unwrap();
    }
    let (initial, consent) = source_choices::freeze(selection.clone()).unwrap();
    let initial = with_fixture_codec(&initial, &old_codec);
    let changes = consent.source_updates();
    let (publish, selections) = watch::channel(Arc::new(initial.clone()));
    let mut room = Room::start(
        root.path(),
        archive.clone(),
        plan.clone(),
        initial.clone(),
        selections,
    )
    .await;
    room.commands
        .send(recording::Input::Prepare {
            plan: plan.clone(),
            quality: Quality::P720,
        })
        .await
        .unwrap();
    room.wait(|s| s.phase == Phase::Prepared).await;
    room.commands
        .send(recording::Input::Start(start.clone()))
        .await
        .unwrap();
    room.wait(|s| s.phase == Phase::Recording).await;
    until(|| old.running()).await;
    let from = (start.local_start_ms() * 1000.).round() as u64 + 3000;
    frames(&old, &plan, &old_codec, from, 0..5).await;

    selection
        .lock()
        .unwrap()
        .set_macos_camera(
            Some(0),
            camera("private-next-camera", next.clone(), next_admission.clone()),
            "Next".into(),
        )
        .unwrap();
    publish.send_replace(Arc::new(with_fixture_codec(&changes.borrow(), &next_codec)));
    until(|| next.running()).await;
    assert!(
        old_admission
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .check()
            .is_ok()
    );
    assert_eq!(old.stops.load(Ordering::Acquire), 0);
    frames(&old, &plan, &old_codec, from, 5..8).await;
    assert!(old.running());
    let next_from = plan.origin().elapsed().as_micros() as u64 + 3000;
    frames(&next, &plan, &next_codec, next_from, 0..5).await;
    let switched = room
        .wait(|s| {
            s.status
                .as_ref()
                .is_some_and(|t| t.sources.len() == 2 && t.sources[0].state == SourceState::Saved)
        })
        .await;
    assert_eq!(switched.recording_id, Some(plan.recording_id()));
    assert_eq!(old.disposed.load(Ordering::Acquire), 1);
    assert_eq!(next.stops.load(Ordering::Acquire), 0);

    selection
        .lock()
        .unwrap()
        .set_mac_input(None, microphone("private-new-input", false), "Mic".into())
        .unwrap();
    let with_audio = with_fixture_codec(&changes.borrow(), &next_codec);
    assert!(same_fixed_mac_sources(&initial, &with_audio));
    publish.send_replace(Arc::new(with_audio));
    room.wait(|s| s.status.as_ref().is_some_and(|t| t.sources.len() == 3))
        .await;
    frames(&next, &plan, &next_codec, next_from, 5..12).await;
    selection
        .lock()
        .unwrap()
        .set_mac_input(
            Some(1),
            microphone("private-spare-input", true),
            "Spare".into(),
        )
        .unwrap();
    publish.send_replace(Arc::new(with_fixture_codec(&changes.borrow(), &next_codec)));
    room.wait(|s| {
        s.reason.contains("Mikrofon 1:")
            && s.status.as_ref().is_some_and(|t| {
                t.sources.len() == 3 && t.sources[2].state == SourceState::Recording
            })
    })
    .await;
    selection
        .lock()
        .unwrap()
        .set_mac_input(
            Some(1),
            microphone("private-spare-input", false),
            "Spare".into(),
        )
        .unwrap();
    publish.send_replace(Arc::new(with_fixture_codec(&changes.borrow(), &next_codec)));
    room.wait(|s| {
        s.status
            .as_ref()
            .is_some_and(|t| t.sources.len() == 4 && t.sources[2].state == SourceState::Saved)
    })
    .await;
    frames(&next, &plan, &next_codec, next_from, 12..20).await;
    selection.lock().unwrap().remove(1).unwrap();
    publish.send_replace(Arc::new(with_fixture_codec(&changes.borrow(), &next_codec)));
    room.wait(|s| {
        s.status
            .as_ref()
            .is_some_and(|t| t.sources[3].state == SourceState::Saved)
    })
    .await;
    assert!(next.running());
    frames(&next, &plan, &next_codec, next_from, 20..24).await;

    let stop = start.stop_source_at(Instant::now()).unwrap();
    room.commands
        .send(recording::Input::Stop(stop))
        .await
        .unwrap();
    let completed = room.wait(|s| s.phase == Phase::Finished).await;
    assert_eq!(
        completed.status.unwrap().state,
        SourceState::Saved,
        "{}",
        completed.reason
    );
    room.close().await;
    let report = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(report.tracks.len(), 4);
    assert_eq!(report.recording.track_windows.len(), 4);
    let window = |label: &str| {
        let track = report.tracks.iter().find(|t| t.label == label).unwrap();
        report
            .recording
            .track_windows
            .iter()
            .find(|w| w.track_id == track.track_id)
            .unwrap()
    };
    for (old_label, new_label) in [
        ("Kamera 1", "Kamera 1 (2)"),
        ("Mikrofon 1", "Mikrofon 1 (2)"),
    ] {
        let (old, new) = (window(old_label), window(new_label));
        assert!(old.start_ms < new.start_ms && new.start_ms <= old.stop_ms);
        assert!(old.stop_ms < new.stop_ms);
    }
    for track in report.tracks.iter().filter(|track| track.width.is_some()) {
        assert_eq!(
            track.settings["nativeMacCameraInput"],
            video_worker::macos_camera::MARKER
        );
    }
    assert_eq!(next.disposed.load(Ordering::Acquire), 1);
    assert!(selection.lock().unwrap().has_camera());
    assert!(!selection.lock().unwrap().has_microphone());
    drop(consent);
    assert!(!selection.lock().unwrap().has_camera());
    for admission in [old_admission, next_admission] {
        assert!(admission.lock().unwrap().as_ref().unwrap().check().is_err());
    }
}
