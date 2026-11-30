//! One explicitly invoked process stage. The Node runner waits for actual exit
//! before starting the next stage with the same own profile and archive.
use super::*;

async fn resume(actor: &mut Actor, case: &Path, native_host: bool) -> Checked<Value> {
    let prepared = marker(case, "prepare-proof.json").await?;
    let id: Uuid =
        serde_json::from_value(prepared["recordingId"].clone()).map_err(|e| e.to_string())?;
    let own: Uuid =
        serde_json::from_value(prepared["participantId"].clone()).map_err(|e| e.to_string())?;
    let source = case
        .join("native/original/local")
        .join(id.to_string())
        .join(own.to_string());
    let before = originals(&source)?;
    state(actor, "persisted archive automatically restored", |s| {
        s.archive.available && !s.busy
    })
    .await?;
    actor
        .send(Command::Resume {
            key: prepared["roomKey"].as_str().ok_or("Saved key")?.into(),
        })
        .await;
    let connected = state(
        actor,
        "same saved native participant after process restart",
        |s| {
            s.connected
                && s.participant_id == Some(own)
                && s.links.len() == 1
                && s.links[0].control_open
                && s.links[0].files_open
        },
    )
    .await?;
    check!(
        connected.active.as_ref().ok_or("Resumed room")?.key
            == prepared["roomKey"].as_str().unwrap(),
        "Saved native room key"
    );
    write(
        case,
        "resumed.json",
        &json!({"participantId":own,"recordingId":id,"link":connected.links[0].link_id,"archiveRestoredWithoutFolderReselection":true}),
    );
    marker(case, "transfer-rebuilt.json").await?;
    let transfer = marker(case, "transfer-finished.json").await?;
    actor.send(Command::Disconnect).await;
    actor.closed().await;
    let mut result = prepared;
    result["transferLink"] = json!(connected.links[0].link_id);
    result["transfer"] = transfer;
    result["normalRunWithMediaRecorderConsentAndExportCommands"] = json!(true);
    result["nativeOriginalsUnchangedAfterAckAndExport"] = json!(true);
    result["persistedNativeParticipantAndArchiveRestored"] = json!(true);
    if native_host {
        let output = export_again(actor, case, id).await?;
        result["nativeExportDirectory"] = json!(output);
        result["nativeExportRepeatBytesUnchanged"] = json!(true);
    }
    check!(
        originals(&source)? == before,
        "Native source bytes survive resumed transfer and export"
    );
    Ok(result)
}
async fn reopen_export(actor: &mut Actor, case: &Path, native_host: bool) -> Checked<Value> {
    let mut proof = marker(case, "proof.json").await?;
    let id: Uuid =
        serde_json::from_value(proof["recordingId"].clone()).map_err(|e| e.to_string())?;
    if native_host {
        let output = export_again(actor, case, id).await?;
        check!(
            proof["nativeExportDirectory"].as_str() == Some(output.as_str()),
            "Same export folder after third native process"
        );
        proof["nativeProcessReopenedExport"] = json!(true);
    } else {
        state(actor, "guest archive reopened after final ACK", |s| {
            s.archive.available && !s.busy
        })
        .await?;
        proof["nativeProcessReopenedAfterAck"] = json!(true);
    }
    Ok(proof)
}
async fn export_again(actor: &mut Actor, case: &Path, id: Uuid) -> Checked<String> {
    state(actor, "restored archive", |s| {
        s.archive.available && !s.busy
    })
    .await?;
    actor.send(Command::RefreshArchive).await;
    state(actor, "saved session and both participants", |s| {
        s.archive
            .entries
            .iter()
            .filter(|e| e.recording_id == id && e.recording.is_some())
            .count()
            == 2
            && s.archive
                .sessions
                .iter()
                .any(|e| e.recording_id == id && e.manifest.is_some())
    })
    .await?;
    let destination = case.join("native-export");
    if !destination.exists() {
        fs::create_dir(&destination).map_err(|e| e.to_string())?;
    }
    let first = export(actor, id, destination.clone()).await?;
    let before = originals(Path::new(&first))?;
    let second = export(actor, id, destination).await?;
    check!(
        first == second && originals(Path::new(&second))? == before,
        "Native process stage repeat export bytes"
    );
    Ok(first)
}
#[test]
#[ignore = "Explicit owned process-stage runner; generated media and own persisted profiles only."]
fn normal_mixed_screen_originals_process_stage() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_ORIGINAL_MIXED_ROOT").expect("Own root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    let hard_abort = std::env::var("LOCALTAKE_SCREEN_RESTART_ABORT").as_deref() == Ok("true");
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with(if hard_abort {
                "screen-hard-abort-runtime-"
            } else {
                "screen-process-restart-runtime-"
            })
    );
    let native_host = std::env::var("LOCALTAKE_SCREEN_RESTART_HOST").unwrap() == "native";
    let phase = std::env::var("LOCALTAKE_SCREEN_RESTART_PHASE").unwrap();
    assert!(["prepare", "resume", "export", "capture"].contains(&phase.as_str()));
    let capture = phase == "capture";
    assert_eq!(
        capture,
        std::env::var("LOCALTAKE_SCREEN_RECORDING_ABORT").as_deref() == Ok("true")
    );
    let case = root.join(if native_host {
        "native-host"
    } else {
        "web-host"
    });
    if phase == "prepare" || capture {
        fs::create_dir(&case).unwrap();
    } else {
        assert!(case.is_dir());
    }
    let endpoint = std::env::var("LOCALTAKE_SCREEN_ORIGINAL_MIXED_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let mut fixture = if phase == "prepare" || capture {
                Some(screen_source::fixture::Fixture::create())
            } else {
                None
            };
            let selection = synthetic_choices();
            if let Some(target) = fixture.as_ref() {
                assert_eq!(target.pid, std::process::id());
                let mut choices = selection.lock().unwrap();
                choices
                    .set_screen(Some(
                        screen_source::Screen::guarded_sdr(
                            target.selected.as_ref().unwrap().clone(),
                        )
                        .unwrap(),
                    ))
                    .unwrap();
                choices.choose_screen_live(true).unwrap();
            }
            let mut actor = if phase == "prepare" || capture {
                Actor::spawn(&case.join("native"), selection.clone(), true)
            } else {
                Actor::open_existing(&case.join("native"), selection.clone(), false)
            };
            let mut result = if phase == "prepare" || capture {
                exercise_originals(&mut actor, &case, &endpoint, native_host, true).await
            } else if phase == "resume" {
                resume(&mut actor, &case, native_host).await
            } else {
                reopen_export(&mut actor, &case, native_host).await
            };
            if phase == "prepare" && hard_abort {
                if let Ok(prepared) = result.as_ref() {
                    let active = actor.state.borrow().clone();
                    let mut proof = prepared.clone();
                    proof["nativeProcessId"] = json!(std::process::id());
                    proof["processStage"] = json!(phase);
                    proof["intentionalHardAbortHold"] = json!(true);
                    proof["sessionOpenBeforeAbort"] = json!(active.session_open);
                    proof["archiveAvailableBeforeAbort"] = json!(active.archive.available);
                    proof["nativeOriginalsFullyFinalizedBeforeAbort"] = json!(
                        active.recorder.phase == Phase::Finished
                            && active
                                .recorder
                                .status
                                .as_ref()
                                .is_some_and(|s| s.state == SourceState::Saved)
                    );
                    proof["nativeShutdownWasRunBeforeAbort"] = json!(false);
                    proof["actualActorMediaAndTargetJoinedBeforeProof"] = json!(false);
                    proof["archiveReopenedOnlyAfterActorShutdown"] = json!(false);
                    write(&case, "prepare-proof.json", &proof);
                    // The external runner deliberately terminates this exact
                    // owned process. On runner failure the normal abort marker
                    // still releases the wait so cleanup precedes the error.
                    let released = marker(&case, "release-planned-abort-hold.json").await;
                    result = Err(released
                        .err()
                        .unwrap_or_else(|| "Planned hard abort was not performed".into()));
                }
            }
            actor.send(Command::Disconnect).await;
            actor.closed().await;
            actor.shutdown().await;
            selection.lock().unwrap().clear().unwrap();
            drop(selection);
            if let Some(target) = fixture.as_mut() {
                target.close();
            }
            let mut proof = result.unwrap();
            let id: Uuid = serde_json::from_value(proof["recordingId"].clone()).unwrap();
            let own: Uuid = serde_json::from_value(proof["participantId"].clone()).unwrap();
            let archive = Archive::open(case.join("native/original")).unwrap();
            let report = archive.scan(id, own).unwrap();
            assert!(report.complete && report.coverage_verified && report.issues.is_empty());
            assert_eq!(report.tracks.len(), 3);
            proof["nativeReport"] = serde_json::to_value(report).unwrap();
            if native_host && phase != "prepare" && !capture {
                let peer: Uuid = serde_json::from_value(proof["webParticipantId"].clone()).unwrap();
                let received = archive.scan(id, peer).unwrap();
                assert!(
                    received.complete && received.coverage_verified && received.issues.is_empty()
                );
                proof["receivedWebReport"] = serde_json::to_value(received).unwrap();
            }
            if capture && native_host {
                let peer: Uuid = serde_json::from_value(proof["webParticipantId"].clone()).unwrap();
                let received = archive.scan(id, peer).unwrap();
                assert!(!received.complete && !received.issues.is_empty());
                assert_eq!(received.tracks.len(), 3);
                proof["receivedWebPartialReport"] = serde_json::to_value(received).unwrap();
            }
            drop(archive);
            proof["actualActorMediaAndTargetJoinedBeforeProof"] = json!(true);
            proof["archiveReopenedOnlyAfterActorShutdown"] = json!(true);
            proof["nativeProcessId"] = json!(std::process::id());
            proof["processStage"] = json!(phase);
            write(
                &case,
                if phase == "prepare" {
                    "prepare-proof.json"
                } else if phase == "resume" || capture {
                    "proof.json"
                } else {
                    "export-reopened-proof.json"
                },
                &proof,
            );
        });
}
