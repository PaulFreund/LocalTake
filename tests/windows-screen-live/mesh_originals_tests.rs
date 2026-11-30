//! Four-member normal Original preparation, real media, RTC transfer and export.
//! Only generated sources, own guarded HWND, fresh Web profiles and loopback.
use super::*;

async fn linked(host: &mut Actor, peers: &[Uuid]) -> Checked<Snapshot> {
    state(host, "Four-member reliable mesh", |s| {
        s.connected
            && s.links.len() == 3
            && peers.iter().all(|id| {
                s.links.iter().any(|l| {
                    l.peer_id == *id && l.link_id.is_some() && l.control_open && l.files_open
                })
            })
            && s.participants.iter().filter(|p| p.connected).count() == 4
    })
    .await
}
fn link(s: &Snapshot, peer: Uuid) -> Checked<Uuid> {
    s.links
        .iter()
        .find(|l| l.peer_id == peer)
        .and_then(|l| l.link_id)
        .ok_or("Reliable role link missing".into())
}
fn same_identity(host: &Actor, before: &Snapshot) -> Checked<()> {
    let now = host.state.borrow();
    let old = before.active.as_ref().ok_or("Original identity")?;
    let active = now.active.as_ref().ok_or("Current identity")?;
    check!(
        now.connected
            && now.session_open
            && now.participant_id == before.participant_id
            && active.key == old.key
            && active.room_id == old.room_id,
        "Same leased native identity"
    );
    check!(
        host.selection.lock().unwrap().locked(),
        "Native selection retained"
    );
    Ok(())
}
async fn exercise(host: &mut Actor, case: &Path, endpoint: &str) -> Checked<Value> {
    state(host, "Native archive idle", |s| {
        s.archive.available && !s.busy
    })
    .await?;
    host.send(Command::Create {
        server: endpoint.into(),
        name: "Own native Original host".into(),
        room_name: "Synthetic four-member Originals".into(),
    })
    .await;
    let joined = state(host, "Native Original room", |s| {
        s.connected && s.clock.synchronized && !s.invite_link.is_empty()
    })
    .await?;
    let own = joined.participant_id.ok_or("Native participant")?;
    write(
        case,
        "invite.json",
        &json!({"inviteLink":joined.invite_link,"nativeId":own}),
    );
    let ids = match marker(case, "web-ready.json").await {
        Ok(ids) => ids,
        Err(error) => {
            write(
                case,
                "web-ready-native-failure.json",
                &json!({"error":error,"state":&*host.state.borrow()}),
            );
            return Err(error);
        }
    };
    let peers: [Uuid; 3] =
        ["camera", "audio", "screen"].map(|k| serde_json::from_value(ids[k].clone()).unwrap());
    let ready = state(host, "Four actual Original recorders ready", |s| {
        s.connected
            && s.clock.synchronized
            && s.participants.len() == 4
            && s.participants.iter().all(|p| p.ready && p.archive_ready)
            && s.links.len() == 3
            && s.links.iter().all(|l| l.control_open && l.files_open)
            && s.live_camera.active
            && s.live_audio.active
            && s.live_screen.active
    })
    .await?;
    host.enable_receive();
    same_identity(host, &joined)?;
    write(
        case,
        "both-ready.json",
        &json!({"links":ready.links,"participants":ready.participants,"actualOriginalReadiness":true}),
    );
    marker(case, "start.json").await?;
    host.send(Command::RecordPrepare {
        command_id: Uuid::new_v4(),
    })
    .await;
    let started = state(host, "Four-member Original take", |s| {
        s.recorder.phase == Phase::Recording
    })
    .await?;
    let id = started.recorder.recording_id.ok_or("Recording id")?;
    write(
        case,
        "recording.json",
        &json!({"recordingId":id,"participantId":own}),
    );
    marker(case, "rebuild-during-recording.json").await?;
    let recording = linked(host, &peers).await?;
    check!(
        recording.recorder.phase == Phase::Recording && recording.recorder.recording_id == Some(id),
        "RTC rebuild preserves active Original take"
    );
    check!(
        link(&recording, peers[0])? != link(&ready, peers[0])?
            && link(&recording, peers[1])? == link(&ready, peers[1])?
            && link(&recording, peers[2])? == link(&ready, peers[2])?,
        "Only selected recording link rebuilt"
    );
    same_identity(host, &joined)?;
    write(
        case,
        "recording-link-verified.json",
        &json!({"links":recording.links,"sameTake":true}),
    );
    marker(case, "stop.json").await?;
    host.send(Command::RecordStop {
        command_id: Uuid::new_v4(),
        recording_id: id,
    })
    .await;
    let saved = state(host, "Native complete Original take", |s| {
        s.recorder.phase == Phase::Finished
            && s.recorder.recording_id == Some(id)
            && s.recorder.status.is_some()
    })
    .await?;
    let status = saved.recorder.status.as_ref().unwrap();
    check!(
        status.state == SourceState::Saved && status.sources.len() == 3,
        "Three complete native Original sources"
    );
    let native_source = case
        .join("native/original/local")
        .join(id.to_string())
        .join(own.to_string());
    let original_bytes = originals(&native_source)?;
    check!(!original_bytes.is_empty(), "Native Originals exist");
    write(
        case,
        "native-saved.json",
        &json!({"recordingId":id,"participantId":own,"status":status}),
    );
    let partial = marker(case, "partial-observed.json").await?;
    check!(
        partial["participants"]
            .as_array()
            .is_some_and(|a| a.len() == 3
                && a.iter()
                    .all(|v| v["partialCommitFiles"] == 1 && v["finalAck"] == 0)),
        "Three actual partial commits without final ACK"
    );
    check!(
        originals(&native_source)? == original_bytes,
        "Native Original bytes retained during parallel partial transfers"
    );
    same_identity(host, &joined)?;
    write(
        case,
        "native-partial-seen.json",
        &json!({"nativeOriginalBytesExact":true,"sameFinishedTake":true}),
    );
    let mut before = recording;
    for (index, role) in ["camera", "audio", "screen"].iter().enumerate() {
        marker(case, &format!("transfer-{role}-rebuilt.json")).await?;
        let after = linked(host, &peers).await?;
        for (n, peer) in peers.iter().enumerate() {
            check!(
                (link(&after, *peer)? != link(&before, *peer)?) == (n == index),
                "Only selected partial-transfer link rebuilds"
            );
        }
        check!(
            after.recorder.phase == Phase::Finished && after.recorder.recording_id == Some(id),
            "Transfer rebuild cannot rearm Original take"
        );
        check!(
            originals(&native_source)? == original_bytes,
            "Native Originals unchanged across each transfer rebuild"
        );
        same_identity(host, &joined)?;
        write(
            case,
            &format!("native-transfer-{role}-verified.json"),
            &json!({"links":after.links,"nativeOriginalBytesExact":true,"sameFinishedTake":true}),
        );
        before = after;
    }
    let transfer = marker(case, "transfer-finished.json").await?;
    check!(
        transfer["participants"]
            .as_array()
            .is_some_and(|a| a.len() == 3
                && a.iter().all(|t| t["finalAck"] == 1
                    && t["receivedBytesMatch"] == true
                    && t["reusedFiles"].as_u64().is_some_and(|v| v > 0))),
        "Three resumed transfers preserve bytes and final ACK"
    );
    check!(
        originals(&native_source)? == original_bytes,
        "Native Originals unchanged after all ACKs"
    );
    host.send(Command::Disconnect).await;
    host.closed().await;
    host.send(Command::RefreshArchive).await;
    state(host, "Four complete participant archives", |s| {
        s.archive
            .entries
            .iter()
            .filter(|e| e.recording_id == id && e.recording.is_some())
            .count()
            == 4
            && s.archive
                .sessions
                .iter()
                .any(|s| s.recording_id == id && s.manifest.is_some())
    })
    .await?;
    let destination = case.join("native-export");
    fs::create_dir(&destination).map_err(|e| e.to_string())?;
    let first = export(host, id, destination.clone()).await?;
    let exported = originals(Path::new(&first))?;
    let second = export(host, id, destination).await?;
    check!(
        first == second && originals(Path::new(&second))? == exported,
        "Repeat four-participant session export byte exact"
    );
    check!(
        originals(&native_source)? == original_bytes,
        "Native Originals preserved after repeated export"
    );
    Ok(
        json!({"recordingId":id,"participantId":own,"webRoleParticipants":ids,"readyParticipants":ready.participants,
        "recordingRebuildPreservedTake":true,"partial":partial,"transfer":transfer,"nativeExportDirectory":first,
        "nativeExportRepeatBytesUnchanged":true,"nativeOriginalBytesUnchangedAfterAllAckAndExports":true,
        "normalOriginalConsentPrepareStartStopTransferExport":true,"actualFourParticipantRoom":true,
        "realDevicesDesktopSpeakerExternalPeers":false,"scope":"Native host; generated low-resolution loopback; no Web-host or physical/UHD/WAN/TURN/load acceptance"}),
    )
}

#[test]
#[ignore = "Explicit four-member Original/transfer/export runner; generated sources, owned guarded window, fresh profiles and loopback only."]
fn normal_four_member_originals_rebuild_partial_transfer_and_export() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_MESH_ORIGINALS_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("mesh-originals-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let case = root.join("four-members");
    fs::create_dir(&case).unwrap();
    let endpoint = std::env::var("LOCALTAKE_MESH_ORIGINALS_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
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
            let mut host = Actor::spawn(&case.join("native"), selection.clone(), true);
            let result = exercise(&mut host, &case, &endpoint).await;
            host.send(Command::Disconnect).await;
            host.closed().await;
            assert!(!selected.busy());
            host.shutdown().await;
            let mut proof = result.unwrap();
            let id: Uuid = serde_json::from_value(proof["recordingId"].clone()).unwrap();
            let own: Uuid = serde_json::from_value(proof["participantId"].clone()).unwrap();
            let archive = Archive::open(case.join("native/original")).unwrap();
            let mut reports = Vec::new();
            for (participant, kinds) in [
                (
                    own,
                    vec![TrackKind::Audio, TrackKind::Video, TrackKind::Screen],
                ),
                (
                    serde_json::from_value(proof["webRoleParticipants"]["camera"].clone()).unwrap(),
                    vec![TrackKind::Video],
                ),
                (
                    serde_json::from_value(proof["webRoleParticipants"]["audio"].clone()).unwrap(),
                    vec![TrackKind::Audio],
                ),
                (
                    serde_json::from_value(proof["webRoleParticipants"]["screen"].clone()).unwrap(),
                    vec![TrackKind::Screen],
                ),
            ] {
                let report = archive.scan(id, participant).unwrap();
                assert!(report.complete && report.coverage_verified && report.issues.is_empty());
                assert_eq!(report.tracks.len(), kinds.len());
                for kind in kinds {
                    assert!(report.tracks.iter().any(|t| t.kind == kind));
                }
                reports.push(serde_json::to_value(report).unwrap());
            }
            drop(archive);
            selection.lock().unwrap().clear().unwrap();
            drop((selected, selection));
            target.close();
            proof["reports"] = json!(reports);
            proof["actualActorMediaAndTargetJoinedBeforeProof"] = json!(true);
            proof["archiveReopenedOnlyAfterActorShutdown"] = json!(true);
            write(&case, "proof.json", &proof);
        });
}
