//! Actual four-member mesh: one normal native actor and three Web role owners.
//! Only generated camera/audio, an owned guarded HWND and isolated loopback.
use super::*;

fn profile_files(root: &Path) -> Checked<Vec<(PathBuf, Vec<u8>)>> {
    fn walk(
        root: &Path,
        current: &Path,
        out: &mut Vec<(PathBuf, Vec<u8>)>,
        total: &mut u64,
    ) -> Checked<()> {
        for entry in fs::read_dir(current).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let m = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            check!(!m.is_symlink(), "Own identity cannot contain symlinks");
            if m.is_dir() {
                walk(root, &path, out, total)?;
            } else if path.extension().is_none_or(|e| e != "lock") {
                *total += m.len();
                check!(
                    m.is_file() && *total <= 2 * 1024 * 1024 && out.len() < 100,
                    "Bounded saved identity"
                );
                out.push((
                    path.strip_prefix(root).unwrap().into(),
                    fs::read(path).map_err(|e| e.to_string())?,
                ));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(root, root, &mut files, &mut 0)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    check!(!files.is_empty(), "Saved identity exists");
    Ok(files)
}

async fn links(host: &mut Actor, expected: &[Uuid]) -> Checked<Snapshot> {
    state(host, "Exact reliable mesh membership", |s| {
        s.connected
            && s.clock.synchronized
            && s.links.len() == expected.len()
            && expected.iter().all(|id| {
                s.links.iter().any(|l| {
                    l.peer_id == *id && l.control_open && l.files_open && l.link_id.is_some()
                })
            })
            && s.participants.iter().filter(|p| p.connected).count() == expected.len() + 1
            && s.live_camera.active
            && s.live_audio.active
            && s.live_screen.active
    })
    .await
}
fn link(s: &Snapshot, peer: Uuid) -> Checked<Uuid> {
    s.links
        .iter()
        .find(|l| l.peer_id == peer)
        .and_then(|l| l.link_id)
        .ok_or_else(|| "Expected native reliable link missing".into())
}
fn same_room(
    host: &Actor,
    initial: &Snapshot,
    profile: &[(PathBuf, Vec<u8>)],
    root: &Path,
) -> Checked<()> {
    let now = host.state.borrow();
    let before = initial.active.as_ref().ok_or("Initial identity missing")?;
    let active = now.active.as_ref().ok_or("Current identity missing")?;
    check!(
        now.session_open
            && now.connected
            && now.participant_id == initial.participant_id
            && active.room_id == before.room_id
            && active.key == before.key,
        "Native room/participant identity retained"
    );
    check!(
        host.selection.lock().unwrap().locked(),
        "Native media selection remains leased"
    );
    check!(
        now.recorder.recording_id.is_none() && now.archive.entries.is_empty(),
        "Live mesh cannot implicitly record Originals"
    );
    check!(
        profile_files(&root.join("profile"))? == profile,
        "Saved identity bytes preserved"
    );
    check!(
        matches!(
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(root.join("locks").join(format!(
                    "{}-{}.lock",
                    active.key,
                    now.participant_id.unwrap()
                )))
                .map_err(|e| e.to_string())?
                .try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ),
        "Native participant lease remains exclusive"
    );
    Ok(())
}
async fn roles(
    host: &Actor,
    camera_peer: Option<Uuid>,
    audio_peer: Uuid,
    screen_peer: Option<Uuid>,
) -> Checked<Value> {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let camera = host
            .camera
            .state()
            .ok_or("Camera reception owner missing")?;
        let screen = host
            .screen
            .state()
            .ok_or("Screen reception owner missing")?;
        let audio = host.audio.state().ok_or("Audio reception owner missing")?;
        let video = |rows: &[localtake_native_core::incoming_video::Row],
                     peer: Option<Uuid>,
                     expected: [u8; 3]|
         -> Option<Value> {
            let peer = peer?;
            let row = rows.iter().find(|r| r.peer == peer && r.error.is_empty())?;
            let frame = row.frame.as_ref()?;
            let timing = frame
                .timing
                .filter(|t| t.fresh(Instant::now()) && t.sender_time.is_some())?;
            if !frame.valid(Instant::now()) {
                return None;
            }
            let index = ((frame.height / 4 * frame.width + frame.width / 4) * 3) as usize;
            let pixel = frame.rgb.get(index..index + 3)?;
            // The normal decoder deliberately publishes diagnostic luma if
            // Web H264 supplies no confirmed output color metadata. Observe
            // that contract explicitly; never invent a color profile here.
            let matches = if frame.monochrome {
                pixel[0] == pixel[1] && pixel[1] == pixel[2] && (70..=130).contains(&pixel[0])
            } else {
                pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) < 40)
            };
            if !matches {
                return None;
            }
            Some(
                json!({"peer":peer,"stream":row.stream,"width":frame.width,"height":frame.height,
                "rgb":pixel,"monochromeDiagnostic":frame.monochrome,"colorConfirmed":!frame.monochrome,
                "rtpTimestamp":timing.timestamp,"freshSenderClock":true}),
            )
        };
        let c = video(&camera.rows, camera_peer, [187, 51, 119]);
        let s = video(&screen.rows, screen_peer, [34, 153, 68]);
        let written = audio.written.iter().find(|w| {
            w.span.peer == audio_peer
                && w.span.frames > 0
                && Instant::now().saturating_duration_since(w.accepted) < Duration::from_millis(500)
        });
        if camera_peer.is_none_or(|_| c.is_some())
            && screen_peer.is_none_or(|_| s.is_some())
            && written.is_some()
            && host.audio_samples.load(Ordering::Acquire) > 960
        {
            check!(
                camera
                    .rows
                    .iter()
                    .filter(|r| r.frame.is_some())
                    .all(|r| Some(r.peer) == camera_peer),
                "Only camera participant may publish a decoded camera"
            );
            check!(
                screen
                    .rows
                    .iter()
                    .filter(|r| r.frame.is_some())
                    .all(|r| Some(r.peer) == screen_peer),
                "Only screen participant may publish a decoded screen"
            );
            check!(
                audio.written.iter().all(|w| w.span.peer == audio_peer),
                "Only audio participant reaches native output"
            );
            check!(
                audio.error.is_empty(),
                format!("Native audio decode/output: {}", audio.error)
            );
            return Ok(json!({"camera":c,"screen":s,"audioPeer":audio_peer,
                "audioStream":written.unwrap().span.stream,"nonSilentSamplesToSilentOutput":host.audio_samples.load(Ordering::Acquire),
                "cameraRows":camera.rows.len(),"screenRows":screen.rows.len(),"noCrossRoleFrames":true}));
        }
        check!(
            Instant::now() < end,
            format!(
                "Native role decode deadline: camera={};screen={};cameraRows={:?};screenRows={:?};audio={audio:?}",
                serde_json::to_string(&c).unwrap(),
                serde_json::to_string(&s).unwrap(),
                camera.rows.iter().map(|r|json!({"peer":r.peer,"error":r.error,"frame":r.frame.as_ref().map(|f|json!({"width":f.width,"height":f.height,"monochrome":f.monochrome,"rgb":f.rgb.get(0..3),"timing":format!("{:?}",f.timing)}))})).collect::<Vec<_>>(),
                screen.rows.iter().map(|r|json!({"peer":r.peer,"error":r.error,"frame":r.frame.as_ref().map(|f|json!({"width":f.width,"height":f.height,"monochrome":f.monochrome,"rgb":f.rgb.get(0..3),"timing":format!("{:?}",f.timing)}))})).collect::<Vec<_>>()
            )
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
fn peers(value: &Value) -> Checked<(Uuid, Uuid, Uuid)> {
    let read = |k: &str| serde_json::from_value(value[k].clone()).map_err(|e| format!("{k}: {e}"));
    Ok((read("camera")?, read("audio")?, read("screen")?))
}
async fn exercise(host: &mut Actor, root: &Path, endpoint: &str) -> Checked<Value> {
    state(host, "Archive idle", |s| s.archive.available && !s.busy).await?;
    host.send(Command::Create {
        server: endpoint.into(),
        name: "Own native mesh participant".into(),
        room_name: "Synthetic four-participant role mesh".into(),
    })
    .await;
    let initial = state(host, "Native host identity", |s| {
        s.connected && s.clock.synchronized && !s.invite_link.is_empty()
    })
    .await?;
    let own = initial.participant_id.ok_or("Native participant missing")?;
    let profile = profile_files(&root.join("native/profile"))?;
    host.enable_receive();
    write(
        root,
        "invite.json",
        &json!({"inviteLink":initial.invite_link,"nativeId":own}),
    );
    let (camera, audio, screen) = peers(&marker(root, "web-three-ready.json").await?)?;
    check!(
        camera < own && own < audio && own < screen,
        "Native both SDP roles in same actual mesh"
    );
    let three = links(host, &[camera, audio]).await?;
    let three_media = roles(host, Some(camera), audio, None).await?;
    same_room(host, &initial, &profile, &root.join("native"))?;
    write(
        root,
        "native-three.json",
        &json!({"links":three.links,"media":three_media}),
    );
    marker(root, "web-four-ready.json").await?;
    let four = links(host, &[camera, audio, screen]).await?;
    check!(
        link(&four, camera)? == link(&three, camera)?
            && link(&four, audio)? == link(&three, audio)?,
        "Fourth participant preserves existing native links"
    );
    let four_media = roles(host, Some(camera), audio, Some(screen)).await?;
    same_room(host, &initial, &profile, &root.join("native"))?;
    write(
        root,
        "native-four.json",
        &json!({"links":four.links,"media":four_media}),
    );
    marker(root, "web-rebuilt.json").await?;
    let rebuilt = links(host, &[camera, audio, screen]).await?;
    check!(
        link(&rebuilt, screen)? != link(&four, screen)?
            && link(&rebuilt, camera)? == link(&four, camera)?
            && link(&rebuilt, audio)? == link(&four, audio)?,
        "Only failed native-screen reliable link rebuilds"
    );
    let rebuilt_media = roles(host, Some(camera), audio, Some(screen)).await?;
    check!(
        rebuilt_media["screen"]["stream"] != four_media["screen"]["stream"]
            && rebuilt_media["camera"]["stream"] == four_media["camera"]["stream"]
            && rebuilt_media["audioStream"] == four_media["audioStream"],
        "Role stream identities isolate failed peer"
    );
    write(
        root,
        "native-rebuilt.json",
        &json!({"links":rebuilt.links,"media":rebuilt_media}),
    );
    marker(root, "web-camera-left.json").await?;
    let left = links(host, &[audio, screen]).await?;
    let left_media = roles(host, None, audio, Some(screen)).await?;
    check!(
        link(&left, audio)? == link(&rebuilt, audio)?
            && link(&left, screen)? == link(&rebuilt, screen)?,
        "Camera participant loss preserves remaining links"
    );
    same_room(host, &initial, &profile, &root.join("native"))?;
    write(
        root,
        "native-camera-left.json",
        &json!({"links":left.links,"media":left_media}),
    );
    marker(root, "web-camera-rejoined.json").await?;
    let rejoined = links(host, &[camera, audio, screen]).await?;
    let rejoined_media = roles(host, Some(camera), audio, Some(screen)).await?;
    check!(
        link(&rejoined, camera)? != link(&four, camera)?
            && link(&rejoined, audio)? == link(&left, audio)?
            && link(&rejoined, screen)? == link(&left, screen)?,
        "Same camera identity rejoins on a fresh isolated link"
    );
    check!(
        rejoined_media["camera"]["stream"] != four_media["camera"]["stream"],
        "Rejoined camera stream is fresh"
    );
    same_room(host, &initial, &profile, &root.join("native"))?;
    write(
        root,
        "native-rejoined.json",
        &json!({"links":rejoined.links,"media":rejoined_media}),
    );
    let web = marker(root, "web-finished.json").await?;
    Ok(
        json!({"nativeParticipantId":own,"webRoleParticipants":{"camera":camera,"audio":audio,"screen":screen},
        "three":{"links":three.links,"media":three_media},"four":{"links":four.links,"media":four_media},
        "rebuilt":{"links":rebuilt.links,"media":rebuilt_media},"cameraLeft":{"links":left.links,"media":left_media},
        "cameraRejoined":{"links":rejoined.links,"media":rejoined_media},"web":web,
        "actualNativeAndThreeProductionWebPeers":true,"nativeBothSdpRoles":true,
        "identityBytesAndExclusiveLeasePreserved":true,"noImplicitOriginals":true,
        "scope":"Loopback generated low-resolution Live only; no four-party Original transfer/export, WAN/TURN, physical devices, UHD or sustained-load acceptance"}),
    )
}

#[test]
#[ignore = "Explicit four-member mixed mesh runner; generated role-specific media, own guarded window, fresh profiles and loopback only."]
fn normal_native_and_three_web_peers_isolate_roles_rebuild_and_rejoin() {
    let root = PathBuf::from(std::env::var_os("LOCALTAKE_MESH_ROLES_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("mesh-roles-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let root = root.join("four-members");
    fs::create_dir(&root).unwrap();
    let endpoint = std::env::var("LOCALTAKE_MESH_ROLES_ENDPOINT").unwrap();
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
            let mut host = Actor::spawn(&root.join("native"), selection.clone(), true);
            let result = exercise(&mut host, &root, &endpoint).await;
            host.send(Command::Disconnect).await;
            host.closed().await;
            assert!(!selected.busy());
            host.shutdown().await;
            let archive = Archive::open(root.join("native/original")).unwrap();
            drop(archive);
            selection.lock().unwrap().clear().unwrap();
            drop((selected, selection));
            target.close();
            let mut proof = result.unwrap();
            proof["actualSessionAndMediaOwnersEndedBeforeSelectionRelease"] = json!(true);
            proof["archiveReopenedAfterActorShutdown"] = json!(true);
            proof["ownTargetAndCreationQueueThreadJoined"] = json!(true);
            write(&root, "proof.json", &proof);
        });
}
