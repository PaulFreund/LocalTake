//! Android Live-only through the real native actor/encoder/RTC to production Web.
//! SDK/Java are synthetic; no Android hardware or Android codec is claimed.
use super::*;
use crate::android_screen_frame::owner::ui_fixture::web_sdk as sdk;
use crate::android_screen_frame::{authority::Lease, owner::Owner, room::Channel};

async fn exercise(
    host: &mut Actor,
    root: &Path,
    endpoint: &str,
    native_offerer: bool,
    lease: &Lease,
    owner: &mut Option<Owner>,
    channel: &mut Option<Channel>,
    probe: &sdk::Probe,
) -> Checked<Value> {
    state(host, "archive", |s| s.archive.available && !s.busy).await?;
    host.send(Command::Create {
        server: endpoint.into(),
        name: "Generated Android screen".into(),
        room_name: "Own Android Live-only interop".into(),
    })
    .await;
    let joined = state(host, "created room", |s| {
        s.connected && s.clock.synchronized && !s.invite_link.is_empty()
    })
    .await?;
    let own = joined.participant_id.ok_or("native identity")?;
    let origin = lease.origin().ok_or("actual room origin")?;
    let live = Channel::spawn_live(owner.take().ok_or("SDK owner")?, origin, lease.revision())
        .map_err(|e| e.to_string())?;
    *channel = Some(live.clone());
    host.selection
        .lock()
        .unwrap()
        .select_android_screen(lease, &live)?;
    check!(
        !lease.admitted() && !live.original_allowed() && !live.ready(),
        "No fabricated Original admission"
    );
    check!(
        host.selection.lock().unwrap().specs().is_empty(),
        "No Screen Original layout slot"
    );
    write(
        root,
        "invite.json",
        &json!({"inviteLink":joined.invite_link,"nativeId":own,"nativeOfferer":native_offerer}),
    );
    let web = marker(root, "web-screen-ready.json").await?;
    let peer: Uuid =
        serde_json::from_value(web["participantId"].clone()).map_err(|e| e.to_string())?;
    check!((own < peer) == native_offerer, "Both actual SDP roles");
    let initial = state(host, "Android live published on actual RTC", |s| {
        s.links.len() == 1
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
    })
    .await?;
    check!(
        !initial.live_camera.active
            && !initial.live_audio.active
            && initial.recorder.phase == Phase::Unavailable
            && initial.recorder.recording_id.is_none(),
        "Only Screen Live, no capture/Original take"
    );
    let link = initial.links[0].link_id;
    let blue = marker(root, "web-blue.json").await?;
    host.selection
        .lock()
        .unwrap()
        .choose_android_screen_live(false)?;
    state(host, "publication revoked", |s| {
        !s.live_screen.enabled && !s.live_screen.active
    })
    .await?;
    write(
        root,
        "live-off.json",
        &json!({"explicitSourcePermissionRevoked":true,"link":link}),
    );
    let paused = marker(root, "web-live-off.json").await?;
    probe.color(1);
    host.selection
        .lock()
        .unwrap()
        .choose_android_screen_live(true)?;
    state(host, "fresh live epoch", |s| {
        s.live_screen.enabled && s.live_screen.active
    })
    .await?;
    write(
        root,
        "green-ready.json",
        &json!({"sameLease":true,"sameRoomOrigin":true,"noOriginalConsent":!lease.admitted()}),
    );
    let green = marker(root, "web-green.json").await?;
    check!(
        green["link"] == json!(link),
        "Explicit live resume keeps reliable link"
    );
    write(root, "rebuild-ready.json", &json!({"link":link}));
    let rebuilt = state(host, "actual RTC rebuilt", |s| {
        s.links.len() == 1
            && s.links[0].link_id != link
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
    })
    .await?;
    write(
        root,
        "reconnected.json",
        &json!({"link":rebuilt.links[0].link_id}),
    );
    let reconnected = marker(root, "web-rebuilt.json").await?;
    check!(
        reconnected["link"] == json!(rebuilt.links[0].link_id),
        "Both peers agree on new link"
    );
    check!(
        !lease.admitted() && host.selection.lock().unwrap().specs().is_empty(),
        "Reconnect cannot add Original admission"
    );
    check!(
        probe.claims.load(Ordering::Acquire) == 1,
        "One SDK owner across pause and reconnect"
    );
    marker(root, "web-finished.json").await?;
    Ok(
        json!({"nativeOfferer":native_offerer,"nativeParticipantId":own,"webParticipantId":peer,
        "blue":blue,"paused":paused,"green":green,"rebuilt":reconnected,
        "initialLink":link,"replacementLink":rebuilt.links[0].link_id,
        "liveOnlyOriginalAdmissionFalse":true,"originalSpecsEmpty":true,"noOriginalRecordingThisCase":true,
        "syntheticAndroidSdkAndJava":true,"actualReaderOwnerConversionEncoderCoreRtcWebDecoder":true,
        "actualWindowsEncoderNotAndroidHardwareCodec":true,"noPhysicalSensorsOrOutput":true}),
    )
}

#[test]
#[ignore = "Explicit isolated Android Live-only SDK to real Web decode; synthetic SDK/Java, actual Windows encoder/RTC, no physical devices."]
fn android_live_only_source_decodes_both_sdp_roles() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_INTEROP_ROOT").expect("own fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize("work").unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-interop-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let endpoint = std::env::var("LOCALTAKE_SCREEN_INTEROP_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for native_offerer in [true, false] {
                let case = root.join(if native_offerer {
                    "native-offer"
                } else {
                    "web-offer"
                });
                fs::create_dir(&case).unwrap();
                let probe = sdk::Probe::default();
                let mut owner = Some(probe.owner());
                let lease = Lease::pending(7);
                lease.attach(owner.as_ref().unwrap().stop_control());
                let selection: Selection = Default::default();
                {
                    let mut c = selection.lock().unwrap();
                    c.reserve_android_live(lease.clone()).unwrap();
                    c.choose_android_screen_live(true).unwrap();
                }
                let mut host = Actor::spawn(&case.join("native"), selection.clone(), true);
                let mut channel = None;
                let result = exercise(
                    &mut host,
                    &case,
                    &endpoint,
                    native_offerer,
                    &lease,
                    &mut owner,
                    &mut channel,
                    &probe,
                )
                .await;
                host.send(Command::Disconnect).await;
                if let Some(channel) = channel {
                    let _ = channel.close_room().await;
                    let done = channel.completion().expect("actual channel completion");
                    assert!(
                        done.actual_producer_thread_joined
                            && done.owner.unwrap().actual_owner_thread_joined
                    );
                } else if let Some(mut owner) = owner {
                    assert!(
                        tokio::task::spawn_blocking(move || owner.join())
                            .await
                            .unwrap()
                            .actual_owner_thread_joined
                    );
                }
                lease.native_joined();
                // Explicit synthetic Java edge, never an Android service observation.
                lease.service_released();
                host.closed().await;
                host.shutdown().await;
                assert!(lease.released());
                assert_eq!(probe.claims.load(Ordering::Acquire), 1);
                assert_eq!(probe.drops.load(Ordering::Acquire), 1);
                let mut proof = result.unwrap();
                proof["sdkClaims"] = json!(probe.claims.load(Ordering::Acquire));
                proof["sdkQualifiedStarts"] = json!(probe.starts.load(Ordering::Acquire));
                proof["sdkPauses"] = json!(probe.pauses.load(Ordering::Acquire));
                proof["actualSessionAndMediaOwnersEndedBeforeSelectionRelease"] = json!(true);
                selection.lock().unwrap().clear().unwrap();
                write(&case, "proof.json", &proof);
            }
        });
}
