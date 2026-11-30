//! Normal mixed Screen originals, direct durable transfer, recovery and export.
//! Reuses the existing own-window/media actor; no devices or external peers.
use super::*;

#[path = "mesh_originals_tests.rs"]
mod mesh_originals_tests;

#[path = "mesh_web_host_tests.rs"]
mod mesh_web_host_tests;

#[path = "late_transfer_tests.rs"]
mod late_transfer_tests;
#[path = "native_abort_tests.rs"]
mod native_abort_tests;
#[path = "restart_tests.rs"]
mod restart_tests;

fn originals(root: &Path) -> Checked<Vec<(PathBuf, Vec<u8>)>> {
    fn walk(
        base: &Path,
        p: &Path,
        out: &mut Vec<(PathBuf, Vec<u8>)>,
        total: &mut u64,
    ) -> Checked<()> {
        for e in fs::read_dir(p).map_err(|e| e.to_string())? {
            let p = e.map_err(|e| e.to_string())?.path();
            let m = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            check!(!m.is_symlink(), "Own original symlink");
            if m.is_dir() {
                if p.file_name().unwrap() != "metadata" {
                    walk(base, &p, out, total)?;
                }
            } else if !p.file_name().unwrap().to_str().unwrap().ends_with(".lock") {
                *total += m.len();
                check!(
                    *total <= 32 * 1024 * 1024 && out.len() < 256,
                    "Own fixture byte/file budget"
                );
                out.push((
                    p.strip_prefix(base).unwrap().into(),
                    fs::read(p).map_err(|e| e.to_string())?,
                ));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out, &mut 0)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}
async fn export(host: &mut Actor, id: Uuid, destination: PathBuf) -> Checked<String> {
    export_selection(host, id, None, destination).await
}
async fn export_selection(
    host: &mut Actor,
    id: Uuid,
    participant: Option<Uuid>,
    destination: PathBuf,
) -> Checked<String> {
    host.state.borrow_and_update();
    let command = match participant {
        Some(participant_id) => Command::Export {
            kind: localtake_native_core::ExportKind::Recording,
            recording_id: id,
            participant_id,
            destination,
        },
        None => Command::ExportSession {
            recording_id: id,
            destination,
        },
    };
    host.send(command).await;
    host.state
        .changed()
        .await
        .map_err(|_| "Export actor ended")?;
    let s = state(host, "normal session export", |s| {
        !s.export.running && (!s.export.output_directory.is_empty() || !s.export.error.is_empty())
    })
    .await?;
    check!(
        s.export.error.is_empty(),
        format!("Export: {}", s.export.error)
    );
    Ok(s.export.output_directory)
}
async fn exercise_originals(
    host: &mut Actor,
    case: &Path,
    endpoint: &str,
    native_host: bool,
    stop_at_partial: bool,
) -> Checked<Value> {
    exercise_originals_mode(host, case, endpoint, native_host, stop_at_partial, false).await
}
async fn exercise_originals_mode(
    host: &mut Actor,
    case: &Path,
    endpoint: &str,
    native_host: bool,
    stop_at_partial: bool,
    late_consent: bool,
) -> Checked<Value> {
    check!(
        !late_consent || !stop_at_partial,
        "Late consent requires complete transfer path"
    );
    state(host, "archive", |s| s.archive.available && !s.busy).await?;
    write(
        case,
        "ready.json",
        &json!({"nativeHost":native_host,"lateMediaTransfer":late_consent}),
    );
    if native_host {
        host.send(Command::Create {
            server: endpoint.into(),
            name: "Own native Screen host".into(),
            room_name: "Synthetic mixed Screen originals".into(),
        })
        .await;
        let s = state(host, "native room", |s| {
            s.connected && s.clock.synchronized && !s.invite_link.is_empty()
        })
        .await?;
        write(case, "invite.json", &json!({"inviteLink":s.invite_link}));
    } else {
        let join = marker(case, "join.json").await?;
        host.send(Command::Join {
            link: join["link"].as_str().ok_or("Join link")?.into(),
            name: "Own native Screen guest".into(),
        })
        .await;
    }
    let s = state(host, "native joined", |s| {
        s.connected && s.clock.synchronized && s.participant_id.is_some()
    })
    .await?;
    let own = s.participant_id.ok_or("Own id")?;
    write(case, "native-connected.json", &json!({"participantId":own}));
    let web = marker(case, "web-ready.json").await?;
    let peer: Uuid =
        serde_json::from_value(web["participantId"].clone()).map_err(|e| e.to_string())?;
    host.enable_receive();
    let ready = state(host, "both normal recorders and archives ready", |s| {
        s.participants.len() == 2
            && s.participants.iter().all(|p| p.ready && p.archive_ready)
            && s.links.len() == 1
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
            && late_transfer_tests::initial_live(s, late_consent)
    })
    .await?;
    let initial_link = ready.links[0].link_id;
    let received = pictures(host, peer, false, true).await?;
    write(case, "both-ready.json", &received);
    marker(case, "start.json").await?;
    if native_host {
        host.send(Command::RecordPrepare {
            command_id: Uuid::new_v4(),
        })
        .await;
    }
    let started = state(host, "mixed original recording", |s| {
        s.recorder.phase == Phase::Recording
    })
    .await?;
    let id = started.recorder.recording_id.ok_or("Take id")?;
    write(
        case,
        "recording.json",
        &json!({"recordingId":id,"participantId":own}),
    );
    marker(case, "rebuild-during-recording.json").await?;
    let recording_link = |s: &Snapshot| {
        s.recorder.phase == Phase::Recording
            && s.recorder.recording_id == Some(id)
            && s.links.len() == 1
            && s.links[0].link_id != initial_link
            && s.links[0].control_open
            && s.links[0].files_open
    };
    let first = state(host, "live rebuild preserves active take", recording_link).await?;
    write(
        case,
        "recording-link-first-media-state.json",
        &json!({"screen":first.live_screen.active,"camera":first.live_camera.active,
            "audio":first.live_audio.active,"sameTake":first.recorder.recording_id==Some(id)}),
    );
    // Reliable channels can reopen before the independent live pipelines have
    // published their next state. Require the same invariant within the bounded
    // state wait, rather than sampling only the first channel-ready snapshot.
    let rebuilt = state(
        host,
        "independent live during original after rebuild",
        |s| {
            recording_link(s)
                && s.live_screen.active
                && late_transfer_tests::initial_live(s, late_consent)
        },
    )
    .await?;
    write(
        case,
        "recording-link-verified.json",
        &json!({"link":rebuilt.links[0].link_id,"sameTake":true}),
    );
    if std::env::var("LOCALTAKE_NATIVE_RECORDING_ABORT").as_deref() == Ok("true") {
        let active = state(host, "committed native sources before crash", |s| {
            s.recorder.phase == Phase::Recording
                && s.recorder.recording_id == Some(id)
                && s.recorder.status.as_ref().is_some_and(|status| {
                    status.state == SourceState::Recording
                        && status.sources.len() == 3
                        && status.sources.iter().all(|source| source.segments >= 2)
                })
        })
        .await?;
        return Ok(
            json!({"nativeHost":native_host,"participantId":own,"webParticipantId":peer,
            "recordingId":id,"roomKey":ready.active.as_ref().ok_or("Saved room")?.key,
            "initialLink":initial_link,"recordingLink":rebuilt.links[0].link_id,
            "nativeProcessId":std::process::id(),"recorder":active.recorder,
            "nativeOnlyHardAbortDuringRecording":true}),
        );
    }
    let browser_capture_abort =
        std::env::var("LOCALTAKE_SCREEN_RECORDING_ABORT").as_deref() == Ok("true");
    if browser_capture_abort {
        marker(case, "web-aborted.json").await?;
        let after = host.state.borrow().clone();
        write(
            case,
            "native-after-browser-abort.json",
            &json!({"nativeProcessId":std::process::id(),"recordingId":id,
                "sameTake":after.recorder.recording_id==Some(id),"recorder":after.recorder}),
        );
    }
    marker(case, "stop.json").await?;
    if native_host {
        host.send(Command::RecordStop {
            command_id: Uuid::new_v4(),
            recording_id: id,
        })
        .await;
    }
    let saved = state(host, "normal original finalization", |s| {
        s.recorder.phase == Phase::Finished
            && s.recorder.recording_id == Some(id)
            && s.recorder.status.is_some()
    })
    .await?;
    let status = saved.recorder.status.as_ref().unwrap();
    check!(
        status.state == SourceState::Saved && status.sources.len() == 3,
        format!(
            "Native original status: {}",
            serde_json::to_string(&saved.recorder).unwrap()
        )
    );
    let source = case
        .join("native/original/local")
        .join(id.to_string())
        .join(own.to_string());
    let before = originals(&source)?;
    check!(!before.is_empty(), "Saved native source files");
    write(
        case,
        "native-saved.json",
        &json!({"recordingId":id,"participantId":own,"status":saved.recorder.status}),
    );
    if browser_capture_abort {
        let web = marker(case, "web-recovery-verified.json").await?;
        host.send(Command::Disconnect).await;
        host.closed().await;
        host.send(Command::RefreshArchive).await;
        state(host, "capture-abort session archive", |s| {
            (!native_host
                || s.archive
                    .sessions
                    .iter()
                    .any(|e| e.recording_id == id && e.manifest.is_some()))
                && s.archive
                    .entries
                    .iter()
                    .any(|e| e.recording_id == id && e.participant_id == own)
        })
        .await?;
        let destination = case.join("native-export");
        fs::create_dir(&destination).map_err(|e| e.to_string())?;
        let participant = if native_host { None } else { Some(own) };
        let first = export_selection(host, id, participant, destination.clone()).await?;
        let bytes = originals(Path::new(&first))?;
        let second = export_selection(host, id, participant, destination).await?;
        check!(
            first == second && originals(Path::new(&second))? == bytes,
            "Capture-abort native repeated export bytes"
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
            manifest["sourceComplete"] == !native_host
                && manifest["retirementAllowed"] == false
                && (native_host || manifest["sessionMembershipVerified"] == false),
            "Host session remains partial; guest exports only its own complete participant"
        );
        check!(
            originals(&source)? == before,
            "Native originals survive capture-abort export"
        );
        return Ok(
            json!({"nativeHost":native_host,"participantId":own,"webParticipantId":peer,
            "recordingId":id,"initialLink":initial_link,"recordingLink":rebuilt.links[0].link_id,
            "browserOnlyHardAbortDuringRecording":true,"webRecovery":web,
            "nativeExportDirectory":first,"nativeExportIsSession":native_host,"nativeExportRepeatBytesUnchanged":true,
            "nativeOriginalsUnchangedAfterAckAndExport":true,
            "nativeWasNotHardAborted":true}),
        );
    }
    let partial = marker(case, "partial-observed.json").await?;
    write(
        case,
        "native-partial-seen.json",
        &json!({"originalsUnchanged":originals(&source)?==before}),
    );
    if stop_at_partial {
        return Ok(
            json!({"nativeHost":native_host,"participantId":own,"webParticipantId":peer,
            "recordingId":id,"roomKey":ready.active.as_ref().ok_or("Saved room")?.key,
            "initialLink":initial_link,"recordingLink":rebuilt.links[0].link_id,
            "liveRebuildPreservedRecording":true,"partial":partial,
            "nativeOriginalsUnchangedBeforeRestart":originals(&source)?==before}),
        );
    }
    let late_media = if late_consent {
        Some(late_transfer_tests::request(host, case, &ready, id, &before).await?)
    } else {
        None
    };
    marker(case, "transfer-rebuilt.json").await?;
    let transfer_link = state(host, "transfer rebuild", |s| {
        s.links.len() == 1
            && s.links[0].link_id != rebuilt.links[0].link_id
            && s.links[0].control_open
            && s.links[0].files_open
    })
    .await?;
    let transferred = marker(case, "transfer-finished.json").await?;
    check!(
        originals(&source)? == before,
        "Native originals preserved after actual transfer ACK"
    );
    host.send(Command::Disconnect).await;
    host.closed().await;
    let mut export_directory = None;
    let mut export_repeat = false;
    if native_host {
        host.send(Command::RefreshArchive).await;
        state(host, "two participant native archive", |s| {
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
        fs::create_dir(&destination).map_err(|e| e.to_string())?;
        let first = export(host, id, destination.clone()).await?;
        let exported = originals(Path::new(&first))?;
        let second = export(host, id, destination).await?;
        check!(
            first == second && originals(Path::new(&second))? == exported,
            "Repeated native session export preserves bytes"
        );
        check!(
            originals(&source)? == before,
            "Native originals retained after export"
        );
        export_directory = Some(first);
        export_repeat = true;
    }
    Ok(
        json!({"nativeHost":native_host,"participantId":own,"webParticipantId":peer,"recordingId":id,
        "initialLink":initial_link,"recordingLink":rebuilt.links[0].link_id,"transferLink":transfer_link.links[0].link_id,
        "liveRebuildPreservedRecording":true,"receivedLiveBeforeTake":received,"partial":partial,"transfer":transferred,
        "nativeOriginalsUnchangedAfterAckAndExport":true,"nativeExportDirectory":export_directory,"nativeExportRepeatBytesUnchanged":export_repeat,
        "normalRunWithMediaRecorderConsentAndExportCommands":true,"realDevicesDesktopSpeakerExternalPeer":false}),
        // The ordinary mode retains the same transfer/export assertions above.
    )
    .map(|mut value| { value["lateMediaTransfer"] = json!(late_media); value })
}
#[test]
#[ignore = "Explicit normal mixed Screen originals/transfer/export runner; own synthetic sources, profiles and loopback services only."]
fn normal_mixed_screen_originals_rebuild_transfer_and_export_both_hosts() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_ORIGINAL_MIXED_ROOT").expect("fresh root"),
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
            .starts_with("screen-original-mixed-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let endpoint = std::env::var("LOCALTAKE_SCREEN_ORIGINAL_MIXED_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for native_host in [true, false] {
                let case = root.join(if native_host {
                    "native-host"
                } else {
                    "web-host"
                });
                fs::create_dir(&case).unwrap();
                let mut target = screen_source::fixture::Fixture::create();
                let selected = target.selected.as_ref().unwrap().clone();
                assert_eq!(target.pid, std::process::id());
                let selection = synthetic_choices();
                {
                    let mut c = selection.lock().unwrap();
                    c.set_screen(Some(
                        screen_source::Screen::guarded_sdr(selected.clone()).unwrap(),
                    ))
                    .unwrap();
                    c.choose_screen_live(true).unwrap();
                }
                let mut actor = Actor::spawn(&case.join("native"), selection.clone(), true);
                let result =
                    exercise_originals(&mut actor, &case, &endpoint, native_host, false).await;
                actor.send(Command::Disconnect).await;
                actor.closed().await;
                assert!(!selected.busy());
                actor.shutdown().await;
                let mut result = result.unwrap();
                let id: Uuid = serde_json::from_value(result["recordingId"].clone()).unwrap();
                let own: Uuid = serde_json::from_value(result["participantId"].clone()).unwrap();
                let archive = Archive::open(case.join("native/original")).unwrap();
                let report = archive.scan(id, own).unwrap();
                assert!(report.complete && report.coverage_verified && report.issues.is_empty());
                assert_eq!(report.tracks.len(), 3);
                assert!(report.tracks.iter().any(|t| t.kind == TrackKind::Screen));
                if native_host {
                    let peer: Uuid =
                        serde_json::from_value(result["webParticipantId"].clone()).unwrap();
                    let remote = archive.scan(id, peer).unwrap();
                    assert!(
                        remote.complete && remote.coverage_verified && remote.issues.is_empty()
                    );
                    assert_eq!(remote.tracks.len(), 3);
                    result["receivedWebReport"] = serde_json::to_value(remote).unwrap();
                }
                drop(archive);
                result["nativeReport"] = serde_json::to_value(report).unwrap();
                selection.lock().unwrap().clear().unwrap();
                drop((selected, selection));
                target.close();
                result["actualActorMediaAndTargetJoinedBeforeProof"] = json!(true);
                result["archiveReopenedOnlyAfterActorShutdown"] = json!(true);
                write(&case, "proof.json", &result);
            }
        });
}
