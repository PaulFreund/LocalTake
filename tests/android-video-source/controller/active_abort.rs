//! Exact owned-process abort fixture. No production recovery or clock policy.
use super::*;

pub(super) fn predecessor(app: &AndroidApp, dir: &Path, id: &str, mode: &str) -> video_source::Result<Value> {
    let old=read_json(&dir.join(format!("{id}-g1-active-checkpoint.json")))?;
    let pid=android_platform::call_on(app,|e,_|e.call_static_method("android/os/Process","myPid","()I",&[])?.i()).ok_or(Error::Input)?;
    if old["id"]!=id||old["mode"]!=mode||old["generation"]!=1||old["pid"]==pid
        ||old["activeProcessAbort"]!=true||old["recorderSnapshot"]["phase"]!="recording"
        ||old["controllerRoot"]!=format!("synthetic-controller/{id}")||old["archive"]!=format!("synthetic-archives/{id}") {
        return Err(Error::Input);
    }
    for suffix in ["result","destroyed","native-ended","controller-failure"] {
        if dir.join(format!("{id}-g1-{suffix}.json")).exists(){return Err(Error::Input);}
    }
    if !dir.join("synthetic-controller").join(id).is_dir()||!dir.join("synthetic-archives").join(id).is_dir(){return Err(Error::Input);}
    Ok(old)
}

pub(super) fn restored(app:&AndroidApp,archive:&Archive,old:&Value,room:&SavedRoom,tree:&Path)->video_source::Result<Value>{
    let recording=Uuid::parse_str(old["recordingId"].as_str().ok_or(Error::Input)?).map_err(|_|Error::Input)?;
    let current=archive.scan(recording,room.credentials.participant_id).map_err(|_|Error::Input)?;
    let expected:localtake_native_core::originals::Report=serde_json::from_value(old["archiveReport"].clone()).map_err(|_|Error::Input)?;
    let raw_equal=json!(current)==old["archiveReport"];
    let typed_equal=json!(current)==json!(expected);
    previous_scan(archive,old,room)?;
    let recovery=archive.recover(recording,room.credentials.participant_id).map_err(|_|Error::Input)?;
    if recovery.repaired!=0||!recovery.issues.is_empty()||inventory(app,tree)?!=old["recordingFiles"]{return Err(Error::Input);}
    previous_scan(archive,old,room)?;
    let report=archive.scan(recording,room.credentials.participant_id).map_err(|_|Error::Input)?;
    let mut decoded=0;
    for segment in &report.segments {
        let n=segment.frame_count.ok_or(Error::Input)?;
        let path=tree.join("tracks").join(segment.track_id.to_string()).join(segment.epoch_id.to_string()).join(&segment.file_name);
        let seen=decode(app,&path,decoded,n)?;if seen!=n as i32{return Err(Error::Input);}decoded+=n;
    }
    if decoded!=20||report.uncommitted.len()!=1||report.complete{return Err(Error::Input);}
    Ok(json!({"recordingId":recording,"completion":"Missing","committedFramesDecoded":decoded,
        "committedSegmentSha256":old["segmentSha256"],"uncommitted":report.uncommitted,
        "allOldFilesExactAfterProcessDeathBeforePrepare":true,"explicitRecoveryRepaired":recovery.repaired,
        "unfinishedWriterNotPromotedOrDeleted":true,"oldJoinsDidNotRun":true,"oldProcessMustBeAbsent":true,
        "rawJsonReportEqual":raw_equal,"typedJsonReportEqual":typed_equal,"jsonNumberRepresentationChanged":!raw_equal&&typed_equal}))
}

fn decode(app:&AndroidApp,path:&Path,first:u32,count:u32)->video_source::Result<i32>{
    android_platform::call_on(app,|e,a|{
        let path=e.new_string(path.to_str().ok_or(jni::errors::Error::NullPtr("abort prefix"))?)?;
        e.call_method(a,"localTakeStoredCycleCheck","(Ljava/lang/String;II)I",&[JValue::Object(&path),JValue::Int(first as i32),JValue::Int(count as i32)])?.i()
    }).ok_or(Error::Input)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn checkpoint(
    app:&AndroidApp,id:&str,mode:&str,room:&SavedRoom,room_bytes:&[u8],choice:&Path,
    archive_root:&Path,archive:&Archive,lease:&Path,state:&mut watch::Receiver<RecorderSnapshot>,
    source:&watch::Receiver<video_source::State>,samples:&watch::Receiver<Vec<u64>>,trace:&mut StageTrace,
)->video_source::Result<()>{
    let deadline=Instant::now()+Duration::from_secs(8);
    loop {
        if !matches!(*source.borrow(),video_source::State::Running)||state.borrow().phase!=Phase::Recording{return Err(Error::Input);}
        let e=super::super::capacity::snapshot();let owner=&e["consumerOwners"][0];
        let ready=e["consumerEnabled"]==true&&owner["phase"]=="idle"&&owner["encoderPush"]["entered"]==31
            &&owner["encoderPush"]["completed"]==31&&owner["encoderFinish"]["entered"]==0&&owner["ownerScopeEnded"]==false
            &&e["sourceJoins"].as_array().is_some_and(Vec::is_empty)&&e["firstRejected"].is_null();
        let snapshot=state.borrow().clone();
        // Recorder progress is published by encoded-packet storage and can lag
        // raw input while the codec buffers output. Use the actual consumer
        // completions above; keep the unchanged snapshot as separate evidence.
        if ready&&snapshot.source_ready&&snapshot.status.as_ref().is_some_and(|s|s.sources.len()==1&&s.sources[0].segments==1){break;}
        if Instant::now()>=deadline{return Err(Error::Timeout);}
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let observed=samples.borrow().clone();if observed.len()!=32||observed.windows(2).any(|w|w[1]-w[0]!=100000){return Err(Error::Input);}
    let snapshot=state.borrow().clone();let recording=snapshot.recording_id.ok_or(Error::Input)?;
    let tree=archive_root.join("local").join(recording.to_string()).join(room.credentials.participant_id.to_string());
    let report=archive.scan(recording,room.credentials.participant_id).map_err(|_|Error::Input)?;
    if report.complete||report.segments.len()!=1||report.segments[0].frame_count!=Some(20)||report.uncommitted.len()!=1
        ||tree.join("completion.json").exists()||!locked(lease)?||!matches!(Archive::open(archive_root),Err(OriginalError::Busy)){return Err(Error::Input);}
    let segment=&report.segments[0];let path=tree.join("tracks").join(segment.track_id.to_string()).join(segment.epoch_id.to_string()).join(&segment.file_name);
    if segment.media_start_us!=observed[0]||segment.media_duration_us!=2000000||decode(app,&path,0,20)?!=20{return Err(Error::Input);}
    let files=inventory(app,&tree)?;tokio::time::sleep(Duration::from_millis(250)).await;
    if inventory(app,&tree)?!=files||!matches!(*source.borrow(),video_source::State::Running)||state.borrow().phase!=Phase::Recording{return Err(Error::Input);}
    let java=stats(app)?;if java!=vec![1,32,32,0,0,32]{return Err(Error::Input);}
    trace.step("active-abort-ready",None,Some(&source.borrow()),"");
    let mut proof=json!({"activeProcessAbort":true,"recorderSnapshot":snapshot,"sourceState":"Running",
        "sourceTimesUs":observed,"sourceFrames":32,"originalPushesCompleted":31,"committedFrames":20,
        "unconfirmedAcceptedDurations":11,"archiveReport":report,"segmentSha256":[segment.sha256],
        "recordingId":recording,"participantId":room.credentials.participant_id,"roomId":room.credentials.room_id,
        "roomKey":room.key(),"controllerRoot":format!("synthetic-controller/{id}"),"archive":format!("synthetic-archives/{id}"),
        "recordingFiles":files,"roomIdentitySha256":digest(app,room_bytes)?,
        "archiveChoiceSha256":digest(app,&std::fs::read(choice).map_err(|_|Error::Input)?)?});
    proof["queueEvidence"]=super::super::capacity::snapshot();
    proof["emittedEncodedPackets"]=proof["queueEvidence"]["consumerOwners"][0]["encodedQueuePush"]["completed"].clone();
    proof["recorderProgressMayLagRawConsumer"]=json!(true);
    proof["noStopOrShutdownOrJoinRequested"]=json!(true);
    let value=serde_json::to_string(&proof).map_err(|_|Error::Input)?;
    if value.len()>12000{return Err(Error::Input);}
    android_platform::call_on(app,|e,a|{let value=e.new_string(value)?;e.call_method(a,"localTakeActiveAbortCheckpoint","(Ljava/lang/String;)V",&[JValue::Object(&value)])?;Ok(())}).ok_or(Error::Input)
}
