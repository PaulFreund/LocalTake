//! Actual room/profile lease + Recorder wrapper + MediaRecorder/Take owners.
//! Test Io commands and clock are injected; signaling/RTC/UI are not qualified.
use super::super::{
    android_platform, media_recorder, preview,
    video_encoder::Settings,
    video_source::{self, Camera, Error, Observer},
};
use super::recreate::{self, StageTrace};
use super::{Tap, frames, good_preview, set_start, stats};
use jni::objects::{JByteArray, JValue};
use localtake_native_core::{
    Command, Credentials, Endpoint, Quality, RecorderTake, SavedRoom, SessionClock, Snapshot,
    Store,
    originals::{Archive, CompletionMetadata, OriginalError, SourceState},
    recording::{self, Phase, Recorder, RecorderSnapshot},
};
use serde_json::{Value, json};
use slint::android::AndroidApp;
use std::{
    fs::OpenOptions,
    io::Write,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc as async_mpsc, watch};
use uuid::Uuid;
mod active_abort;
mod raw_abort;

struct Observation {
    frames: watch::Sender<Vec<u64>>,
    tap: Option<Arc<Tap>>,
}
static OBSERVATION: Mutex<Option<Observation>> = Mutex::new(None);
struct ObservationGuard;
impl ObservationGuard {
    fn install() -> video_source::Result<(Self, watch::Receiver<Vec<u64>>)> {
        let mut current = OBSERVATION.lock().map_err(|_| Error::Thread)?;
        if current.is_some() {
            return Err(Error::Input);
        }
        let (frames, rx) = watch::channel(Vec::new());
        *current = Some(Observation { frames, tap: None });
        Ok((Self, rx))
    }
    fn tap(&self) -> video_source::Result<Arc<Tap>> {
        OBSERVATION
            .lock()
            .map_err(|_| Error::Thread)?
            .as_ref()
            .and_then(|o| o.tap.clone())
            .ok_or(Error::Input)
    }
}
impl Drop for ObservationGuard {
    fn drop(&mut self) {
        *OBSERVATION.lock().unwrap() = None;
    }
}
// Called once on observe(), never under a per-frame global lock. Normal builds
// have no call site. Old Source fixtures return the same observer unchanged.
pub(crate) fn observe(next: Arc<dyn Observer>) -> Arc<dyn Observer> {
    let mut current = OBSERVATION.lock().unwrap();
    if let Some(o) = current.as_mut() {
        assert!(o.tap.is_none(), "one actual controller Source observer");
        let tap = Arc::new(Tap {
            next,
            frames: o.frames.clone(),
        });
        o.tap = Some(tap.clone());
        tap
    } else {
        next
    }
}
fn settings(_: Quality) -> Settings {
    Settings {
        width: 1280,
        height: 720,
        rate_num: 10,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
async fn wait(
    state: &mut watch::Receiver<RecorderSnapshot>,
    phase: Phase,
) -> video_source::Result<RecorderSnapshot> {
    tokio::time::timeout(
        Duration::from_secs(20),
        state.wait_for(|s| s.phase == phase || s.phase == Phase::Finished),
    )
    .await
    .map_err(|_| Error::Timeout)?
    .map_err(|_| Error::Thread)?;
    let value = state.borrow().clone();
    if value.phase != phase {
        return Err(Error::Input);
    }
    Ok(value)
}
fn locked(path: &std::path::Path) -> video_source::Result<bool> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| Error::Input)?;
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => Ok(true),
        Ok(()) => {
            file.unlock().map_err(|_| Error::Input)?;
            Ok(false)
        }
        Err(_) => Err(Error::Input),
    }
}
struct Port {
    state: watch::Receiver<RecorderSnapshot>,
    camera: localtake_native_core::live::Camera,
    archive: Option<Arc<Archive>>,
}

// Only fixture-private files, outside the capture/clock path. No symlinks,
// arbitrary result paths, unbounded reads or media bytes in the result JSON.
fn read_json(path: &Path) -> video_source::Result<Value> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| Error::Input)?;
    if !meta.is_file() || meta.len() > 16384 {
        return Err(Error::Input);
    }
    serde_json::from_slice(&std::fs::read(path).map_err(|_| Error::Input)?)
        .map_err(|_| Error::Input)
}
fn digest(app: &AndroidApp, bytes: &[u8]) -> video_source::Result<String> {
    android_platform::call_on(app, |e, _| {
        let name = e.new_string("SHA-256")?;
        let hash = e
            .call_static_method(
                "java/security/MessageDigest",
                "getInstance",
                "(Ljava/lang/String;)Ljava/security/MessageDigest;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let input = e.byte_array_from_slice(bytes)?;
        let output = JByteArray::from(
            e.call_method(&hash, "digest", "([B)[B", &[JValue::Object(&input)])?
                .l()?,
        );
        Ok(e.convert_byte_array(output)?
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    })
    .ok_or(Error::Input)
}
fn inventory(app: &AndroidApp, root: &Path) -> video_source::Result<Value> {
    fn visit(
        app: &AndroidApp,
        root: &Path,
        path: &Path,
        files: &mut Vec<Value>,
        total: &mut u64,
        nodes: &mut usize,
    ) -> video_source::Result<()> {
        *nodes += 1;
        let meta = std::fs::symlink_metadata(path).map_err(|_| Error::Input)?;
        if *nodes > 64 || meta.file_type().is_symlink() {
            return Err(Error::Input);
        }
        if meta.is_dir() {
            for entry in std::fs::read_dir(path).map_err(|_| Error::Input)? {
                visit(
                    app,
                    root,
                    &entry.map_err(|_| Error::Input)?.path(),
                    files,
                    total,
                    nodes,
                )?;
            }
        } else if meta.is_file() {
            *total += meta.len();
            if files.len() >= 32 || meta.len() > 262144 || *total > 1048576 {
                return Err(Error::Input);
            }
            let bytes = std::fs::read(path).map_err(|_| Error::Input)?;
            if bytes.len() as u64 != meta.len() {
                return Err(Error::Input);
            }
            files.push(json!({"path":path.strip_prefix(root).map_err(|_| Error::Input)?.to_str().ok_or(Error::Input)?,"bytes":bytes.len(),"sha256":digest(app,&bytes)?}));
        } else {
            return Err(Error::Input);
        }
        Ok(())
    }
    let (mut files, mut total, mut nodes) = (Vec::new(), 0, 0);
    visit(app, root, root, &mut files, &mut total, &mut nodes)?;
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(json!(files))
}
fn previous_scan(archive: &Archive, old: &Value, room: &SavedRoom) -> video_source::Result<()> {
    let id = Uuid::parse_str(old["recordingId"].as_str().ok_or(Error::Input)?)
        .map_err(|_| Error::Input)?;
    let report = archive
        .scan(id, room.credentials.participant_id)
        .map_err(|_| Error::Input)?;
    if old["activeProcessAbort"] == true {
        // JSONObject writes integral doubles such as bitrate 2000000.0 as
        // integer JSON numbers. Restore the schema types before exact report
        // equality; immutable source files are still compared byte for byte.
        let expected: localtake_native_core::originals::Report =
            serde_json::from_value(old["archiveReport"].clone()).map_err(|_| Error::Input)?;
        return if json!(report) == json!(expected) {
            Ok(())
        } else {
            Err(Error::Input)
        };
    }
    if report.complete
        || !report.uncommitted.is_empty()
        || report.recording.room_id != Some(room.credentials.room_id)
        || report.segments.len() != 2
        || report
            .segments
            .iter()
            .map(|s| s.sha256.as_str())
            .collect::<Vec<_>>()
            != old["segmentSha256"]
                .as_array()
                .ok_or(Error::Input)?
                .iter()
                .map(|v| v.as_str().unwrap_or(""))
                .collect::<Vec<_>>()
    {
        return Err(Error::Input);
    }
    Ok(())
}

pub(super) fn test(
    app: AndroidApp,
    id: &str,
    generation: i32,
    mode: &str,
    pause: mpsc::Receiver<()>,
    trace: &mut StageTrace,
) -> video_source::Result<String> {
    if mode == "recreate-controller-raw-abort" {
        return raw_abort::test(app, id, generation, mode, trace);
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Error::Thread)?;
    let (_observation, mut samples) = ObservationGuard::install()?;
    let active_abort = mode == "recreate-controller-active-abort";
    let _capacity = super::capacity::Guard::install(mode.ends_with("-consumer") || active_abort)?;
    let process_restart = mode.starts_with("recreate-controller-process-") || active_abort;
    let with_live = mode == "recreate-controller-live"
        || mode == "recreate-controller-process-live"
        || mode == "recreate-controller-live-diagnostic"
        || mode == "recreate-controller-live-consumer";
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-controller-clock");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let n = clock.now_ms();
        let t = clock.probe(n).ok_or(Error::Timestamp)?;
        if !clock.accept(t, n + 100., n + 100., n, "synthetic-controller-clock") {
            return Err(Error::Timestamp);
        }
    }
    let dir = app.internal_data_path().ok_or(Error::Input)?;
    if Uuid::parse_str(id).map_err(|_| Error::Input)?.to_string() != id {
        return Err(Error::Input);
    }
    let root = dir.join("synthetic-controller").join(id);
    let archive_root = dir.join("synthetic-archives").join(id);
    let old = if generation == 2 && active_abort {
        Some(active_abort::predecessor(&app, &dir, id, mode)?)
    } else if generation == 2 {
        let result = read_json(&dir.join(format!("{id}-g1-result.json")))?;
        let destroyed = read_json(&dir.join(format!("{id}-g1-destroyed.json")))?;
        if result["id"] != id
            || result["mode"] != mode
            || result["generation"] != 1
            || result["phase"] != "succeeded"
            || result["outerWorkerJoined"] != true
            || destroyed["id"] != id
            || destroyed["mode"] != mode
            || destroyed["generation"] != 1
            || destroyed["nativeActivityDestroyed"] != true
            || destroyed["completed"] != true
            || destroyed["changingConfigurations"] != !process_restart
        {
            return Err(Error::Input);
        }
        if process_restart {
            let ended = read_json(&dir.join(format!("{id}-g1-native-ended.json")))?;
            let pid = android_platform::call_on(&app, |e, _| {
                e.call_static_method("android/os/Process", "myPid", "()I", &[])?
                    .i()
            })
            .ok_or(Error::Input)?;
            if result["pid"] == pid
                || ended["id"] != id
                || ended["mode"] != mode
                || ended["generation"] != 1
                || ended["nativeDestroyObserved"] != true
                || ended["outerWorkerJoined"] != true
                || ended["resultPublished"] != true
            {
                return Err(Error::Input);
            }
        }
        let facts = result["facts"].clone();
        for key in [
            "roomActorJoined",
            "profileLeaseReleasedAfterActualJoin",
            "identityLeaseReleasedAfterActualJoin",
            "sourceJoinedByController",
            "fileWorkersJoinedByController",
        ] {
            if facts[key] != true {
                return Err(Error::Input);
            }
        }
        if facts["controllerRoot"] != format!("synthetic-controller/{id}")
            || facts["archive"] != format!("synthetic-archives/{id}")
            || !root.is_dir()
            || !archive_root.is_dir()
        {
            return Err(Error::Input);
        }
        Some(facts)
    } else {
        if generation != 1 || root.exists() || archive_root.exists() {
            return Err(Error::Input);
        }
        std::fs::create_dir_all(&archive_root).map_err(|_| Error::Input)?;
        None
    };
    let profile = root.join("profile");
    let locks = root.join("locks");
    let store = Arc::new(Store::open(&profile, &locks).map_err(|_| Error::Input)?);
    let room = if let Some(old) = &old {
        let catalog = store.list().map_err(|_| Error::Input)?;
        if catalog.rooms.len() != 1 || catalog.unreadable != 0 {
            return Err(Error::Input);
        }
        let room = store
            .load(&catalog.rooms[0].key)
            .map_err(|_| Error::Input)?;
        if old["roomKey"] != room.key()
            || old["roomId"] != room.credentials.room_id.to_string()
            || old["participantId"] != room.credentials.participant_id.to_string()
            || room.endpoint.as_str() != "http://127.0.0.1:9/"
            || room.credentials.token != "synthetic-only"
        {
            return Err(Error::Input);
        }
        room
    } else {
        SavedRoom {
            version: 1,
            endpoint: Endpoint::parse("http://127.0.0.1:9").map_err(|_| Error::Input)?,
            name: "Synthetic controller".into(),
            credentials: Credentials {
                room_id: Uuid::new_v4(),
                participant_id: Uuid::new_v4(),
                token: "synthetic-only".into(),
                invite_token: None,
            },
        }
    };
    let room_file = profile.join("rooms").join(format!("{}.json", room.key()));
    let room_bytes = if old.is_some() {
        std::fs::read(&room_file).map_err(|_| Error::Input)?
    } else {
        serde_json::to_vec(&room).map_err(|_| Error::Input)?
    };
    if old.is_none() {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&room_file)
            .map_err(|_| Error::Input)?;
        file.write_all(&room_bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| Error::Input)?;
        drop(file);
    }
    if store.load(&room.key()).map_err(|_| Error::Input)? != room {
        return Err(Error::Input);
    }
    let lease_path = locks.join(format!(
        "{}-{}.lock",
        room.key(),
        room.credentials.participant_id
    ));
    let choice_file = profile.join("archive-choice.json");
    let previous_tree = if let Some(old) = &old {
        let recording = Uuid::parse_str(old["recordingId"].as_str().ok_or(Error::Input)?)
            .map_err(|_| Error::Input)?;
        if digest(&app, &room_bytes)? != old["roomIdentitySha256"]
            || digest(
                &app,
                &std::fs::read(&choice_file).map_err(|_| Error::Input)?,
            )? != old["archiveChoiceSha256"]
            || locked(&lease_path)?
        {
            return Err(Error::Input);
        }
        let path = archive_root
            .join("local")
            .join(recording.to_string())
            .join(room.credentials.participant_id.to_string());
        if inventory(&app, &path)? != old["recordingFiles"] {
            return Err(Error::Input);
        }
        Some(path)
    } else {
        None
    };
    let hub = preview::Hub::new(); // Idle preview consent remains off; no idle source.
    let (driver, driver_rx) = async_mpsc::channel(4);
    let driver_rx = Mutex::new(Some(driver_rx));
    let (ports, mut port) = async_mpsc::unbounded_channel();
    let (sources, mut source) = async_mpsc::unbounded_channel();
    let owned = app.clone();
    let preview = hub.clone();
    let origin = clock.origin();
    let factory: recording::Factory = Arc::new(move |mut scope| {
        // Fixture clock/Io only: the real actor acquired the profile/room leases.
        // No successful signaling connection or core command-admission claim.
        scope.origin = origin;
        let rx = driver_rx
            .lock()
            .unwrap()
            .take()
            .expect("one synthetic recorder");
        let app = owned.clone();
        let sent = sources.clone();
        let input: video_source::Factory = Arc::new(move |plan, settings, frames| {
            let (source, state) =
                Camera::synthetic_probe(app.clone()).factory()(plan, settings, frames)?;
            sent.send(state.clone()).map_err(|_| Error::Thread)?;
            Ok((source, state))
        });
        let specs = vec![media_recorder::Spec::Video {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: input,
            live_source: None,
            settings,
            label: "Synthetic NV12".into(),
        }];
        let preview = preview.clone();
        let ports = ports.clone();
        Recorder::spawn(scope, move |scope, mut io| async move {
            ports
                .send(Port {
                    state: io.updates.subscribe(),
                    camera: scope.camera.clone(),
                    archive: scope.archive.clone(),
                })
                .expect("synthetic controller port");
            // Retain the real core inbox/alive contract while this fixture
            // injects commands through an equally bounded controller Io inbox.
            let _core_commands = std::mem::replace(&mut io.commands, rx);
            media_recorder::run(scope, io, specs, Some(preview)).await;
        })
    });
    let result=rt.block_on(async{
        let (room_commands,commands)=async_mpsc::channel(4);let (updates,mut state)=watch::channel(Snapshot::default());
        let actor=tokio::spawn(localtake_native_core::run_with_recorder(store,commands,updates,factory));
        let context=android_platform::Context::install(app.clone());
        trace.step("controller-enter",None,None,"");
        let mut failure_state:Option<watch::Receiver<RecorderSnapshot>>=None;
        let mut failure_source:Option<watch::Receiver<video_source::State>>=None;
        let mut failure_camera:Option<localtake_native_core::live::Camera>=None;
        let mut predecessor_restored:Option<Value>=None;
        let attempt=async{
            // Replacement actor must restore the persisted choice itself.
            if generation==1 {room_commands.send(Command::Archive{directory:Some(archive_root.clone())}).await.map_err(|_|Error::Thread)?;}
            tokio::time::timeout(Duration::from_secs(20),state.wait_for(|s|s.archive.available)).await.map_err(|_|Error::Timeout)?.map_err(|_|Error::Thread)?;
            let restored=state.borrow().archive.clone();
            if restored.directory!=archive_root.to_string_lossy()||!restored.error.is_empty(){return Err(Error::Input);}
            if let Some(old)=&old {
                let entries=&restored.entries;
                if entries.len()!=1||entries[0].recording_id.to_string()!=old["recordingId"].as_str().ok_or(Error::Input)?
                    ||entries[0].participant_id!=room.credentials.participant_id||entries[0].completion!=if active_abort{CompletionMetadata::Missing}else{CompletionMetadata::Partial}||entries[0].issue.is_some(){return Err(Error::Input);}
            }else if !restored.entries.is_empty(){return Err(Error::Input);}
            room_commands.send(Command::Resume{key:room.key()}).await.map_err(|_|Error::Thread)?;
            let mut port=tokio::time::timeout(Duration::from_secs(20),port.recv()).await.map_err(|_|Error::Timeout)?.ok_or(Error::Thread)?;
            failure_state=Some(port.state.clone());failure_camera=Some(port.camera.clone());
            trace.step("room-opened-context-installed",None,None,"");
            let archive=port.archive.take().ok_or(Error::Input)?;
            if !locked(&lease_path)?||Store::open(&profile,&locks).err()!=Some(localtake_native_core::Error::ProfileInUse){return Err(Error::Input);}
            if let Some(old)=&old {
                previous_scan(&archive,old,&room)?;
                if inventory(&app,previous_tree.as_ref().ok_or(Error::Input)?)?!=old["recordingFiles"]{return Err(Error::Input);}
                if active_abort {
                    predecessor_restored=Some(active_abort::restored(&app,&archive,old,&room,previous_tree.as_ref().ok_or(Error::Input)?)?);
                }
            }
            wait(&mut port.state,Phase::Idle).await?;trace.step("controller-idle",None,None,"");
            let mut take=RecorderTake{id:Uuid::new_v4(),command_id:Uuid::new_v4(),created_at:"2026-11-07T16:30:00Z".into(),phase:"preparing".into(),participants:vec![room.credentials.participant_id],ready:vec![],excluded:Default::default(),start_at:None,stop_at:None,markers:vec![]};
            if old.as_ref().is_some_and(|o|o["recordingId"]==take.id.to_string()){return Err(Error::Input);}
            let plan=clock.prepare_take(room.credentials.room_id,room.credentials.participant_id,take.clone()).map_err(|_|Error::Timestamp)?;
            set_start(&app,Instant::now()+Duration::from_secs(30))?;
            driver.send(recording::Input::Prepare{plan:plan.clone(),quality:Quality::P720}).await.map_err(|_|Error::Thread)?;
            wait(&mut port.state,Phase::Preparing).await?;
            // Enable only after Prepare admission; no idle-only factory is used.
            if with_live{port.camera.set_enabled(true);}
            trace.step("controller-preparing",None,None,"");
            let prepared=wait(&mut port.state,Phase::Prepared).await?;
            if !prepared.source_ready||prepared.token!=Some(plan.token()){return Err(Error::Input);}
            drop(context);
            if android_platform::activity().is_some(){return Err(Error::Input);}
            let mut source=tokio::time::timeout(Duration::from_secs(5),source.recv()).await.map_err(|_|Error::Timeout)?.ok_or(Error::Thread)?;
            failure_source=Some(source.clone());
            trace.step("controller-prepared-context-cleared",None,Some(&source.borrow()),"");
            let (tokens,callbacks)=recreate::callback_check(&app,if process_restart{1}else{generation})?;
            // Numeric tuples are process-local and may repeat after actual death.
            // Do not inject an old process tuple and call its collision stale.
            if process_restart&&(tokens[3..]!=[1,1,1]||generation==2&&tokens[..3]!=[1,1,1]){return Err(Error::Input);};
            trace.step("callbacks-checked",None,Some(&source.borrow()),"");
            let first=((clock.now_ms()+1000.)*1000.).ceil() as u64;
            set_start(&app,plan.origin()+Duration::from_micros(first+10000))?;
            take.phase="recording".into();take.ready.push(room.credentials.participant_id);take.start_at=Some(first as f64/1000.+100.);
            let start=plan.start(&take,&clock).map_err(|_|Error::Timestamp)?;
            driver.send(recording::Input::Start(start.clone())).await.map_err(|_|Error::Thread)?;
            trace.step("controller-start-sent",None,Some(&source.borrow()),"");
            let recording=wait(&mut port.state,Phase::Recording).await?;
            trace.step("controller-recording",None,Some(&source.borrow()),"");
            if active_abort && generation==1 {
                frames(&mut source,&mut samples,32).await?;
                active_abort::checkpoint(&app,id,mode,&room,&room_bytes,&choice_file,&archive_root,&archive,&lease_path,&mut port.state,&source,&samples,trace).await?;
                // Only the host may terminate the exact owned fixture process.
                // If it does not, take the existing real failure cleanup path.
                tokio::time::sleep(Duration::from_secs(45)).await;
                return Err(Error::Timeout);
            }
            frames(&mut source,&mut samples,40).await?;
            let observed=samples.borrow().clone();
            if observed.len()!=40||observed[0]<first||observed[0]>first+20000||observed.windows(2).any(|w|w[1]-w[0]!=100000)||!good_preview(&hub){return Err(Error::Input);}
            let live=port.camera.state();
            if live.active!=with_live||with_live&&!live.error.is_empty(){return Err(Error::Input);}
            let preview_us=hub.snapshot().frame.ok_or(Error::Input)?.at_us;
            trace.step("media-observed",None,Some(&source.borrow()),"");
            let retired=if generation==1{
                recreate::request(&app,"controller-running-lookahead",&pause)?;
                super::ended(&mut source).await?;
                tokio::time::timeout(Duration::from_secs(20),port.state.wait_for(|s|s.phase==Phase::Recording&&!s.source_ready)).await.map_err(|_|Error::Timeout)?.map_err(|_|Error::Thread)?;
                let retired=port.state.borrow().clone();
                trace.step("controller-source-retired",None,Some(&source.borrow()),"");
                // Real room shutdown -> actual Recorder wrapper shutdown ->
                // MediaRecorder.finish. Do not manually join its child owners.
                room_commands.send(Command::Disconnect).await.map_err(|_|Error::Thread)?;
                Some(retired)
            }else{
                driver.send(recording::Input::Stop(start.stop(take.id,start.server_start_ms()+4010.,&clock).map_err(|_|Error::Timestamp)?)).await.map_err(|_|Error::Thread)?;
                trace.step("controller-stop-sent",None,Some(&source.borrow()),"");None
            };
            let finished=wait(&mut port.state,Phase::Finished).await?;
            trace.step("controller-finished",None,Some(&source.borrow()),"");
            let status=finished.status.as_ref().ok_or(Error::Input)?;let saved=generation==2;let count=if saved{40}else{39};
            if status.recording_id!=plan.recording_id()||status.state!=if saved{SourceState::Saved}else{SourceState::Partial}||status.sources.len()!=1||port.camera.state().active||hub.snapshot().frame.is_some(){return Err(Error::Input);}
            let s=&status.sources[0];
            if s.state!=status.state||s.segments!=2||s.saved_seconds!=count as f64/10.||s.captured_seconds!=count as f64/10.||s.error.is_some()==saved{return Err(Error::Input);}
            if saved&&(!finished.source_ready||!finished.reason.is_empty()){return Err(Error::Input);}
            recreate::retirement(tokens)?;
            let java=stats(&app)?;if java!=vec![1,40,40,1,if saved{0}else{7},40]{return Err(Error::Input);}
            let tap=_observation.tap()?;let bytes=vec![0;settings(Quality::P720).frame_bytes().map_err(|_|Error::Input)?];
            tap.next.frame(settings(Quality::P720),video_source::Color::Bt709Limited(video_source::Transfer::Bt709),first+9_000_000,&bytes);
            if hub.snapshot().frame.is_some()||port.camera.state().active{return Err(Error::Input);}
            let report=archive.scan(plan.recording_id(),room.credentials.participant_id).map_err(|_|Error::Input)?;
            if report.complete!=saved||report.segments.len()!=2||!report.uncommitted.is_empty(){return Err(Error::Input);}
            let mut hashes=Vec::new();let mut segment_frames=Vec::new();let mut seen=0usize;
            for segment in &report.segments{
                let n=segment.frame_count.ok_or(Error::Input)? as usize;
                if n!=if seen==0{20}else{count-20}||segment.media_start_us!=observed[seen]||segment.media_duration_us!=n as u64*100000||segment.first_frame_is_key!=Some(true){return Err(Error::Input);}
                let path=archive_root.join("local").join(plan.recording_id().to_string()).join(room.credentials.participant_id.to_string()).join("tracks").join(segment.track_id.to_string()).join(segment.epoch_id.to_string()).join(&segment.file_name);
                let decoded=android_platform::call_on(&app,|e,a|{let path=e.new_string(path.to_str().ok_or(jni::errors::Error::NullPtr("controller archive"))?)?;e.call_method(a,"localTakeStoredCycleCheck","(Ljava/lang/String;II)I",&[JValue::Object(&path),JValue::Int(seen as i32),JValue::Int(n as i32)])?.i()}).ok_or(Error::Input)?;
                if decoded!=n as i32{return Err(Error::Input);}seen+=n;hashes.push(segment.sha256.clone());segment_frames.push(n);
            }
            if let Some(old)=&old {
                previous_scan(&archive,old,&room)?;
                if inventory(&app,previous_tree.as_ref().ok_or(Error::Input)?)?!=old["recordingFiles"]{return Err(Error::Input);}
                let entries=archive.catalog().map_err(|_|Error::Input)?;
                if entries.len()!=2||entries.iter().any(|e|e.issue.is_some()||e.participant_id!=room.credentials.participant_id)
                    ||!entries.iter().any(|e|e.recording_id==plan.recording_id()&&e.completion==CompletionMetadata::SourcesSaved)
                    ||!entries.iter().any(|e|e.recording_id.to_string()==old["recordingId"].as_str().unwrap_or("")&&e.completion==if active_abort{CompletionMetadata::Missing}else{CompletionMetadata::Partial}){return Err(Error::Input);}
            }
            drop(archive);
            if seen!=count||!matches!(Archive::open(&archive_root),Err(OriginalError::Busy)){return Err(Error::Input);}
            Ok::<_,Error>(json!({"restoredArchiveSnapshot":restored,"actualMediaRecorder":true,"actualRecorderWrapper":true,"directFixtureIoCommands":true,"scopeClockInjected":true,"signalingAdmissionTested":false,"sourceJoinedByController":true,"fileWorkersJoinedByController":true,"contextCleared":true,"slotRetired":true,"callbacksTested":generation==2&&!process_restart,"callbackGenerations":callbacks,"tokens":tokens,"sourceFrames":observed.len(),"sourceTimesUs":observed,"syntheticJavaStats":java,"frames":count,"decoded":seen,"complete":saved,"state":if saved{"Saved"}else{"Partial"},"savedUs":count*100000,"capturedUs":count*100000,"segmentSha256":hashes,"segmentFrames":segment_frames,"previewRgbBeforeClose":true,"previewBeforeCloseUs":preview_us,"previewRetired":true,"staleTapIgnored":true,"liveIdrAccepted":live.active,"liveWorkerClosedByController":with_live,"recordingSnapshot":recording,"retiredSnapshot":retired,"finishedSnapshot":finished,"profileLeaseHeldBeforeCapture":true,"identityLeaseHeldBeforeCapture":true,"archiveHeldByActorUntilShutdown":true,"archive":format!("synthetic-archives/{}",archive_root.file_name().unwrap().to_str().unwrap()),"recordingId":plan.recording_id(),"participantId":room.credentials.participant_id,"controllerRoot":format!("synthetic-controller/{}",root.file_name().unwrap().to_str().unwrap())}))
        }.await;
        // Also on test failure, request actual room shutdown and join the real
        // actor. No abort, detached JoinHandle or cleanup-only success claim.
        let before_shutdown=failure_state.as_ref().map(|s|s.borrow().clone());
        let source_before=failure_source.as_ref().map(|s|format!("{:?}",*s.borrow()));
        if attempt.is_err()&&(mode=="recreate-controller-capacity-diagnostic"||mode=="recreate-controller-capacity-consumer"){
            let _=android_platform::call_on(&app,|e,a|{e.call_method(a,"localTakeCapacityRelease","()V",&[])?;Ok(())});
        }
        let _=room_commands.send(Command::Shutdown).await;drop(room_commands);drop(driver);
        let joined=actor.await.map_err(|_|Error::Thread);
        trace.step("room-owner-joined",None,None,&format!("{joined:?}"));
        joined?;
        let mut result=match attempt{
            Ok(result)=>result,
            Err(error)=>{
                let finished=failure_state.as_ref().map(|s|s.borrow().clone());
                let camera=failure_camera.as_ref().map(|c|{let s=c.state();json!({"active":s.active,"error":s.error})});
                let mut proof=json!({"id":id,"mode":mode,"generation":generation,"attemptError":format!("{error:?}"),"beforeShutdown":before_shutdown,"finishedSnapshot":finished,"sourceBeforeShutdown":source_before,"sourceAfterJoin":failure_source.as_ref().map(|s|format!("{:?}",*s.borrow())),"roomActorJoined":true,"cameraAfterJoin":camera,"previewRetired":hub.snapshot().frame.is_none(),"sourceTimesUs":samples.borrow().clone(),"javaStats":stats(&app).ok(),"queueEvidence":super::capacity::snapshot()});
                proof["activeAbortPredecessorRestored"]=json!(predecessor_restored);
                let released=locked(&lease_path).map(|held|!held).unwrap_or(false)&&Store::open(&profile,&locks).is_ok();
                proof["profileAndIdentityReleasedAfterJoin"]=json!(released);
                proof["roomIdentityBytesUnchanged"]=json!(std::fs::read(&room_file).ok().as_deref()==Some(room_bytes.as_slice()));
                if let Ok(archive)=Archive::open(&archive_root){
                    proof["archiveReopened"]=json!(true);
                    if let Some(recording)=finished.as_ref().and_then(|s|s.recording_id){
                        if let Ok(report)=archive.scan(recording,room.credentials.participant_id){
                            let mut seen=0usize;let mut decoded=Vec::new();
                            for segment in &report.segments{
                                if let Some(n)=segment.frame_count.filter(|n|*n<=40){
                                    let path=archive_root.join("local").join(recording.to_string()).join(room.credentials.participant_id.to_string()).join("tracks").join(segment.track_id.to_string()).join(segment.epoch_id.to_string()).join(&segment.file_name);
                                    let result=android_platform::call_on(&app,|e,a|{let path=e.new_string(path.to_str().ok_or(jni::errors::Error::NullPtr("failure archive"))?)?;e.call_method(a,"localTakeStoredCycleCheck","(Ljava/lang/String;II)I",&[JValue::Object(&path),JValue::Int(seen as i32),JValue::Int(n as i32)])?.i()});
                                    decoded.push(json!({"file":segment.file_name,"sha256":segment.sha256,"expectedFrames":n,"decodedFrames":result}));seen+=n as usize;
                                }
                            }
                            proof["archiveReport"]=json!(report);proof["segmentDecodes"]=json!(decoded);
                        }
                    }
                }
                let bytes=serde_json::to_vec(&proof).map_err(|_|Error::Input)?;
                if bytes.len()>16384{return Err(Error::Input);}
                let mut file=OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{id}-g{generation}-controller-failure.json"))).map_err(|_|Error::Input)?;
                file.write_all(&bytes).and_then(|_|file.sync_all()).map_err(|_|Error::Input)?;
                return Err(error);
            }
        };
        result["queueEvidence"]=super::capacity::snapshot();
        if locked(&lease_path)?||std::fs::read(&room_file).map_err(|_|Error::Input)?!=room_bytes{return Err(Error::Input);}
        let reopened_store=Store::open(&profile,&locks).map_err(|_|Error::Input)?;
        let catalog=reopened_store.list().map_err(|_|Error::Input)?;
        if catalog.rooms.len()!=1||catalog.unreadable!=0||reopened_store.load(&room.key()).map_err(|_|Error::Input)?!=room{return Err(Error::Input);}
        drop(reopened_store);
        let reopened=Archive::open(&archive_root).map_err(|_|Error::Input)?;
        let again=reopened.scan(Uuid::parse_str(result["recordingId"].as_str().ok_or(Error::Input)?).map_err(|_|Error::Input)?,room.credentials.participant_id).map_err(|_|Error::Input)?;
        if again.complete!=(generation==2)||again.segments.iter().map(|s|s.sha256.as_str()).collect::<Vec<_>>()!=result["segmentSha256"].as_array().ok_or(Error::Input)?.iter().map(|v|v.as_str().unwrap()).collect::<Vec<_>>(){return Err(Error::Input);}
        if let Some(old)=&old {
            previous_scan(&reopened,old,&room)?;
            if inventory(&app,previous_tree.as_ref().ok_or(Error::Input)?)?!=old["recordingFiles"]{return Err(Error::Input);}
            result["previousRecording"]=json!({"recordingId":old["recordingId"],"completion":if active_abort{"Missing"}else{"Partial"},"segmentSha256":old["segmentSha256"],"uncommitted":old["archiveReport"]["uncommitted"],"allFilesExactBeforeResumeBeforeTakeAfterTakeAfterJoin":true,"predecessorActualJoinsRequired":!active_abort,"predecessorProcessAbsenceRequired":active_abort});
        }
        let final_catalog=reopened.catalog().map_err(|_|Error::Input)?;
        if final_catalog.len()!=generation as usize{return Err(Error::Input);}
        result["processRestartFixture"]=json!(process_restart);result["numericTuplesAreProcessLocal"]=json!(true);result["sourceCountersRestarted"]=json!(process_restart&&generation==2);
        result["activeProcessAbortFixture"]=json!(active_abort);
        result["activeAbortPredecessorRestored"]=json!(predecessor_restored);
        result["roomKey"]=json!(room.key());result["roomId"]=json!(room.credentials.room_id);
        result["roomIdentitySha256"]=json!(digest(&app,&room_bytes)?);
        result["archiveChoiceSha256"]=json!(digest(&app,&std::fs::read(&choice_file).map_err(|_|Error::Input)?)?);
        if let Some(old)=&old {if result["archiveChoiceSha256"]!=old["archiveChoiceSha256"]{return Err(Error::Input);}}
        let path=archive_root.join("local").join(again.recording.recording_id.to_string()).join(room.credentials.participant_id.to_string());
        result["recordingFiles"]=inventory(&app,&path)?;
        result["samePersistedRoomResumed"]=json!(generation==2);result["archiveChoiceRestoredWithoutCommand"]=json!(generation==2);
        result["roomCatalogEntries"]=json!(catalog.rooms.len());result["finalArchiveCatalog"]=json!(final_catalog);
        result["roomActorJoined"]=Value::Bool(true);result["profileLeaseReleasedAfterActualJoin"]=Value::Bool(true);result["identityLeaseReleasedAfterActualJoin"]=Value::Bool(true);result["archiveReopened"]=Value::Bool(true);result["roomIdentityBytesUnchanged"]=Value::Bool(true);
        serde_json::to_string(&result).map_err(|_|Error::Input)
    });
    result
}
