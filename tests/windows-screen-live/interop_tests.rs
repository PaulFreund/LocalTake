//! Actual normal native media owners against the production Web mesh.
//! The explicit Node runner supplies only its own browser/coordinator/window.
use super::*;
use localtake_native_core::incoming_video::Row;

type Checked<T> = Result<T, String>;
macro_rules! check {
    ($condition:expr, $label:expr) => {
        if !$condition {
            return Err($label.into());
        }
    };
}
fn write(root: &Path, name: &str, value: &Value) {
    screen_source::fixture::write(root, name, &serde_json::to_vec_pretty(value).unwrap());
}
async fn marker(root: &Path, name: &str) -> Checked<Value> {
    let until = Instant::now() + Duration::from_secs(70);
    loop {
        if root.parent().unwrap().join("abort.txt").exists() {
            return Err("Owned Web runner aborted".into());
        }
        if let Ok(bytes) = fs::read(root.join(name)) {
            if let Ok(value) = serde_json::from_slice(&bytes) {
                return Ok(value);
            }
        }
        check!(
            Instant::now() < until,
            format!("Web marker deadline: {name}")
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
async fn state(host: &mut Actor, label: &str, p: impl Fn(&Snapshot) -> bool) -> Checked<Snapshot> {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let s = host.state.borrow_and_update().clone();
            if p(&s) {
                return Ok(s);
            }
            if host.state.changed().await.is_err() {
                return Err("Native actor ended".into());
            }
        }
    })
    .await
    .map_err(|_| {
        format!(
            "{label}: {}",
            serde_json::to_string(&*host.state.borrow()).unwrap()
        )
    })?
}
async fn pictures(host: &Actor, peer: Uuid, portrait: bool, both: bool) -> Checked<Value> {
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        let camera = host.camera.state().ok_or("Camera owner missing")?;
        let screen = host.screen.state().ok_or("Screen owner missing")?;
        if let Some(s) = screen
            .rows
            .iter()
            .find(|r| r.peer == peer && r.frame.is_some())
        {
            let f = s.frame.as_ref().unwrap();
            check!(s.error.is_empty(), format!("Screen decoder: {}", s.error));
            let timing = f.timing.filter(|t| t.fresh(Instant::now()));
            let c = camera
                .rows
                .iter()
                .find(|r| r.peer == peer && r.frame.is_some());
            if (f.width < f.height) == portrait
                && timing.is_some()
                && (!both || (c.is_some() && host.audio_samples.load(Ordering::Acquire) > 960))
            {
                check!(f.width <= 1920 && f.height <= 1080, "Screen display bounds");
                if let Some(c) = c {
                    check!(
                        c.error.is_empty() && c.stream != s.stream,
                        "Distinct camera/screen roles"
                    );
                }
                return Ok(
                    json!({"screenStream":s.stream,"cameraStream":c.map(|r|r.stream),
                    "width":f.width,"height":f.height,"monochrome":f.monochrome,
                    "rtpTimestamp":timing.unwrap().timestamp,"senderClock":timing.unwrap().sender_time.is_some(),
                    "cameraRows":camera.rows.len(),"screenRows":screen.rows.len(),
                    "nonSilentSamplesToSilentOutput":host.audio_samples.load(Ordering::Acquire)}),
                );
            }
        }
        if Instant::now() >= until {
            let describe = |rows: &[Row]| {
                rows.iter()
                    .map(|row| {
                        let frame = row.frame.as_ref().map(|frame| {
                            let age_ms = frame
                                .timing
                                .map(|timing| timing.received.elapsed().as_millis());
                            (frame.width, frame.height, age_ms)
                        });
                        (row.error.clone(), frame)
                    })
                    .collect::<Vec<_>>()
            };
            return Err(format!(
                "Decoded Web screen deadline: (error, frame width/height/age ms) camera={:?}; screen={:?}; non-silent audio samples={}",
                describe(&camera.rows),
                describe(&screen.rows),
                host.audio_samples.load(Ordering::Acquire),
            ));
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
async fn mixed(
    host: &mut Actor,
    root: &Path,
    endpoint: &str,
    native_offerer: bool,
) -> Checked<Value> {
    state(host, "archive", |s| s.archive.available && !s.busy).await?;
    host.send(Command::Create {
        server: endpoint.into(),
        name: "Own native Screen interop".into(),
        room_name: "Synthetic Web/native Screen".into(),
    })
    .await;
    let h = state(host, "native host", |s| {
        s.connected && s.clock.synchronized && !s.invite_link.is_empty()
    })
    .await?;
    let self_id = h.participant_id.ok_or("Native participant missing")?;
    write(
        root,
        "invite.json",
        &json!({"inviteLink":h.invite_link,"nativeId":self_id,"nativeOfferer":native_offerer}),
    );
    let web = marker(root, "web-screen-ready.json").await?;
    let peer: Uuid =
        serde_json::from_value(web["participantId"].clone()).map_err(|e| e.to_string())?;
    check!(
        (self_id < peer) == native_offerer,
        "Both deterministic SDP roles"
    );
    let linked = state(host, "mixed reliable links", |s| {
        s.connected
            && s.links.len() == 1
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
            && s.live_camera.active
            && s.live_audio.active
    })
    .await?;
    let initial_link = linked.links[0].link_id;
    host.enable_receive();
    let first = pictures(host, peer, false, false).await?;
    check!(
        first["cameraRows"] == 0,
        "Screen arrives before Web camera exists"
    );
    write(root, "screen-first.json", &first);
    marker(root, "web-all-ready.json").await?;
    let initial = pictures(host, peer, false, true).await?;
    host.screen.toggle();
    check!(
        !host.screen.state().ok_or("Screen owner")?.enabled
            && host.camera.state().ok_or("Camera owner")?.enabled
            && host.audio.state().ok_or("Audio owner")?.enabled,
        "Independent Screen receive pause"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    check!(
        host.screen
            .state()
            .ok_or("Screen owner")?
            .rows
            .iter()
            .all(|r| r.frame.is_none()),
        "Paused Screen output cleared"
    );
    host.screen.toggle();
    let resumed = pictures(host, peer, false, true).await?;
    write(root, "native-receive-pause.json", &resumed);
    marker(root, "web-portrait-ready.json").await?;
    let portrait = pictures(host, peer, true, true).await?;
    write(root, "portrait.json", &portrait);
    marker(root, "web-rebuilt.json").await?;
    let rebuilt = state(host, "new actual Mesh generation", |s| {
        s.links.len() == 1
            && s.links[0].link_id != initial_link
            && s.links[0].control_open
            && s.links[0].files_open
    })
    .await?;
    let reconnected = pictures(host, peer, true, true).await?;
    check!(
        reconnected["screenStream"] != initial["screenStream"],
        "Retired Screen stream replaced"
    );
    check!(
        reconnected["cameraStream"] != initial["cameraStream"],
        "Retired camera stream replaced"
    );
    write(root, "reconnected.json", &reconnected);
    let web_result = marker(root, "web-finished.json").await?;
    Ok(
        json!({"nativeOfferer":native_offerer,"nativeParticipantId":self_id,"webParticipantId":peer,
        "firstScreenBeforeCamera":first,"initial":initial,"receiveResume":resumed,
        "portraitReplacement":portrait,"reconnected":reconnected,"web":web_result,
        "initialLink":initial_link,"replacementLink":rebuilt.links[0].link_id,
        "normalRunWithMediaAndRecorderConsent":true,"noOriginalRecordingThisCase":true,
        "actualGuardedOwnWindowScreenNativeEncoderAndSoftwareReceivers":true,
        "physicalAudioOutputOrScanoutOrCalibration":false}),
    )
}

#[test]
#[ignore = "Explicit production Web/native mixed Screen runner; own window, generated canvases/audio and loopback coordinator only."]
fn normal_native_and_web_screen_peers_both_sdp_roles() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_INTEROP_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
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
                let result = mixed(&mut host, &case, &endpoint, native_offerer).await;
                // Even a failed Web assertion/timeout first retires normal media
                // owners; the dispatcher/own target never outruns its Selected.
                host.send(Command::Disconnect).await;
                host.closed().await;
                assert!(!selected.busy());
                host.shutdown().await;
                let archive = Archive::open(case.join("native/original")).unwrap();
                drop(archive);
                selection.lock().unwrap().clear().unwrap();
                drop((selected, selection));
                target.close();
                let mut proof = result.unwrap();
                proof["actualSessionAndMediaOwnersEndedBeforeSelectionRelease"] = json!(true);
                proof["archiveReopenedAfterActorShutdown"] = json!(true);
                proof["ownTargetAndCreationQueueThreadJoined"] = json!(true);
                write(&case, "proof.json", &proof);
            }
        });
}

#[path = "original_tests.rs"]
mod original_tests;

#[path = "late_media_tests.rs"]
mod late_media_tests;
#[path = "android_live_only_tests.rs"]
mod android_live_only_tests;

#[path = "mesh_roles_tests.rs"]
mod mesh_roles_tests;
