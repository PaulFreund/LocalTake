//! Late private Core-adapter consent during real mixed Original transfer.
//! Reuses the normal recorder, durable transfer/export flow and owner cleanup.
use super::*;

pub(super) fn initial_live(s: &Snapshot, late: bool) -> bool {
    if late {
        !s.live_camera.allowed
            && !s.live_camera.enabled
            && !s.live_camera.active
            && !s.live_audio.allowed
            && !s.live_audio.enabled
            && !s.live_audio.active
    } else {
        s.live_camera.active && s.live_audio.active
    }
}
fn unchanged(
    host: &Actor,
    initial: &Snapshot,
    case: &Path,
    id: Uuid,
    profile: &[(PathBuf, Vec<u8>)],
    before: &[(PathBuf, Vec<u8>)],
) -> Checked<()> {
    let now = host.state.borrow();
    let active = now.active.as_ref().ok_or("Active room missing")?;
    let previous = initial.active.as_ref().ok_or("Initial room missing")?;
    check!(
        now.connected
            && now.session_open
            && now.participant_id == initial.participant_id
            && active.key == previous.key
            && active.room_id == previous.room_id,
        "Same joined room and participant identity across media capability refresh"
    );
    check!(
        now.recorder.phase == Phase::Finished
            && now.recorder.recording_id == Some(id)
            && now
                .recorder
                .status
                .as_ref()
                .is_some_and(|s| s.state == SourceState::Saved),
        "Saved original is not rearmed by late live consent"
    );
    check!(
        host.selection.lock().unwrap().locked(),
        "Actual source selection remains leased"
    );
    check!(
        originals(&case.join("native/profile"))? == profile,
        "Identity/archive-choice bytes unchanged"
    );
    let own = now.participant_id.ok_or("Participant")?;
    check!(
        originals(
            &case
                .join("native/original/local")
                .join(id.to_string())
                .join(own.to_string())
        )? == before,
        "Exact native Original bytes unchanged across late consent"
    );
    let lease = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(
            case.join("native/locks")
                .join(format!("{}-{}.lock", active.key, own)),
        )
        .map_err(|e| e.to_string())?;
    check!(
        matches!(lease.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        "Identity lease remains exclusive"
    );
    Ok(())
}
pub(super) async fn request(
    host: &mut Actor,
    case: &Path,
    initial: &Snapshot,
    id: Uuid,
    before: &[(PathBuf, Vec<u8>)],
) -> Checked<Value> {
    let old = host.state.borrow().clone();
    check!(
        old.links.len() == 1 && old.links[0].control_open && old.links[0].files_open,
        "Actual partial-transfer channels open before late consent"
    );
    check!(
        initial_live(&old, true),
        "Camera/audio have never been offered in this room"
    );
    let profile = originals(&case.join("native/profile"))?;
    unchanged(host, initial, case, id, &profile, before)?;
    let (camera, audio) = {
        let choices = host.selection.lock().unwrap();
        check!(
            !choices.live_requested() && !choices.audio_requested(),
            "Normal UI's frozen pre-room consent policy unchanged"
        );
        (
            choices.active_live.clone().ok_or("Bound room camera")?,
            choices.active_audio.clone().ok_or("Bound room audio")?,
        )
    };
    // Explicit test adapter opt-in, after real durable partial progress. The
    // normal UI's requested bits and original producer are never changed here.
    camera.set_enabled(true);
    audio.set_enabled(true);
    write(
        case,
        "media-capability-requested.json",
        &json!({"previousLink":old.links[0].link_id,
        "recordingId":id,"nativeParticipantId":old.participant_id,
        "normalUiPolicyUnchanged":true,"privateCoreAdapterOptIn":true}),
    );
    let rebuilt = state(
        host,
        "automatic media refresh during actual partial Original transfer",
        |s| {
            s.links.len() == 1
                && s.links[0].link_id != old.links[0].link_id
                && s.links[0].control_open
                && s.links[0].files_open
                && s.live_camera.active
                && s.live_audio.active
                && s.live_screen.active
        },
    )
    .await?;
    unchanged(host, initial, case, id, &profile, before)?;
    write(
        case,
        "media-capability-ready.json",
        &json!({"previousLink":old.links[0].link_id,
        "link":rebuilt.links[0].link_id,"savedOriginalAndProfileBytesExact":true,
        "identityLeaseHeld":true,"sameFinishedTake":true}),
    );
    let web = marker(case, "media-capability-web-ready.json").await?;
    unchanged(host, initial, case, id, &profile, before)?;
    check!(
        web["link"] == json!(rebuilt.links[0].link_id),
        "Both actual peers agree on new RTC link"
    );
    Ok(
        json!({"previousLink":old.links[0].link_id,"link":rebuilt.links[0].link_id,
        "automaticRefreshWhilePartial":true,"sameFinishedTake":true,
        "originalAndIdentityBytesExact":true,"identityLeaseHeld":true,
        "noImplicitOriginalRearm":true,"privateCoreAdapterOptInNormalUiUnchanged":true,"web":web}),
    )
}

#[test]
#[ignore = "Explicit existing mixed Original transfer with late Core media consent; own synthetic sources/window and loopback only."]
fn normal_original_transfer_survives_late_media_consent_both_hosts() {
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
                    c.choose_live(false).unwrap();
                    c.choose_audio(false).unwrap();
                }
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
                    exercise_originals_mode(&mut actor, &case, &endpoint, native_host, false, true)
                        .await;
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
