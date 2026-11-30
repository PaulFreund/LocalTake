//! Real default platform decoder and room receive worker, generated ingress.
//! The coordinator/actor/store are real; lifecycle events and ingress are
//! explicitly injected. No RTP media, sensors, audio output or UI is opened.
use super::*;
use localtake_native_core::{Command, Lifecycle, Snapshot, Store};
use localtake_server::{
    coordinator::{Config, Coordinator},
    http::router,
};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    sync::{
        Condvar,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot, watch},
    time::timeout,
};

#[derive(Default)]
struct Record {
    calls: Vec<Value>,
    drop_entered: bool,
    drop_finished: bool,
}
type Records = Arc<Mutex<Vec<Arc<Mutex<Record>>>>>;
type Gate = Arc<(Mutex<bool>, Condvar)>;
struct Release(Gate);
impl Drop for Release {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}
struct Observed {
    inner: Option<Box<dyn Decoder>>,
    owner: ThreadId,
    record: Arc<Mutex<Record>>,
    gate: Gate,
}
impl Decoder for Observed {
    fn decode(&mut self, unit: &port::Unit, display: bool) -> Result<Option<Frame>> {
        assert_eq!(self.owner, thread::current().id());
        let result = self.inner.as_mut().unwrap().decode(unit, display);
        let detail = match &result {
            Ok(Some(frame)) => {
                assert_eq!((frame.width, frame.height), (320, 180));
                assert_eq!(frame.rgb.len(), 320 * 180 * 3);
                assert!(!frame.monochrome);
                let stamp = frame.timing.as_ref().unwrap();
                assert_eq!(stamp.timestamp, unit.timestamp);
                assert_eq!(stamp.received, unit.received);
                assert_eq!(stamp.sender_time, unit.sender_time);
                let at = ((frame.height / 4 * frame.width + frame.width / 4) * 3) as usize;
                json!({"frameTimestamp":stamp.timestamp,"pixel":&frame.rgb[at..at+3],
                    "width":frame.width,"height":frame.height,"monochrome":frame.monochrome,
                    "sourceReceiveAndSenderTimeExact":true})
            }
            Ok(None) => Value::Null,
            Err(error) => json!({"error":error}),
        };
        self.record.lock().unwrap().calls.push(json!({
            "inputTimestamp":unit.timestamp,"display":display,
            "owner":format!("{:?}",self.owner),"result":detail
        }));
        result
    }
    fn needs_poll(&self) -> bool {
        self.inner.as_ref().unwrap().needs_poll()
    }
    fn poll(&mut self, display: bool) -> Result<Option<Frame>> {
        assert_eq!(self.owner, thread::current().id());
        self.inner.as_mut().unwrap().poll(display)
    }
}
impl Drop for Observed {
    fn drop(&mut self) {
        assert_eq!(self.owner, thread::current().id());
        self.record.lock().unwrap().drop_entered = true;
        let mut open = self.gate.0.lock().unwrap();
        while !*open {
            open = self.gate.1.wait(open).unwrap();
        }
        drop(open);
        // The actual default decoder destructor must return before worker join.
        drop(self.inner.take());
        self.record.lock().unwrap().drop_finished = true;
    }
}
fn input(value: &Value) -> port::Unit {
    let bytes: Vec<u8> = serde_json::from_value(value["data"].clone()).unwrap();
    assert!(!bytes.is_empty() && bytes.len() <= port::MAX_UNIT);
    port::Unit {
        timestamp: u32::try_from(value["timestamp"].as_u64().unwrap()).unwrap(),
        key: value["key"].as_bool().unwrap(),
        received: Instant::now(),
        sender_time: None,
        bytes,
    }
}
async fn state_when(
    state: &mut watch::Receiver<Snapshot>,
    predicate: impl Fn(&Snapshot) -> bool,
) -> Snapshot {
    timeout(Duration::from_secs(5), async {
        loop {
            let value = state.borrow_and_update().clone();
            if predicate(&value) {
                return value;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("owned native room state deadline")
}
async fn feed(video: &port::Video, source: &port::Source, case: &Value) -> Vec<Value> {
    let units = case["units"].as_array().unwrap();
    assert_eq!(units.len(), 16);
    assert_eq!(units.iter().filter(|u| u["key"] == true).count(), 1);
    let revision = video.state().revision;
    let expected: Vec<u8> = serde_json::from_value(case["rgb"].clone()).unwrap();
    let mut frames = Vec::new();
    for (index, value) in units.iter().enumerate() {
        if index != 0 {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        let unit = input(value);
        let timestamp = unit.timestamp;
        let (frame, retries) = timeout(Duration::from_secs(5), async {
            let mut retries = 0;
            while !source.submit(
                revision,
                port::Unit {
                    timestamp: unit.timestamp,
                    key: unit.key,
                    received: unit.received,
                    sender_time: unit.sender_time,
                    bytes: unit.bytes.clone(),
                },
            ) {
                assert_eq!(source.active(), Some(revision));
                retries += 1;
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            loop {
                let state = video.state();
                assert!(
                    state.rows.iter().all(|r| r.error.is_empty()),
                    "decoder error"
                );
                if let Some(frame) = state.rows.iter().find_map(|r| r.frame.clone()) {
                    if frame
                        .timing
                        .as_ref()
                        .is_some_and(|s| s.timestamp == timestamp)
                    {
                        return (frame, retries);
                    }
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .expect("actual decoded frame reaches normal room presentation slot");
        assert!(!frame.monochrome);
        assert!(
            frame.presentation.is_some(),
            "normal receive scheduler published it"
        );
        let at = ((frame.height / 4 * frame.width + frame.width / 4) * 3) as usize;
        let pixel = &frame.rgb[at..at + 3];
        assert!(
            pixel
                .iter()
                .zip(&expected)
                .all(|(v, e)| v.abs_diff(*e) <= 8)
        );
        frames.push(json!({"index":index,"timestamp":timestamp,"pixel":pixel,
            "generatedSrgb":expected,"normalPublicationDecision":true,"admissionRetries":retries}));
    }
    frames
}
async fn room_case(case: &Value, screen: bool) -> Value {
    let own = tempfile::tempdir().unwrap();
    let base = own.path();
    let store = Arc::new(Store::open(base.join("profiles/default"), base.join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = Coordinator::new(Config::new("q".repeat(64), endpoint.clone())).unwrap();
    let (server_stop, stopped) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, router(coordinator))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
    });
    let lifecycle = Lifecycle::initially_suspended();
    let control = lifecycle.clone();
    let camera_controls = Controls::default();
    let screen_controls = ScreenControls::default();
    let video = Arc::new(Mutex::new(None::<port::Video>));
    let records: Records = Default::default();
    let gate: Gate = Arc::new((Mutex::new(true), Condvar::new()));
    let release = Release(gate.clone());
    let factories = Arc::new(AtomicUsize::new(0));
    let normal = backend();
    let r = records.clone();
    let g = gate.clone();
    let platform: Backend = Arc::new(move || {
        // This calls the real production platform selector/constructor on the
        // same blocking owner which later decodes and destroys the object.
        let inner = normal()?;
        let record = Arc::new(Mutex::new(Record::default()));
        r.lock().unwrap().push(record.clone());
        Ok(Box::new(Observed {
            inner: Some(inner),
            owner: thread::current().id(),
            record,
            gate: g.clone(),
        }))
    });
    let v = video.clone();
    let camera = camera_controls.clone();
    let screens = screen_controls.clone();
    let fc = factories.clone();
    let playback = Arc::new(move || {
        fc.fetch_add(1, Ordering::SeqCst);
        let audio = crate::playback::factory_with(
            Default::default(),
            Arc::new(|_| panic!("muted generated fixture")),
        );
        let room = if screen {
            attach_screen_with(audio, screens.clone(), platform.clone())()
        } else {
            attach_with(audio, camera.clone(), platform.clone())()
        };
        *v.lock().unwrap() = Some(if screen {
            (*room.screen).clone()
        } else {
            room.video.clone()
        });
        room
    });
    let (sender, commands) = mpsc::channel(16);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store.clone(),
        commands,
        updates,
        crate::media_recorder::factory(Default::default(), None),
        Some(playback),
        lifecycle,
    ));
    state_when(&mut state, |s| s.lifecycle.suspended).await;
    assert_eq!(factories.load(Ordering::SeqCst), 0);
    control.resume();
    state_when(&mut state, |s| !s.lifecycle.suspended).await;
    sender
        .send(Command::Create {
            server: endpoint,
            name: "Generated native receive owner".into(),
            room_name: "Owned receive worker".into(),
        })
        .await
        .unwrap();
    let connected = state_when(&mut state, |s| s.connected && !s.busy).await;
    let key = connected.active.unwrap().key;
    let participant = connected.participant_id.unwrap();
    let room_file = base
        .join("profiles/default/rooms")
        .join(format!("{key}.json"));
    let room_bytes = fs::read(&room_file).unwrap();
    let lock = File::options()
        .read(true)
        .write(true)
        .open(base.join("locks").join(format!("{key}-{participant}.lock")))
        .unwrap();
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    let before = video.lock().unwrap().clone().unwrap();
    let peer = Uuid::new_v4();
    let old_source = before.source(peer).unwrap();
    let first = feed(&before, &old_source, case).await;
    assert_eq!(records.lock().unwrap().len(), 1);
    *gate.0.lock().unwrap() = false;
    control.suspend();
    control.resume();
    timeout(Duration::from_secs(5), async {
        loop {
            if records.lock().unwrap()[0].lock().unwrap().drop_entered {
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("actual decoder close entered on room worker");
    assert!(!records.lock().unwrap()[0].lock().unwrap().drop_finished);
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert_eq!(factories.load(Ordering::SeqCst), 1);
    assert!(if screen {
        screen_controls.state().is_some()
    } else {
        camera_controls.state().is_some()
    });
    drop(release);
    let closed = state_when(&mut state, |s| {
        !s.connected && !s.busy && s.lifecycle.reopen_required && s.lifecycle.generation == 1
    })
    .await;
    assert!(!closed.lifecycle.suspended);
    assert!(records.lock().unwrap()[0].lock().unwrap().drop_finished);
    assert!(if screen {
        screen_controls.state().is_none()
    } else {
        camera_controls.state().is_none()
    });
    assert!(!old_source.submit(0, input(&case["units"][0])));
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert_eq!(factories.load(Ordering::SeqCst), 1, "no automatic reopen");
    sender
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    let resumed = state_when(&mut state, |s| {
        s.connected && !s.busy && !s.lifecycle.reopen_required
    })
    .await;
    assert_eq!(resumed.active.unwrap().key, key);
    assert_eq!(resumed.participant_id, Some(participant));
    assert_eq!(factories.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    let after = video.lock().unwrap().clone().unwrap();
    let new_source = after.source(peer).unwrap();
    let second = feed(&after, &new_source, case).await;
    assert!(!old_source.submit(0, input(&case["units"][0])));
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(5), actor)
        .await
        .unwrap()
        .unwrap();
    assert!(if screen {
        screen_controls.state().is_none()
    } else {
        camera_controls.state().is_none()
    });
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert!(!base.join("originals").exists());
    let _ = server_stop.send(());
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 2);
    let details:Vec<Value>=records.iter().map(|r| {
        let r=r.lock().unwrap();assert!(r.drop_entered&&r.drop_finished);assert_eq!(r.calls.len(),16);
        assert!(r.calls.iter().all(|c|c["display"]==true&&c["result"].is_object()&&c["result"].get("error").is_none()));
        assert!(r.calls.iter().all(|c|c["owner"]==r.calls[0]["owner"]));
        json!({"calls":r.calls,"dropEntered":r.drop_entered,"actualInnerDestructorReturned":r.drop_finished})
    }).collect();
    json!({"label":case["label"],"screen":screen,"initialFrames":first,"resumedFrames":second,
        "decoders":details,"playbackFactories":2,"sameRoomParticipantAndRoomFile":true,
        "leaseAndBindingHeldUntilActualWorkerJoin":true,"shortInterruptionLatched":true,
        "noAutomaticReopen":true,"oldSourceRejectedAfterResume":true,"normalDefaultPlatformBackend":true,
        "directGeneratedIngressNotRtcMediaPackets":true,"actorWorkerAndCoordinatorJoined":true,
        "noOriginalsCreated":true})
}

#[tokio::test]
#[ignore = "Explicit real default decoder/room worker probe; pinned generated data and owned loopback only."]
async fn generated_camera_screen_normal_backend_worker_lifecycle_resume() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_NATIVE_VIDEO_ROOM_ROOT").expect("fresh owned root"),
    );
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("native-video-room-runtime-")
    );
    let path = root.join("web-input.json");
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(meta.is_file() && !meta.is_symlink() && meta.len() < 1024 * 1024);
    let input: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for key in [
        "generatedCanvasOnly",
        "ownLoopbackOnly",
        "actualWebRtcEncoderAndBrowserDecoder",
    ] {
        assert_eq!(input[key], true);
    }
    let cases = input["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    let camera = cases.iter().find(|c| c["label"] == "camera").unwrap();
    let screen = cases.iter().find(|c| c["label"] == "screen").unwrap();
    let results = [
        room_case(camera, false).await,
        room_case(screen, true).await,
    ];
    let proof = json!({"backend":if cfg!(windows){"actual-windows-software-mft"}else{"actual-macos-hardware-videotoolbox"},
        "cases":results,"actualNormalDefaultDecoderSelector":true,"generatedInputCalls":64,
        "publishedColoredFrames":64,"platformDecoderDestructorsReturned":4,
        "cameraAndScreenEachExplicitlyResumed":true,"actualLoopbackCoordinatorAndRoomActor":true,
        "injectedLifecycleAndDirectReceiveIngress":true,"actualRtpMediaNotTested":true,
        "noPhysicalDisplayDeviceSensorAudioOutputOrOriginalStore":true});
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(root.join("native-proof.json"))
        .unwrap();
    out.write_all(&serde_json::to_vec_pretty(&proof).unwrap())
        .unwrap();
    println!(
        "Normal decoder/room worker: 64 generated frames, four decoders joined, two explicit resumes"
    );
}
