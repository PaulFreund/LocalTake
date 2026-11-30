//! Explicit native-only hard abort during active own synthetic recording.
//! Reopening uses the saved room/archive and normal actor/export commands.
use super::*;

async fn export_partial(
    actor: &mut Actor,
    case: &Path,
    proof: &Value,
    native_host: bool,
) -> Checked<String> {
    let id: Uuid =
        serde_json::from_value(proof["recordingId"].clone()).map_err(|e| e.to_string())?;
    let own: Uuid =
        serde_json::from_value(proof["participantId"].clone()).map_err(|e| e.to_string())?;
    actor.send(Command::RefreshArchive).await;
    state(actor, "interrupted participant remains in archive", |s| {
        s.archive.available
            && !s.busy
            && s.archive
                .entries
                .iter()
                .any(|e| e.recording_id == id && e.participant_id == own)
            && (!native_host
                || s.archive
                    .sessions
                    .iter()
                    .any(|e| e.recording_id == id && e.manifest.is_some()))
    })
    .await?;
    let destination = case.join("native-export");
    if !destination.exists() {
        fs::create_dir(&destination).map_err(|e| e.to_string())?;
    }
    let participant = if native_host { None } else { Some(own) };
    let first = export_selection(actor, id, participant, destination.clone()).await?;
    let before = originals(Path::new(&first))?;
    let second = export_selection(actor, id, participant, destination).await?;
    check!(
        first == second && originals(Path::new(&second))? == before,
        "Unchanged interrupted native export bytes"
    );
    let manifest: Value = serde_json::from_slice(
        &fs::read(Path::new(&first).join(if native_host {
            "session-export.json"
        } else {
            "recording-export.json"
        }))
        .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    check!(
        manifest["sourceComplete"] == false && manifest["retirementAllowed"] == false,
        "Interrupted native source cannot create a complete export"
    );
    if !native_host {
        check!(
            manifest["sessionMembershipVerified"] == false
                && manifest["uncommittedCopied"] == false,
            "Guest participant export claims no session or uncommitted media"
        );
    }
    Ok(first)
}

async fn recover(actor: &mut Actor, case: &Path, native_host: bool) -> Checked<Value> {
    let mut proof = marker(case, "prepare-proof.json").await?;
    let id: Uuid =
        serde_json::from_value(proof["recordingId"].clone()).map_err(|e| e.to_string())?;
    let own: Uuid =
        serde_json::from_value(proof["participantId"].clone()).map_err(|e| e.to_string())?;
    let source = case
        .join("native/original/local")
        .join(id.to_string())
        .join(own.to_string());
    let before = originals(&source)?;
    let restored = state(actor, "saved archive restored without reselection", |s| {
        s.archive.available
            && !s.busy
            && s.archive
                .entries
                .iter()
                .any(|e| e.recording_id == id && e.participant_id == own)
    })
    .await?;
    proof["catalogCompletionBeforeResume"] = serde_json::to_value(
        restored
            .archive
            .entries
            .iter()
            .find(|e| e.recording_id == id && e.participant_id == own)
            .unwrap()
            .completion,
    )
    .unwrap();
    actor
        .send(Command::Resume {
            key: proof["roomKey"].as_str().ok_or("Saved native key")?.into(),
        })
        .await;
    let connected = state(actor, "same native identity and new reliable link", |s| {
        s.connected
            && s.participant_id == Some(own)
            && s.links.len() == 1
            && s.links[0].control_open
            && s.links[0].files_open
    })
    .await?;
    check!(
        connected.active.as_ref().ok_or("Resumed native room")?.key
            == proof["roomKey"].as_str().unwrap(),
        "Same stored native room"
    );
    check!(
        !matches!(
            connected.recorder.phase,
            Phase::Preparing | Phase::Prepared | Phase::Recording | Phase::Finalizing
        ),
        "No automatic native capture after crash"
    );
    write(
        case,
        "resumed.json",
        &json!({"participantId":own,"recordingId":id,
        "link":connected.links[0].link_id,"archiveRestoredWithoutFolderReselection":true,
        "recorder":connected.recorder,"recordingNotAutomaticallyRestarted":true}),
    );
    marker(case, "stop.json").await?;
    if native_host {
        actor
            .send(Command::RecordStop {
                command_id: Uuid::new_v4(),
                recording_id: id,
            })
            .await;
    }
    marker(case, "web-saved-after-native-abort.json").await?;
    let transfer = marker(case, "transfer-finished.json").await?;
    actor.send(Command::Disconnect).await;
    actor.closed().await;
    let output = export_partial(actor, case, &proof, native_host).await?;
    check!(
        originals(&source)? == before,
        "Interrupted native raw and private leftovers retained after transfer/export"
    );
    proof["nativeExportDirectory"] = json!(output);
    proof["nativeExportIsSession"] = json!(native_host);
    proof["nativeExportRepeatBytesUnchanged"] = json!(true);
    proof["nativeOriginalsUnchangedAfterAckAndExport"] = json!(true);
    proof["transfer"] = transfer;
    proof["transferLink"] = json!(connected.links[0].link_id);
    proof["persistedNativeParticipantAndArchiveRestored"] = json!(true);
    proof["recordingNotAutomaticallyRestarted"] = json!(true);
    Ok(proof)
}

#[test]
#[ignore = "Explicit own native crash stages; generated sources, guarded own HWND and loopback only."]
fn normal_native_recording_abort_process_stage() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_ORIGINAL_MIXED_ROOT").expect("Own root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-hard-abort-runtime-native-capture-")
    );
    assert_eq!(
        std::env::var("LOCALTAKE_NATIVE_RECORDING_ABORT").as_deref(),
        Ok("true")
    );
    let phase = std::env::var("LOCALTAKE_SCREEN_RESTART_PHASE").unwrap();
    assert!(["native-capture", "native-recover", "native-export"].contains(&phase.as_str()));
    let initial = phase == "native-capture";
    let native_host = std::env::var("LOCALTAKE_SCREEN_RESTART_HOST").unwrap() == "native";
    let case = root.join(if native_host {
        "native-host"
    } else {
        "web-host"
    });
    if initial {
        fs::create_dir(&case).unwrap();
    } else {
        assert!(case.is_dir());
    }
    let endpoint = std::env::var("LOCALTAKE_SCREEN_ORIGINAL_MIXED_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        if !initial {
            // The former process is gone. Scan the real archive before the normal
            // actor opens its exclusive archive lease; no synthetic inventory.
            let prepared = marker(&case, "prepare-proof.json").await.unwrap();
            let id: Uuid = serde_json::from_value(prepared["recordingId"].clone()).unwrap();
            let own: Uuid = serde_json::from_value(prepared["participantId"].clone()).unwrap();
            let archive = Archive::open(case.join("native/original")).unwrap();
            let report = archive.scan(id, own).unwrap();
            assert!(!report.complete && !report.issues.is_empty());assert_eq!(report.tracks.len(),3);
            let committed = marker(&case, "native-committed-before-abort.json").await.unwrap();
            let segments:Vec<localtake_native_core::originals::Segment> = serde_json::from_value(committed["segments"].clone()).unwrap();
            for segment in segments { assert!(report.segments.contains(&segment)); }
            write(&case, if phase == "native-recover" { "native-recovered.json" } else { "native-third-process-scan.json" }, &serde_json::to_value(report).unwrap());
            drop(archive);
        }
        let mut fixture = if initial { Some(screen_source::fixture::Fixture::create()) } else { None };
        let selection = synthetic_choices();
        if let Some(target) = fixture.as_ref() {
            assert_eq!(target.pid, std::process::id());
            let mut choices = selection.lock().unwrap();
            choices.set_screen(Some(screen_source::Screen::guarded_sdr(target.selected.as_ref().unwrap().clone()).unwrap())).unwrap();
            choices.choose_screen_live(true).unwrap();
        }
        let mut actor = if initial { Actor::spawn(&case.join("native"),selection.clone(),true) } else { Actor::open_existing(&case.join("native"),selection.clone(),false) };
        let result = if initial {
            let prepared = exercise_originals(&mut actor,&case,&endpoint,native_host,true).await;
            if let Ok(value) = &prepared {
                let mut proof=value.clone();proof["intentionalHardAbortHold"]=json!(true);
                proof["normalOwnerShutdownBeforeAbort"]=json!(false);
                write(&case,"prepare-proof.json",&proof);
                if marker(&case,"native-abort-observe.json").await.is_ok() {
                    let snapshot=actor.state.borrow().clone();
                    let id:Uuid=serde_json::from_value(proof["recordingId"].clone()).unwrap();
                    assert!(snapshot.session_open&&snapshot.archive.available&&snapshot.recorder.phase==Phase::Recording&&snapshot.recorder.recording_id==Some(id));
                    write(&case,"native-active-before-abort.json",&json!({"nativeProcessId":std::process::id(),"recordingId":id,"recorder":snapshot.recorder,"sessionOpen":snapshot.session_open,"archiveAvailable":snapshot.archive.available,"normalOwnerShutdownBeforeAbort":false}));
                    let _=marker(&case,"release-planned-abort-hold.json").await;
                }
            }
            Err(prepared.err().unwrap_or_else(||"Planned active native hard abort was not performed".into()))
        } else if phase=="native-recover" { recover(&mut actor,&case,native_host).await } else {
            let mut proof=marker(&case,"proof.json").await.unwrap();
            let before=originals(Path::new(proof["nativeExportDirectory"].as_str().unwrap())).unwrap();
            let output=export_partial(&mut actor,&case,&proof,native_host).await;
            output.and_then(|output|{check!(proof["nativeExportDirectory"].as_str()==Some(output.as_str())&&originals(Path::new(&output))?==before,"Same native export bytes after third process");proof["nativeProcessReopenedExport"]=json!(true);Ok(proof)})
        };
        actor.send(Command::Disconnect).await;actor.closed().await;actor.shutdown().await;
        selection.lock().unwrap().clear().unwrap();drop(selection);if let Some(target)=fixture.as_mut(){target.close();}
        let mut proof=result.unwrap();
        let id:Uuid=serde_json::from_value(proof["recordingId"].clone()).unwrap();let own:Uuid=serde_json::from_value(proof["participantId"].clone()).unwrap();
        let archive=Archive::open(case.join("native/original")).unwrap();let report=archive.scan(id,own).unwrap();
        assert!(!report.complete&&!report.issues.is_empty());assert_eq!(report.tracks.len(),3);proof["nativeReport"]=serde_json::to_value(report).unwrap();
        if native_host { let peer:Uuid=serde_json::from_value(proof["webParticipantId"].clone()).unwrap();let received=archive.scan(id,peer).unwrap();assert!(received.complete&&received.coverage_verified&&received.issues.is_empty());proof["receivedWebReport"]=serde_json::to_value(received).unwrap(); }
        drop(archive);proof["actualActorMediaAndTargetJoinedBeforeProof"]=json!(true);proof["archiveReopenedOnlyAfterActorShutdown"]=json!(true);proof["nativeProcessId"]=json!(std::process::id());proof["processStage"]=json!(phase);
        write(&case,if phase=="native-recover" {"proof.json"}else{"export-reopened-proof.json"},&proof);
    });
}
