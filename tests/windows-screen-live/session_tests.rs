//! The normal room actors and native media owners, with an isolated coordinator.
//! Only an own fixed window and explicitly synthetic camera/microphone adapters.
use super::*;
use crate::{
    audio_source, audio_worker, playback, screen_source, video_display, video_encoder::Settings,
    video_source,
};
use localtake_native_core::{
    Command, Quality, Snapshot, Store,
    originals::{Archive, Kind as TrackKind, SourceState},
    recording::Phase,
    run_with_media,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicUsize,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use uuid::Uuid;

#[path = "interop_tests.rs"]
mod interop_tests;

fn camera_settings(_: Quality) -> Settings {
    // Fixture source format, never a replacement for a selected device profile.
    Settings {
        width: 320,
        height: 180,
        rate_num: 10,
        rate_den: 1,
        bitrate: 500_000,
    }
}
fn immutable_files(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, current: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>, total: &mut u64) {
        let mut entries = fs::read_dir(current)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        entries.sort();
        for path in entries {
            let m = fs::symlink_metadata(&path).unwrap();
            assert!(!m.is_symlink());
            if m.is_dir() {
                walk(root, &path, out, total);
            } else {
                assert!(m.is_file());
                *total += m.len();
                assert!(*total <= 4 * 1024 * 1024 && out.len() < 100);
                out.push((
                    path.strip_prefix(root).unwrap().into(),
                    fs::read(path).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out, &mut 0);
    assert!(!out.is_empty());
    out
}
fn camera(control: video_source::Control) -> video_source::Result<()> {
    if !control.prepared() {
        return Ok(());
    }
    let Some(start) = control.wait_capture() else {
        return Ok(());
    };
    let origin = control.plan.origin();
    let (mut timeline, mut at) = match start {
        video_source::CaptureStart::Recording(start) => (
            video_source::Timeline::new(&start, control.settings)?,
            (start.local_start_ms() * 1000.).round() as u64,
        ),
        video_source::CaptureStart::Live(at) => {
            (video_source::Timeline::live(at, control.settings)?, at)
        }
    };
    timeline.set_color(video_source::Color::Bt709Limited(
        video_source::Transfer::Bt709,
    ));
    loop {
        if !control.wait_until(origin + Duration::from_micros(at)) {
            break;
        }
        let mut nv12 = vec![
            128;
            control
                .settings
                .frame_bytes()
                .map_err(|_| video_source::Error::Input)?
        ];
        nv12[..(control.settings.width * control.settings.height) as usize].fill(150);
        timeline.push(&control, at, nv12)?;
        at += 100_000;
    }
    timeline.finish(&control)
}
fn microphone(control: audio_source::Control) -> audio_source::Result<()> {
    let settings = audio_worker::Settings {
        sample_rate: 48_000,
        channels: 1,
    };
    let format = audio_source::Format::float(settings)?;
    if !control.prepared(format)? {
        return Ok(());
    }
    let Some(start) = control.wait_capture() else {
        return Ok(());
    };
    if !control.running()? {
        return Ok(());
    }
    let origin = control.plan.origin();
    let anchor = Instant::now();
    let qpc = 1_000_000_000;
    let correlation = audio_source::Correlation::new(origin, anchor, qpc, anchor)?;
    let (mut recording, mut live, samples) = match start {
        audio_source::CaptureStart::Recording(start) => {
            let mut timeline = audio_source::Timeline::new(start.take, format, correlation)?;
            timeline.observe(start.observer);
            (Some(timeline), None, Some(start.samples))
        }
        audio_source::CaptureStart::Live(observer) => (
            None,
            Some(audio_source::LiveTimeline::new(
                origin,
                format,
                correlation,
                observer,
            )?),
            None,
        ),
    };
    let mut n = 0u64;
    while control.wait_until(anchor + Duration::from_millis(n * 20)) {
        let values = (0..960)
            .flat_map(|i| (((n * 960 + i) as f32 * 0.02).sin() * 0.05).to_le_bytes())
            .collect::<Vec<_>>();
        let packet = audio_source::Packet {
            position: n * 960,
            qpc_hns: qpc + n * 200_000,
            frames: 960,
            flags: 0,
            bytes: Some(&values),
        };
        if let Some(timeline) = recording.as_mut() {
            timeline.push(samples.as_ref().unwrap(), packet, Instant::now())?;
        } else {
            live.as_mut().unwrap().push(packet, Instant::now())?;
        }
        n += 1;
    }
    Ok(())
}
fn synthetic_choices() -> Selection {
    let selection: Selection = Default::default();
    {
        let mut c = selection.lock().unwrap();
        c.entries.push(Choice {
            device_slot: None,
            android_camera: None,
            mac_input: None,
            macos_camera: None,
            ios_input: None,
            ios_camera: None,
            id: "synthetic-camera-only".into(),
            kind: Kind::Camera,
            label: "Synthetic camera".into(),
            spec: Spec::Video {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id: None,
                settings: camera_settings,
                label: String::new(),
                source: Arc::new(|plan, settings, input| {
                    video_source::Source::spawn(plan, settings, input, camera)
                }),
                live_source: Some(Arc::new(|origin| {
                    video_source::Source::spawn_live(origin, camera_settings(Quality::P720), camera)
                })),
            },
        });
        c.entries.push(Choice {
            device_slot: None,
            android_camera: None,
            mac_input: None,
            macos_camera: None,
            ios_input: None,
            ios_camera: None,
            id: "synthetic-microphone-only".into(),
            kind: Kind::Input,
            label: "Synthetic microphone".into(),
            spec: Spec::Audio {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id: None,
                label: String::new(),
                source: Arc::new(|plan| audio_source::Source::spawn(plan, microphone)),
                live_source: Some(Arc::new(|origin| {
                    audio_source::Source::spawn_live(origin, microphone)
                })),
            },
        });
        c.choose_live(true).unwrap();
        c.choose_audio(true).unwrap();
    }
    selection
}
struct SilentOutput {
    signal: Arc<playback::Signal>,
    samples: Arc<AtomicUsize>,
}
impl playback::Output for SilentOutput {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        std::thread::sleep(Duration::from_millis(20));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, values: &[f32]) -> playback::Result<()> {
        assert!(values.iter().all(|v| v.is_finite()));
        if values.iter().any(|v| v.abs() > 0.001) {
            self.samples.fetch_add(values.len(), Ordering::AcqRel);
        }
        Ok(())
    }
}
struct Actor {
    commands: mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
    task: tokio::task::JoinHandle<()>,
    selection: Selection,
    store: Arc<Store>,
    audio: playback::Controls,
    camera: video_display::Controls,
    screen: video_display::ScreenControls,
    audio_samples: Arc<AtomicUsize>,
}
impl Actor {
    fn spawn(root: &Path, selection: Selection, archive: bool) -> Self {
        fs::create_dir(root).unwrap();
        if archive {
            fs::create_dir(root.join("original")).unwrap();
        }
        Self::open_existing(root, selection, archive)
    }
    fn open_existing(root: &Path, selection: Selection, choose_archive: bool) -> Self {
        assert!(root.is_dir());
        let store = Arc::new(Store::open(root.join("profile"), root.join("locks")).unwrap());
        let audio = playback::Controls::default();
        let camera = video_display::Controls::default();
        let screen = video_display::ScreenControls::default();
        let audio_samples = Arc::new(AtomicUsize::new(0));
        let count = audio_samples.clone();
        let factory = video_display::attach_screen(
            video_display::attach(
                playback::factory_with(
                    audio.clone(),
                    Arc::new(move |signal| {
                        Ok(Box::new(SilentOutput {
                            signal,
                            samples: count.clone(),
                        }))
                    }),
                ),
                camera.clone(),
            ),
            screen.clone(),
        );
        let (commands, inputs) = mpsc::channel(8);
        let (updates, state) = watch::channel(Snapshot::default());
        let task = tokio::spawn(run_with_media(
            store.clone(),
            inputs,
            updates,
            crate::media_recorder::factory(selection.clone(), None),
            factory,
        ));
        if choose_archive {
            commands
                .try_send(Command::Archive {
                    directory: Some(root.join("original")),
                })
                .unwrap();
        }
        Self {
            commands,
            state,
            task,
            selection,
            store,
            audio,
            camera,
            screen,
            audio_samples,
        }
    }
    async fn send(&self, c: Command) {
        self.commands.send(c).await.unwrap();
    }
    async fn wait(&mut self, label: &str, p: impl Fn(&Snapshot) -> bool) -> Snapshot {
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                let s = self.state.borrow_and_update().clone();
                if p(&s) {
                    break s;
                }
                self.state.changed().await.expect("actor ended");
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "{label}: {}",
                serde_json::to_string(&*self.state.borrow()).unwrap()
            )
        })
    }
    fn enable_receive(&self) {
        if !self.audio.state().unwrap().enabled {
            self.audio.toggle();
        }
        if !self.camera.state().unwrap().enabled {
            self.camera.toggle();
        }
        if !self.screen.state().unwrap().enabled {
            self.screen.toggle();
        }
    }
    async fn closed(&mut self) {
        self.wait("actual room close", |s| !s.session_open && !s.busy)
            .await;
        assert!(!self.selection.lock().unwrap().locked());
        assert!(
            self.audio.state().is_none()
                && self.camera.state().is_none()
                && self.screen.state().is_none()
        );
    }
    async fn shutdown(self) {
        self.send(Command::Shutdown).await;
        tokio::time::timeout(Duration::from_secs(15), self.task)
            .await
            .unwrap()
            .unwrap();
    }
}
async fn received(guest: &Actor, peer: Uuid) -> (Uuid, Uuid, Value) {
    tokio::time::timeout(Duration::from_secs(20),async {
        loop {
            let camera=guest.camera.state().unwrap();let screen=guest.screen.state().unwrap();
            let c=camera.rows.iter().find(|r|r.peer==peer&&r.frame.is_some());let s=screen.rows.iter().find(|r|r.peer==peer&&r.frame.is_some());
            if let (Some(c),Some(s))=(c,s) {
                let f=s.frame.as_ref().unwrap();
                assert!(c.error.is_empty()&&s.error.is_empty());assert_ne!(c.stream,s.stream);
                assert!(!f.monochrome);assert!(f.timing.is_some());
                if guest.audio_samples.load(Ordering::Acquire)>960 && f.timing.unwrap().sender_time.is_some() && f.timing.unwrap().fresh(Instant::now()) {
                    return (c.stream,s.stream,json!({"cameraStream":c.stream,"screenStream":s.stream,"screenWidth":f.width,"screenHeight":f.height,"screenMonochrome":f.monochrome,"screenRtpTimestamp":f.timing.unwrap().timestamp,"screenHasSenderClock":f.timing.unwrap().sender_time.is_some(),"audioNonSilentSamples":guest.audio_samples.load(Ordering::Acquire)}));
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.unwrap_or_else(|_|panic!("decoded reception deadline; camera errors={:?}; screen errors={:?}; audio={:?}; room={}",guest.camera.state().unwrap().rows.iter().map(|r|&r.error).collect::<Vec<_>>(),guest.screen.state().unwrap().rows.iter().map(|r|&r.error).collect::<Vec<_>>(),guest.audio.state(),serde_json::to_string(&*guest.state.borrow()).unwrap()))
}
#[test]
#[ignore = "Explicit normal two-native-actor local coordinator and own-window capture; no real devices/desktop/external peer."]
fn normal_screen_camera_audio_actors_record_stop_replace_and_reconnect() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_SESSION_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-session-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let endpoint = std::env::var("LOCALTAKE_SCREEN_SESSION_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(exercise(root, endpoint));
}
async fn exercise(root: PathBuf, endpoint: String) {
    let mut first = screen_source::fixture::Fixture::create();
    let selected = first.selected.as_ref().unwrap().clone();
    assert_eq!(first.pid, std::process::id());
    let selection = synthetic_choices();
    {
        let mut c = selection.lock().unwrap();
        c.set_screen(Some(
            screen_source::Screen::guarded_sdr(selected.clone()).unwrap(),
        ))
        .unwrap();
        c.choose_screen_live(true).unwrap();
    }
    let mut host = Actor::spawn(&root.join("host"), selection.clone(), true);
    let mut guest = Actor::spawn(&root.join("guest"), synthetic_choices(), true);
    host.wait("archive opened", |s| s.archive.available && !s.busy)
        .await;
    guest
        .wait("guest idle", |s| !s.status.is_empty() && !s.busy)
        .await;
    host.send(Command::Create {
        server: endpoint,
        name: "Synthetic native host".into(),
        room_name: "Own Screen session fixture".into(),
    })
    .await;
    let h = host
        .wait("host connected", |s| {
            s.connected && s.clock.synchronized && !s.invite_link.is_empty()
        })
        .await;
    let peer = h.participant_id.unwrap();
    let key = h.active.as_ref().unwrap().key.clone();
    let room = h.active.as_ref().unwrap().room_id;
    guest
        .send(Command::Join {
            link: h.invite_link.clone(),
            name: "Synthetic native viewer".into(),
        })
        .await;
    guest
        .wait("guest control link", |s| {
            s.connected && s.clock.synchronized && s.links.iter().any(|l| l.control_open)
        })
        .await;
    guest.enable_receive();
    let live = host
        .wait("all independent live sources", |s| {
            s.live_camera.active && s.live_audio.active && s.live_screen.active
        })
        .await;
    assert_eq!(live.active.unwrap().room_id, room);
    assert!(selection.lock().unwrap().set_screen(None).is_err());
    let (camera_stream, screen_stream, initial) = received(&guest, peer).await;
    host.wait("all participants ready with archives", |s| {
        s.participants.len() == 2 && s.participants.iter().all(|p| p.ready && p.archive_ready)
    })
    .await;
    host.send(Command::RecordPrepare {
        command_id: Uuid::new_v4(),
    })
    .await;
    let recording = host
        .wait("normal recording start", |s| {
            s.recorder.phase == Phase::Recording
        })
        .await;
    let id = recording.recorder.recording_id.unwrap();
    tokio::time::sleep(Duration::from_millis(4300)).await;
    received(&guest, peer).await;
    host.send(Command::RecordStop {
        command_id: Uuid::new_v4(),
        recording_id: id,
    })
    .await;
    let saved = host
        .wait("normal stop finalization", |s| {
            s.recorder.phase == Phase::Finished && s.recorder.status.is_some()
        })
        .await;
    assert_eq!(
        saved.recorder.status.as_ref().unwrap().state,
        SourceState::Saved,
        "{}",
        serde_json::to_string(&saved.recorder).unwrap()
    );
    assert_eq!(saved.recorder.status.as_ref().unwrap().sources.len(), 3);
    let guest_saved = guest
        .wait("guest normal stop finalization", |s| {
            s.recorder.phase == Phase::Finished
                && s.recorder.recording_id == Some(id)
                && s.recorder.status.is_some()
        })
        .await;
    assert_eq!(
        guest_saved.recorder.status.as_ref().unwrap().state,
        SourceState::Saved
    );
    assert_eq!(
        guest_saved.recorder.status.as_ref().unwrap().sources.len(),
        2
    );
    host.wait("live after actual original close", |s| {
        s.live_camera.active && s.live_audio.active && s.live_screen.active
    })
    .await;
    selection.lock().unwrap().toggle_screen_live().unwrap();
    host.wait("Screen pause independent", |s| {
        !s.live_screen.active
            && !s.live_screen.enabled
            && s.live_camera.active
            && s.live_audio.active
    })
    .await;
    selection.lock().unwrap().toggle_screen_live().unwrap();
    host.wait("Screen resumed", |s| s.live_screen.active).await;
    received(&guest, peer).await;
    guest.screen.toggle();
    assert!(
        !guest.screen.state().unwrap().enabled
            && guest.camera.state().unwrap().enabled
            && guest.audio.state().unwrap().enabled
    );
    guest.screen.toggle();
    received(&guest, peer).await;
    host.send(Command::Disconnect).await;
    host.closed().await;
    assert!(!selected.busy());
    tokio::time::timeout(Duration::from_secs(10), async {
        while !guest.screen.state().unwrap().rows.is_empty()
            || !guest.camera.state().unwrap().rows.is_empty()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    // The normal actor owns its archive through application shutdown, also
    // while disconnected. Compare these own finalized bytes read-only now;
    // acquire a fresh Archive and run its full scanner after both actors end.
    let first_path = root
        .join("host/original/local")
        .join(id.to_string())
        .join(peer.to_string());
    let saved_files = immutable_files(&first_path);
    let mut second = screen_source::fixture::Fixture::create();
    let replacement = second.selected.as_ref().unwrap().clone();
    {
        let mut c = selection.lock().unwrap();
        c.set_screen(Some(
            screen_source::Screen::guarded_sdr(replacement.clone()).unwrap(),
        ))
        .unwrap();
        assert!(!c.screen_live_requested());
        c.choose_screen_live(true).unwrap();
    }
    host.send(Command::Reconnect).await;
    let resumed = host
        .wait("saved identity reconnect", |s| {
            s.connected
                && s.clock.synchronized
                && s.live_screen.active
                && s.live_camera.active
                && s.live_audio.active
        })
        .await;
    assert_eq!(resumed.participant_id, Some(peer));
    assert_eq!(resumed.active.as_ref().unwrap().key, key);
    assert_eq!(resumed.active.as_ref().unwrap().room_id, room);
    let (new_camera, new_screen, reconnected) = received(&guest, peer).await;
    assert_ne!(new_camera, camera_stream);
    assert_ne!(new_screen, screen_stream);
    host.wait("all participants ready after reconnect", |s| {
        s.participants.len() == 2 && s.participants.iter().all(|p| p.ready && p.archive_ready)
    })
    .await;
    host.send(Command::RecordPrepare {
        command_id: Uuid::new_v4(),
    })
    .await;
    let interrupted = host
        .wait("second take", |s| {
            s.recorder.phase == Phase::Recording && s.recorder.recording_id != Some(id)
        })
        .await;
    let second_id = interrupted.recorder.recording_id.unwrap();
    tokio::time::sleep(Duration::from_millis(3900)).await;
    host.send(Command::Disconnect).await;
    host.closed().await;
    assert!(!replacement.busy());
    assert_eq!(immutable_files(&first_path), saved_files);
    let catalog = host.store.list().unwrap();
    assert_eq!(catalog.rooms.len(), 1);
    let saved_identity = host.store.load(&key).unwrap();
    assert_eq!(saved_identity.credentials.participant_id, peer);
    guest.send(Command::Disconnect).await;
    guest.closed().await;
    host.shutdown().await;
    guest.shutdown().await;
    let archive = Archive::open(root.join("host/original")).unwrap();
    let first_report = archive.scan(id, peer).unwrap();
    assert!(
        first_report.complete && first_report.coverage_verified && first_report.issues.is_empty()
    );
    assert_eq!(first_report.tracks.len(), 3);
    for kind in [TrackKind::Screen, TrackKind::Video, TrackKind::Audio] {
        assert!(first_report.tracks.iter().any(|t| t.kind == kind));
    }
    let partial = archive.scan(second_id, peer).unwrap();
    assert!(!partial.complete && !partial.segments.is_empty());
    assert_eq!(partial.tracks.len(), 3);
    drop(archive);
    selection.lock().unwrap().clear().unwrap();
    drop((selection, selected, replacement));
    first.close();
    second.close();
    let proof = json!({"scope":"Normal run_with_media actors, normal recorder factory/consent, Mesh/room identity/clock, actual local ICE/DTLS/SRTP/Opus/H264 encoders/decoders; own guarded Screen capture and synthetic camera/microphone, silent output", "initialReception":initial,"reconnectedReception":reconnected,"recordingId":id,"interruptedRecordingId":second_id,"participantId":peer,"roomId":room,"savedReport":first_report,"interruptedReport":partial,"savedSegmentsUnchangedAfterReplacementAndInterrupt":true,"screenPauseLeavesCameraAudio":true,"receiveScreenPauseLeavesCameraAudio":true,"sameSavedIdentityAfterReconnect":true,"newCameraAndScreenStreamsAfterReconnect":true,"actualRoomOwnersEndedBeforeSelectionRelease":true,"bothOwnTargetThreadsJoined":true,"noUiClicksScanoutPhysicalCalibrationOrWebPeer":true});
    screen_source::fixture::write(
        &root,
        "proof.json",
        serde_json::to_vec_pretty(&proof).unwrap().as_slice(),
    );
}
