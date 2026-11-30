//! Production Web host, one normal native guest and two Web role guests.
//! Actual Original readiness/RTC/receipts; own synthetic sources and loopback.
use super::*;

async fn linked(actor: &mut Actor, peers: &[Uuid]) -> Checked<Snapshot> {
    state(actor, "Web-host four-member reliable mesh", |s| {
        s.connected
            && s.links.len() == 3
            && peers.iter().all(|id| {
                s.links.iter().any(|l| {
                    l.peer_id == *id && l.control_open && l.files_open && l.link_id.is_some()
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
        .ok_or("Expected native guest link missing".into())
}
fn identity(actor: &Actor, initial: &Snapshot, case: &Path) -> Checked<()> {
    let now = actor.state.borrow();
    let before = initial.active.as_ref().ok_or("Initial room identity")?;
    let room = now.active.as_ref().ok_or("Current room identity")?;
    check!(
        now.connected
            && now.session_open
            && now.participant_id == initial.participant_id
            && room.key == before.key
            && room.room_id == before.room_id,
        "Same native guest room identity"
    );
    check!(
        actor.selection.lock().unwrap().locked(),
        "Native source selection stays leased"
    );
    check!(
        matches!(
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(case.join("native/locks").join(format!(
                    "{}-{}.lock",
                    room.key,
                    now.participant_id.unwrap()
                )))
                .map_err(|e| e.to_string())?
                .try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ),
        "Native identity lease remains exclusive"
    );
    Ok(())
}
async fn receipt(source: &Path, id: Uuid, own: Uuid, destination: Uuid) -> Checked<Value> {
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        if let Ok(entries) = fs::read_dir(source.join("metadata/transfers")) {
            let mut matches = Vec::new();
            for entry in entries {
                let path = entry.map_err(|e| e.to_string())?.path();
                let m = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
                check!(
                    m.is_file() && !m.is_symlink() && m.len() <= 65536,
                    "Bounded native target receipt"
                );
                let v: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
                if v["recordingId"] == json!(id)
                    && v["participantId"] == json!(own)
                    && v["destinationId"] == json!(destination)
                {
                    matches.push(v);
                }
            }
            if matches.len() == 1 {
                let v = matches.pop().unwrap();
                check!(
                    v["complete"] == true
                        && v["files"].as_u64().is_some_and(|n| n > 0)
                        && v["manifestSha256"].as_str().is_some_and(|s| s.len() == 64),
                    "Actual persisted complete native sender receipt"
                );
                return Ok(v);
            }
            check!(matches.len() < 2, "No duplicate native target receipts");
        }
        check!(
            Instant::now() < until,
            "Actual native sender receipt deadline"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
async fn exercise(actor: &mut Actor, case: &Path) -> Checked<Value> {
    state(actor, "Native Original archive ready", |s| {
        s.archive.available && !s.busy
    })
    .await?;
    write(case, "native-ready.json", &json!({"ready":true}));
    let join = marker(case, "join.json").await?;
    let url = join["link"].as_str().ok_or("Own Web host invite")?;
    check!(
        url.starts_with("http://127.0.0.1:"),
        "Join only own loopback Web host"
    );
    actor
        .send(Command::Join {
            link: url.into(),
            name: "Own native Original guest".into(),
        })
        .await;
    let initial = state(actor, "Native guest connected", |s| {
        s.connected && s.clock.synchronized && s.participant_id.is_some()
    })
    .await?;
    let own = initial.participant_id.unwrap();
    write(case, "native-connected.json", &json!({"participantId":own}));
    let ids = marker(case, "web-ready.json").await?;
    let peers: [Uuid; 3] =
        ["camera", "audio", "screen"].map(|k| serde_json::from_value(ids[k].clone()).unwrap());
    let ready = state(
        actor,
        "Four actual Original recorders and Web host ready",
        |s| {
            s.connected
                && s.clock.synchronized
                && s.participants.len() == 4
                && s.participants.iter().all(|p| p.ready && p.archive_ready)
                && s.participants
                    .iter()
                    .any(|p| p.id == peers[0] && p.role == "host")
                && s.links.len() == 3
                && s.links.iter().all(|l| l.control_open && l.files_open)
                && s.live_camera.active
                && s.live_audio.active
                && s.live_screen.active
        },
    )
    .await?;
    actor.enable_receive();
    identity(actor, &initial, case)?;
    write(
        case,
        "both-ready.json",
        &json!({"participants":ready.participants,"links":ready.links,"webHost":peers[0]}),
    );
    marker(case, "start.json").await?;
    let started = state(actor, "Web-host initiated common Original take", |s| {
        s.recorder.phase == Phase::Recording
    })
    .await?;
    let id = started.recorder.recording_id.ok_or("Common take")?;
    write(
        case,
        "recording.json",
        &json!({"recordingId":id,"participantId":own}),
    );
    marker(case, "rebuild-during-recording.json").await?;
    let recording = linked(actor, &peers).await?;
    check!(
        recording.recorder.phase == Phase::Recording && recording.recorder.recording_id == Some(id),
        "Native guest continues same take after recording RTC loss"
    );
    for (n, peer) in peers.iter().enumerate() {
        check!(
            (link(&recording, *peer)? != link(&ready, *peer)?) == (n == 0),
            "Only Web-host/native recording link rebuilt"
        );
    }
    identity(actor, &initial, case)?;
    write(
        case,
        "recording-link-verified.json",
        &json!({"links":recording.links,"sameTake":true}),
    );
    marker(case, "stop.json").await?;
    let saved = state(actor, "Native guest Original finalization", |s| {
        s.recorder.phase == Phase::Finished
            && s.recorder.recording_id == Some(id)
            && s.recorder.status.is_some()
    })
    .await?;
    check!(
        saved
            .recorder
            .status
            .as_ref()
            .is_some_and(|s| s.state == SourceState::Saved && s.sources.len() == 3),
        "Three complete native guest Original sources"
    );
    let source = case
        .join("native/original/local")
        .join(id.to_string())
        .join(own.to_string());
    let original_bytes = originals(&source)?;
    check!(
        !original_bytes.is_empty(),
        "Saved native guest source files"
    );
    write(
        case,
        "native-saved.json",
        &json!({"recordingId":id,"participantId":own,"status":saved.recorder.status}),
    );
    let mut partials = Vec::new();
    let mut before = recording;
    let mut seen = std::collections::HashSet::new();
    for round in 0..3 {
        let partial = marker(case, &format!("partial-{round}-observed.json")).await?;
        let role = partial["role"].as_str().ok_or("Serial receive role")?;
        let who = match role {
            "native" => own,
            "audio" => peers[1],
            "screen" => peers[2],
            _ => return Err("Unknown serial receive role".into()),
        };
        check!(seen.insert(who), "Each guest source is resumed once");
        check!(
            partial["participantId"] == json!(who)
                && partial["partialCommitFiles"] == 1
                && partial["finalAck"] == 0
                && partial["activeReceives"] == 1,
            "Actual serial Web-host partial commit, no final ACK"
        );
        check!(
            originals(&source)? == original_bytes,
            "Native bytes stable while partial"
        );
        identity(actor, &initial, case)?;
        write(
            case,
            &format!("native-partial-{round}-seen.json"),
            &json!({"nativeOriginalBytesExact":true,"role":role}),
        );
        marker(case, &format!("transfer-{role}-rebuilt.json")).await?;
        let after = linked(actor, &peers).await?;
        for (n, peer) in peers.iter().enumerate() {
            check!(
                (link(&after, *peer)? != link(&before, *peer)?) == (role == "native" && n == 0),
                "Only targeted transfer pair changes native links"
            );
        }
        check!(
            after.recorder.phase == Phase::Finished && after.recorder.recording_id == Some(id),
            "Finished guest take cannot implicitly rearm"
        );
        check!(
            originals(&source)? == original_bytes,
            "Native bytes survive each transfer rebuild"
        );
        identity(actor, &initial, case)?;
        write(
            case,
            &format!("native-transfer-{role}-verified.json"),
            &json!({"links":after.links,"nativeOriginalBytesExact":true,"sameFinishedTake":true}),
        );
        before = after;
        partials.push(partial);
    }

    let transfer = marker(case, "transfer-finished.json").await?;
    check!(
        transfer["participants"]
            .as_array()
            .is_some_and(|a| a.len() == 3
                && a.iter().all(|v| v["finalAck"] == 1
                    && v["receivedBytesMatch"] == true
                    && v["reusedFiles"].as_u64().is_some_and(|n| n > 0))),
        "Three resumed transfers and final ACKs"
    );
    let persisted = receipt(&source, id, own, peers[0]).await?;
    check!(
        originals(&source)? == original_bytes,
        "Native Originals retained after actual persisted target receipt"
    );
    actor.send(Command::Disconnect).await;
    actor.closed().await;
    Ok(
        json!({"recordingId":id,"participantId":own,"webRoleParticipants":ids,"readyParticipants":ready.participants,
        "actualFourParticipantWebHost":true,"recordingRebuildPreservedTake":true,"partial":{"participants":partials,"serialWebReceive":true},"transfer":transfer,
        "nativePersistedTargetReceipt":persisted,"nativeOriginalBytesRetainedAfterAllAck":true,"nativeIdentityAndExclusiveLeaseRetained":true,
        "normalOriginalReadinessAndWebHostPrepareStartStop":true,"realDevicesDesktopSpeakerExternalPeers":false,
        "scope":"Bounded synthetic loopback Web host; native incoming Web color, physical/UHD/WAN/TURN/sustained-load acceptance still separate"}),
    )
}

#[test]
#[ignore = "Explicit four-member production Web-host Original/transfer/export runner; generated sources, own guarded HWND and loopback only."]
fn normal_web_host_four_member_originals_rebuild_transfer_export() {
    let root = PathBuf::from(std::env::var_os("LOCALTAKE_WEB_HOST_MESH_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("mesh-web-host-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let case = root.join("four-members");
    fs::create_dir(&case).unwrap();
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
            let mut actor = Actor::spawn(&case.join("native"), selection.clone(), true);
            let result = exercise(&mut actor, &case).await;
            actor.send(Command::Disconnect).await;
            actor.closed().await;
            assert!(!selected.busy());
            actor.shutdown().await;
            let mut proof = result.unwrap();
            let id: Uuid = serde_json::from_value(proof["recordingId"].clone()).unwrap();
            let own: Uuid = serde_json::from_value(proof["participantId"].clone()).unwrap();
            let archive = Archive::open(case.join("native/original")).unwrap();
            let report = archive.scan(id, own).unwrap();
            assert!(report.complete && report.coverage_verified && report.issues.is_empty());
            assert_eq!(report.tracks.len(), 3);
            for kind in [TrackKind::Audio, TrackKind::Video, TrackKind::Screen] {
                assert!(report.tracks.iter().any(|t| t.kind == kind));
            }
            drop(archive);
            selection.lock().unwrap().clear().unwrap();
            drop((selected, selection));
            target.close();
            proof["nativeReport"] = serde_json::to_value(report).unwrap();
            proof["actualActorMediaAndTargetJoinedBeforeProof"] = json!(true);
            proof["archiveReopenedOnlyAfterActorShutdown"] = json!(true);
            write(&case, "proof.json", &proof);
        });
}
