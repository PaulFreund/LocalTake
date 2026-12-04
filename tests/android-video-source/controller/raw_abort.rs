//! Persistence fixture with real worker/Recorder/room owners and direct NV12.
//! CameraSource, MediaRecorder and AndroidCameraClock admission are NOT tested.
use super::*;
use super::super::super::video_worker::{self, Worker};
use localtake_native_core::recording::TakeStatus;

struct Media {
    input: video_worker::Input,
    status: watch::Receiver<video_worker::Status>,
}
fn picture(frame: usize) -> Vec<u8> {
    let (w, h) = (1280, 720);
    let mut b = vec![0; w * h * 3 / 2];
    // storedCycles checks the existing zero-rotation four flat colors. Spatial
    // marker cells belong only to the separate rotation fixture and oracle.
    b[..w * h].fill((32 + (frame % 4) * 32) as u8);
    for pair in b[w * h..].chunks_exact_mut(2) {
        pair[0] = 96;
        pair[1] = 160;
    }
    b
}
fn worker_json(s: &video_worker::Status) -> Value {
    json!({"state":format!("{:?}",s.state),"frames":s.frames,"segments":s.segments,
        "bytes":s.bytes,"savedUs":s.saved_us,"capturedUs":s.captured_us,"error":s.error.map(|e|format!("{e:?}"))})
}
async fn ready(s: &mut watch::Receiver<video_worker::Status>) -> video_source::Result<()> {
    tokio::time::timeout(Duration::from_secs(20), s.wait_for(|s| s.state == video_worker::State::Prepared || s.error.is_some()))
        .await.map_err(|_| Error::Timeout)?.map_err(|_| Error::Thread)?;
    if s.borrow().state != video_worker::State::Prepared { return Err(Error::Input); }
    Ok(())
}
fn decode(app: &AndroidApp, root: &Path, report: &localtake_native_core::originals::Report) -> video_source::Result<Value> {
    let mut first = 0;
    let mut decodes = Vec::new();
    for segment in &report.segments {
        let n = segment.frame_count.ok_or(Error::Input)?;
        let path = root.join("tracks").join(segment.track_id.to_string()).join(segment.epoch_id.to_string()).join(&segment.file_name);
        let actual = android_platform::call_on(app, |e, a| {
            let path = e.new_string(path.to_str().ok_or(jni::errors::Error::NullPtr("direct prefix"))?)?;
            e.call_method(a,"localTakeStoredCycleCheck","(Ljava/lang/String;II)I",&[JValue::Object(&path),JValue::Int(first),JValue::Int(n as i32)])?.i()
        }).ok_or(Error::Input)?;
        if actual != n as i32 { return Err(Error::Input); }
        decodes.push(json!({"file":segment.file_name,"firstFrame":first,"frames":actual,"sha256":segment.sha256}));
        first += n as i32;
    }
    Ok(json!({"frames":first,"segments":decodes}))
}

pub(super) fn test(app: AndroidApp, id: &str, generation: i32, mode: &str, trace: &mut StageTrace) -> video_source::Result<String> {
    if mode != "recreate-controller-raw-abort" || !(1..=2).contains(&generation) || Uuid::parse_str(id).map_err(|_|Error::Input)?.to_string()!=id { return Err(Error::Input); }
    let _capacity = super::super::capacity::Guard::install(true)?;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|Error::Thread)?;
    let dir = app.internal_data_path().ok_or(Error::Input)?;
    let root = dir.join("synthetic-controller").join(id);
    let archive_root = dir.join("synthetic-archives").join(id);
    let old = if generation == 2 { Some(active_abort::predecessor(&app,&dir,id,mode)?) } else {
        if root.exists() || archive_root.exists() { return Err(Error::Input); }
        std::fs::create_dir_all(&archive_root).map_err(|_|Error::Input)?;
        None
    };
    let (profile, locks) = (root.join("profile"), root.join("locks"));
    let store = Arc::new(Store::open(&profile,&locks).map_err(|_|Error::Input)?);
    let room = if let Some(old) = &old {
        let c = store.list().map_err(|_|Error::Input)?;
        if c.rooms.len()!=1 || c.unreadable!=0 { return Err(Error::Input); }
        let room = store.load(&c.rooms[0].key).map_err(|_|Error::Input)?;
        if old["roomKey"]!=room.key() || old["roomId"]!=room.credentials.room_id.to_string() || old["participantId"]!=room.credentials.participant_id.to_string()
            || room.endpoint.as_str()!="http://127.0.0.1:9/" || room.credentials.token!="synthetic-only" || old["directSyntheticNv12"]!=true { return Err(Error::Input); }
        room
    } else { SavedRoom {version:1,endpoint:Endpoint::parse("http://127.0.0.1:9").map_err(|_|Error::Input)?,name:"Synthetic direct worker".into(),
        credentials:Credentials {room_id:Uuid::new_v4(),participant_id:Uuid::new_v4(),token:"synthetic-only".into(),invite_token:None}} };
    let room_file = profile.join("rooms").join(format!("{}.json",room.key()));
    let room_bytes = if old.is_some() { std::fs::read(&room_file).map_err(|_|Error::Input)? } else {
        let bytes = serde_json::to_vec(&room).map_err(|_|Error::Input)?;
        let mut f = OpenOptions::new().write(true).create_new(true).open(&room_file).map_err(|_|Error::Input)?;
        f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|_|Error::Input)?; bytes
    };
    let lease = locks.join(format!("{}-{}.lock",room.key(),room.credentials.participant_id));
    let choice = profile.join("archive-choice.json");
    if let Some(old)=&old {
        if digest(&app,&room_bytes)?!=old["roomIdentitySha256"] || digest(&app,&std::fs::read(&choice).map_err(|_|Error::Input)?)?!=old["archiveChoiceSha256"] || locked(&lease)? { return Err(Error::Input); }
    }
    let mut clock=SessionClock::new(); clock.welcome("synthetic-direct-clock");
    for _ in 0..3 { std::thread::sleep(Duration::from_millis(2)); let n=clock.now_ms();let t=clock.probe(n).ok_or(Error::Timestamp)?;
        if !clock.accept(t,n+100.,n+100.,n,"synthetic-direct-clock") { return Err(Error::Timestamp); } }
    let (driver,driver_rx)=async_mpsc::channel(4); let driver_rx=Mutex::new(Some(driver_rx));
    let (ports,mut port)=async_mpsc::unbounded_channel(); let (media,mut media_rx)=async_mpsc::channel(1);
    let joined=Arc::new(Mutex::new(Value::Null)); let owner_joined=joined.clone(); let origin=clock.origin();
    let factory:recording::Factory=Arc::new(move |mut scope| {
        scope.origin=origin; let rx=driver_rx.lock().unwrap().take().expect("one direct Recorder");
        let ports=ports.clone();let media=media.clone();let joined=owner_joined.clone();
        Recorder::spawn(scope,move |scope,mut io| async move {
            let _core_commands=std::mem::replace(&mut io.commands,rx);
            io.updates.send_replace(RecorderSnapshot {phase:Phase::Idle,..Default::default()});
            ports.send(Port {state:io.updates.subscribe(),camera:scope.camera.clone(),archive:scope.archive.clone()}).expect("direct port");
            let mut worker:Option<Worker>=None;let mut input:Option<video_worker::Input>=None;let mut reason=String::new();
            loop {
                let command=tokio::select! { biased; _=io.shutdown.wait_for(|v|*v)=>None, c=io.commands.recv()=>c };
                let Some(command)=command else { break; };
                match command {
                    recording::Input::Prepare{plan,quality:_} if worker.is_none()=>{
                        io.updates.send_replace(RecorderSnapshot{phase:Phase::Preparing,recording_id:Some(plan.recording_id()),token:Some(plan.token()),..Default::default()});
                        let spawned=scope.archive.clone().ok_or(Error::Input).and_then(|a|Worker::spawn(a,plan,video_worker::Spec{participant_name:scope.participant_name.clone(),label:"Direct synthetic NV12".into(),settings:settings(Quality::P720)}).map_err(|_|Error::Input));
                        match spawned {
                            Ok((w,i,mut s))=>{worker=Some(w);input=Some(i.clone());
                                if let Err(e)=ready(&mut s).await {reason=format!("prepare {e:?}");break;}
                                if media.send(Media{input:i,status:s}).await.is_err(){reason="direct port closed".into();break;}
                                io.updates.send_modify(|s|{s.phase=Phase::Prepared;s.source_ready=true;});
                            },
                            Err(e)=>{reason=format!("spawn {e:?}");break;}
                        }
                    },
                    recording::Input::Start(plan)=>{
                        if input.as_ref().is_none_or(|i|i.start(plan).is_err()){reason="direct start rejected".into();break;}
                        io.updates.send_modify(|s|s.phase=Phase::Recording);
                    },
                    recording::Input::Stop(plan)=>{if input.as_ref().is_none_or(|i|i.stop(plan).is_err()){reason="direct stop rejected".into();}break;},
                    recording::Input::Interrupt(text)=>{reason=text;break;},
                    _=>{reason="direct command order".into();break;}
                }
            }
            io.updates.send_modify(|s|{s.phase=Phase::Finalizing;s.source_ready=false;});
            let result=if let Some(mut w)=worker { Some(w.close().await) } else { None };
            let mut status=None;
            let proof=match result {
                Some(Ok(o))=>{
                    status=o.source.map(|s|TakeStatus{recording_id:io.updates.borrow().recording_id.unwrap(),state:s.state,sources:vec![s]});
                    json!({"actualWorkerJoined":true,"status":worker_json(&o.status),"archiveReport":o.report})
                },
                Some(Err(e))=>{reason=format!("join {e:?}");json!({"actualWorkerJoined":false,"error":reason})},
                None=>json!({"actualWorkerAllocated":false})
            };
            *joined.lock().unwrap()=proof;
            io.updates.send_modify(|s|{s.phase=Phase::Finished;s.source_ready=false;s.status=status;s.reason=reason;});
            // Scope, real Core inbox and wrapper leases live through Worker.close.
            drop(scope);
        })
    });
    rt.block_on(async {
        let (room_commands,commands)=async_mpsc::channel(4);let (updates,mut state)=watch::channel(Snapshot::default());
        let actor=tokio::spawn(localtake_native_core::run_with_recorder(store,commands,updates,factory));
        let context=android_platform::Context::install(app.clone());
        let mut observed_state=None;let mut observed_recording=None;let mut predecessor=None;
        trace.step("direct-controller-enter",None,None,"");
        let attempt=async {
            if generation==1 {room_commands.send(Command::Archive{directory:Some(archive_root.clone())}).await.map_err(|_|Error::Thread)?;}
            tokio::time::timeout(Duration::from_secs(20),state.wait_for(|s|s.archive.available)).await.map_err(|_|Error::Timeout)?.map_err(|_|Error::Thread)?;
            let restored=state.borrow().archive.clone();
            if restored.directory!=archive_root.to_string_lossy()||!restored.error.is_empty()||restored.entries.len()!=if generation==1{0}else{1}{return Err(Error::Input);}
            if generation==2&&restored.entries[0].completion!=CompletionMetadata::Missing{return Err(Error::Input);}
            room_commands.send(Command::Resume{key:room.key()}).await.map_err(|_|Error::Thread)?;
            let mut port=tokio::time::timeout(Duration::from_secs(20),port.recv()).await.map_err(|_|Error::Timeout)?.ok_or(Error::Thread)?;
            observed_state=Some(port.state.clone());let archive=port.archive.take().ok_or(Error::Input)?;
            if !locked(&lease)?||Store::open(&profile,&locks).err()!=Some(localtake_native_core::Error::ProfileInUse){return Err(Error::Input);}
            if let Some(old)=&old {
                let tree=archive_root.join("local").join(old["recordingId"].as_str().ok_or(Error::Input)?).join(room.credentials.participant_id.to_string());
                predecessor=Some(active_abort::restored(&app,&archive,old,&room,&tree)?);
            }
            wait(&mut port.state,Phase::Idle).await?;
            let mut take=RecorderTake{id:Uuid::new_v4(),command_id:Uuid::new_v4(),created_at:"2026-11-08T00:00:00Z".into(),phase:"preparing".into(),participants:vec![room.credentials.participant_id],ready:vec![],excluded:Default::default(),start_at:None,stop_at:None,markers:vec![]};
            let plan=clock.prepare_take(room.credentials.room_id,room.credentials.participant_id,take.clone()).map_err(|_|Error::Timestamp)?;
            observed_recording=Some(plan.recording_id());
            driver.send(recording::Input::Prepare{plan:plan.clone(),quality:Quality::P720}).await.map_err(|_|Error::Thread)?;
            wait(&mut port.state,Phase::Prepared).await?;
            let media=tokio::time::timeout(Duration::from_secs(5),media_rx.recv()).await.map_err(|_|Error::Timeout)?.ok_or(Error::Thread)?;
            drop(context);if android_platform::activity().is_some(){return Err(Error::Input);}
            trace.step("direct-worker-prepared",Some(&media.status.borrow()),None,"");
            let first=((clock.now_ms()+500.)*1000.).ceil() as u64;
            take.phase="recording".into();take.ready.push(room.credentials.participant_id);take.start_at=Some(first as f64/1000.+100.);
            let start=plan.start(&take,&clock).map_err(|_|Error::Timestamp)?;
            driver.send(recording::Input::Start(start.clone())).await.map_err(|_|Error::Thread)?;
            wait(&mut port.state,Phase::Recording).await?;
            let count=if generation==1{31}else{40};let mut times=Vec::new();
            for frame in 0..count {
                let at=first+frame as u64*100000;
                tokio::time::sleep_until(tokio::time::Instant::from_std(plan.origin()+Duration::from_micros(at))).await;
                tokio::time::timeout(Duration::from_secs(5),media.input.wait_capacity()).await.map_err(|_|Error::Timeout)?.map_err(|_|Error::Input)?;
                media.input.frame(plan.origin()+Duration::from_micros(at),100000,picture(frame)).map_err(|_|Error::Input)?;times.push(at);
            }
            let tree=archive_root.join("local").join(plan.recording_id().to_string()).join(room.credentials.participant_id.to_string());
            if generation==1 {
                let deadline=Instant::now()+Duration::from_secs(8);
                loop {
                    let e=super::super::capacity::snapshot();let c=&e["consumerOwners"][0];let s=media.status.borrow().clone();
                    if s.error.is_some()||port.state.borrow().phase!=Phase::Recording{return Err(Error::Input);}
                    if c["encoderPush"]["completed"]==31&&c["phase"]=="idle"&&s.segments==1{break;}
                    if Instant::now()>=deadline{return Err(Error::Timeout);}tokio::time::sleep(Duration::from_millis(50)).await;
                }
                let report=archive.scan(plan.recording_id(),room.credentials.participant_id).map_err(|_|Error::Input)?;
                if report.complete||report.segments.len()!=1||report.segments[0].frame_count!=Some(20)||report.uncommitted.len()!=1||tree.join("completion.json").exists()
                    ||!locked(&lease)?||!matches!(Archive::open(&archive_root),Err(OriginalError::Busy))||!joined.lock().unwrap().is_null(){return Err(Error::Input);}
                let decoded=decode(&app,&tree,&report)?;
                if decoded["frames"]!=20||report.segments[0].media_start_us!=first||report.segments[0].media_duration_us!=2000000{return Err(Error::Input);}
                let files=inventory(&app,&tree)?;tokio::time::sleep(Duration::from_millis(250)).await;
                if inventory(&app,&tree)?!=files{return Err(Error::Input);}
                trace.step("direct-active-prefix-ready",Some(&media.status.borrow()),None,"");
                let evidence=super::super::capacity::snapshot();let c=&evidence["consumerOwners"][0];
                if c["encoderPush"]["entered"]!=31||c["encoderPush"]["completed"]!=31||c["encoderPush"]["errors"]!=0||c["encoderFinish"]["entered"]!=0||c["ownerScopeEnded"]!=false
                    ||!evidence["firstRejected"].is_null()||!evidence["sourceJoins"].as_array().is_some_and(Vec::is_empty){return Err(Error::Input);}
                let proof=json!({"activeProcessAbort":true,"directSyntheticNv12":true,"cameraSourceExercised":false,"androidCameraClockExercised":false,"actualMediaRecorder":false,
                    "actualRecorderWrapper":true,"sourceReadyMeansDirectInputOnly":true,"noStopOrShutdownOrJoinRequested":true,"inputFrames":31,"inputTimesUs":times,"originalPushesCompleted":31,
                    "committedFrames":20,"unconfirmedAcceptedDurations":11,"recorderSnapshot":port.state.borrow().clone(),"workerSnapshot":worker_json(&media.status.borrow()),
                    "queueEvidence":evidence,"decodedPrefix":decoded,"archiveReport":report,"recordingFiles":files,"segmentSha256":[report.segments[0].sha256],
                    "recordingId":plan.recording_id(),"participantId":room.credentials.participant_id,"roomId":room.credentials.room_id,"roomKey":room.key(),
                    "controllerRoot":format!("synthetic-controller/{id}"),"archive":format!("synthetic-archives/{id}"),"roomIdentitySha256":digest(&app,&room_bytes)?,
                    "archiveChoiceSha256":digest(&app,&std::fs::read(&choice).map_err(|_|Error::Input)?)?});
                let value=serde_json::to_string(&proof).map_err(|_|Error::Input)?;if value.len()>12000{return Err(Error::Input);}
                android_platform::call_on(&app,|e,a|{let value=e.new_string(value)?;e.call_method(a,"localTakeRawAbortCheckpoint","(Ljava/lang/String;)V",&[JValue::Object(&value)])?;Ok(())}).ok_or(Error::Input)?;
                // No cleanup starts until this bounded window expires. The host
                // must prove/copy the exact live process before its one abort.
                tokio::time::sleep(Duration::from_secs(60)).await;return Err(Error::Timeout);
            }
            driver.send(recording::Input::Stop(start.stop(take.id,start.server_start_ms()+4000.,&clock).map_err(|_|Error::Timestamp)?)).await.map_err(|_|Error::Thread)?;
            let finished=wait(&mut port.state,Phase::Finished).await?;
            let out=joined.lock().unwrap().clone();
            if out["actualWorkerJoined"]!=true||out["status"]["state"]!="Saved"||out["status"]["frames"]!=40||out["status"]["savedUs"]!=4000000||out["status"]["capturedUs"]!=4000000||!out["status"]["error"].is_null(){return Err(Error::Input);}
            let report=archive.scan(plan.recording_id(),room.credentials.participant_id).map_err(|_|Error::Input)?;
            if !report.complete||report.segments.len()!=2||!report.uncommitted.is_empty()||report.segments.iter().any(|s|s.frame_count!=Some(20)||s.media_duration_us!=2000000||s.first_frame_is_key!=Some(true)){return Err(Error::Input);}
            let decoded=decode(&app,&tree,&report)?;if decoded["frames"]!=40{return Err(Error::Input);}
            let old=old.as_ref().ok_or(Error::Input)?;previous_scan(&archive,old,&room)?;
            let old_tree=archive_root.join("local").join(old["recordingId"].as_str().ok_or(Error::Input)?).join(room.credentials.participant_id.to_string());
            if inventory(&app,&old_tree)?!=old["recordingFiles"]{return Err(Error::Input);}
            Ok::<_,Error>(json!({"directSyntheticNv12":true,"cameraSourceExercised":false,"androidCameraClockExercised":false,"actualMediaRecorder":false,"actualRecorderWrapper":true,
                "signalingAdmissionTested":false,"scopeClockInjected":true,"directFixtureIoCommands":true,"contextCleared":true,"sourceReadyMeansDirectInputOnly":true,
                "inputFrames":40,"inputTimesUs":times,"frames":40,"decoded":decoded,"workerJoin":out,"finishedSnapshot":finished,"restoredArchiveSnapshot":restored,
                "previousRecording":old["recordingId"],"predecessorRestored":predecessor,"oldFilesExactAfterNewTake":true,"oldCompletion":"Missing","oldJoinsDidNotRun":true,
                "archive":format!("synthetic-archives/{id}"),"controllerRoot":format!("synthetic-controller/{id}"),"recordingId":plan.recording_id(),"participantId":room.credentials.participant_id,
                "roomId":room.credentials.room_id,"roomKey":room.key(),"segmentSha256":report.segments.iter().map(|s|s.sha256.clone()).collect::<Vec<_>>(),"archiveReport":report}))
        }.await;
        let before=observed_state.as_ref().map(|s|s.borrow().clone());
        let _=room_commands.send(Command::Shutdown).await;drop(room_commands);drop(driver);
        actor.await.map_err(|_|Error::Thread)?;trace.step("direct-room-owner-joined",None,None,"");
        let reopened_store=Store::open(&profile,&locks).map_err(|_|Error::Input)?;
        let catalog=reopened_store.list().map_err(|_|Error::Input)?;
        if locked(&lease)?||std::fs::read(&room_file).map_err(|_|Error::Input)?!=room_bytes||catalog.rooms.len()!=1||catalog.unreadable!=0||reopened_store.load(&room.key()).map_err(|_|Error::Input)?!=room{return Err(Error::Input);}
        drop(reopened_store);let reopened=Archive::open(&archive_root).map_err(|_|Error::Input)?;
        let mut result=match attempt {
            Ok(v)=>v,
            Err(error)=>{
                let mut proof=json!({"id":id,"mode":mode,"generation":generation,"attemptError":format!("{error:?}"),"directSyntheticNv12":true,
                    "cameraSourceExercised":false,"androidCameraClockExercised":false,"actualMediaRecorder":false,"roomActorJoined":true,"beforeShutdown":before,
                    "finishedSnapshot":observed_state.as_ref().map(|s|s.borrow().clone()),"workerJoin":joined.lock().unwrap().clone(),"queueEvidence":super::super::capacity::snapshot(),
                    "profileAndIdentityReleasedAfterJoin":true,"archiveReopened":true,"roomIdentityBytesUnchanged":true,"predecessorRestored":predecessor});
                if let Some(recording)=observed_recording {
                    if let Ok(report)=reopened.scan(recording,room.credentials.participant_id){
                        let tree=archive_root.join("local").join(recording.to_string()).join(room.credentials.participant_id.to_string());
                        proof["decoded"]=decode(&app,&tree,&report).unwrap_or(Value::Null);proof["archiveReport"]=json!(report);
                    }
                }
                let bytes=serde_json::to_vec(&proof).map_err(|_|Error::Input)?;if bytes.len()>16384{return Err(Error::Input);}
                let mut file=OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{id}-g{generation}-controller-failure.json"))).map_err(|_|Error::Input)?;
                file.write_all(&bytes).and_then(|_|file.sync_all()).map_err(|_|Error::Input)?;return Err(error);
            }
        };
        let old=old.as_ref().ok_or(Error::Input)?;previous_scan(&reopened,old,&room)?;
        let tree=archive_root.join("local").join(old["recordingId"].as_str().ok_or(Error::Input)?).join(room.credentials.participant_id.to_string());
        if inventory(&app,&tree)?!=old["recordingFiles"]{return Err(Error::Input);}
        let entries=reopened.catalog().map_err(|_|Error::Input)?;
        if entries.len()!=2||entries.iter().any(|e|e.issue.is_some())||!entries.iter().any(|e|e.recording_id.to_string()==old["recordingId"].as_str().unwrap_or("")&&e.completion==CompletionMetadata::Missing)
            ||!entries.iter().any(|e|e.recording_id.to_string()==result["recordingId"].as_str().unwrap_or("")&&e.completion==CompletionMetadata::SourcesSaved){return Err(Error::Input);}
        result["finalArchiveCatalog"]=json!(entries);result["queueEvidence"]=super::super::capacity::snapshot();
        result["roomActorJoined"]=json!(true);result["profileLeaseReleasedAfterActualJoin"]=json!(true);result["identityLeaseReleasedAfterActualJoin"]=json!(true);
        result["oldFilesExactAfterRoomJoin"]=json!(true);result["archiveReopened"]=json!(true);result["roomIdentityBytesUnchanged"]=json!(true);
        result["samePersistedRoomResumed"]=json!(true);result["archiveChoiceRestoredWithoutCommand"]=json!(true);
        result["roomIdentitySha256"]=json!(digest(&app,&room_bytes)?);result["archiveChoiceSha256"]=json!(digest(&app,&std::fs::read(&choice).map_err(|_|Error::Input)?)?);
        if result["archiveChoiceSha256"]!=old["archiveChoiceSha256"]{return Err(Error::Input);}
        serde_json::to_string(&result).map_err(|_|Error::Input)
    })
}
