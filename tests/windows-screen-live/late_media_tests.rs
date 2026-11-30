//! Private Core-adapter consent, actual normal media owners and Web decoders.
//! The normal UI still fixes camera/audio selection before joining a room.
use super::*;

#[derive(Default)]
struct Count {
    factories: AtomicUsize,
    entered: AtomicUsize,
    returned: AtomicUsize,
    originals: AtomicUsize,
}
impl Count {
    fn value(&self) -> Value {
        json!({"liveFactories":self.factories.load(Ordering::Acquire),
            "ownerEntered":self.entered.load(Ordering::Acquire),
            "ownerReturned":self.returned.load(Ordering::Acquire),
            "originalFactories":self.originals.load(Ordering::Acquire)})
    }
    fn empty(&self) -> bool {
        self.factories.load(Ordering::Acquire) == 0
            && self.entered.load(Ordering::Acquire) == 0
            && self.originals.load(Ordering::Acquire) == 0
    }
    fn joined(&self) -> bool {
        self.entered.load(Ordering::Acquire) > 0
            && self.entered.load(Ordering::Acquire) == self.returned.load(Ordering::Acquire)
            && self.originals.load(Ordering::Acquire) == 0
    }
}
struct Returned(Arc<Count>);
impl Drop for Returned {
    fn drop(&mut self) {
        self.0.returned.fetch_add(1, Ordering::AcqRel);
    }
}
fn choices() -> (Selection, Arc<Count>, Arc<Count>) {
    let selection = synthetic_choices();
    let camera_count = Arc::new(Count::default());
    let audio_count = Arc::new(Count::default());
    {
        let mut choices = selection.lock().unwrap();
        choices.choose_live(false).unwrap();
        choices.choose_audio(false).unwrap();
        for entry in &mut choices.entries {
            match &mut entry.spec {
                Spec::Video {
                    source,
                    live_source,
                    ..
                } => {
                    let original = source.clone();
                    let count = camera_count.clone();
                    *source = Arc::new(move |plan, settings, input| {
                        count.originals.fetch_add(1, Ordering::AcqRel);
                        original(plan, settings, input)
                    });
                    let count = camera_count.clone();
                    *live_source = Some(Arc::new(move |origin| {
                        count.factories.fetch_add(1, Ordering::AcqRel);
                        let count = count.clone();
                        video_source::Source::spawn_live(
                            origin,
                            camera_settings(Quality::P720),
                            move |control| {
                                count.entered.fetch_add(1, Ordering::AcqRel);
                                let _returned = Returned(count);
                                camera(control)
                            },
                        )
                    }));
                }
                Spec::Audio {
                    source,
                    live_source,
                    ..
                } => {
                    let original = source.clone();
                    let count = audio_count.clone();
                    *source = Arc::new(move |plan| {
                        count.originals.fetch_add(1, Ordering::AcqRel);
                        original(plan)
                    });
                    let count = audio_count.clone();
                    *live_source = Some(Arc::new(move |origin| {
                        count.factories.fetch_add(1, Ordering::AcqRel);
                        let count = count.clone();
                        audio_source::Source::spawn_live(origin, move |control| {
                            count.entered.fetch_add(1, Ordering::AcqRel);
                            let _returned = Returned(count);
                            microphone(control)
                        })
                    }));
                }
                _ => {}
            }
        }
    }
    (selection, camera_count, audio_count)
}
fn locked(path: &Path) -> bool {
    matches!(
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .unwrap()
            .try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    )
}
fn profile_files(root: &Path) -> Checked<Vec<(PathBuf, Vec<u8>)>> {
    fn walk(
        root: &Path,
        path: &Path,
        out: &mut Vec<(PathBuf, Vec<u8>)>,
        total: &mut u64,
    ) -> Checked<()> {
        for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            check!(
                !metadata.is_symlink(),
                "Own profile must not contain symlinks"
            );
            if metadata.is_dir() {
                walk(root, &path, out, total)?;
            } else if path.extension().is_none_or(|e| e != "lock") {
                check!(
                    metadata.is_file() && metadata.len() <= 262144,
                    "Bounded own profile file"
                );
                *total += metadata.len();
                check!(
                    *total <= 2 * 1024 * 1024 && out.len() < 100,
                    "Bounded own profile"
                );
                out.push((
                    path.strip_prefix(root).unwrap().into(),
                    fs::read(&path).map_err(|e| e.to_string())?,
                ));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out, &mut 0)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    check!(!out.is_empty(), "Persisted own profile");
    Ok(out)
}
fn same(
    host: &Actor,
    before: &Snapshot,
    profile: &[(PathBuf, Vec<u8>)],
    root: &Path,
) -> Checked<()> {
    let now = host.state.borrow();
    let active = now.active.as_ref().ok_or("Active room missing")?;
    let initial = before.active.as_ref().ok_or("Initial room missing")?;
    check!(
        now.connected
            && now.session_open
            && now.participant_id == before.participant_id
            && active.key == initial.key
            && active.room_id == initial.room_id,
        "Joined room and participant identity preserved"
    );
    check!(
        now.recorder.recording_id.is_none()
            && now.archive.available
            && now.archive.entries.is_empty(),
        "No implicit original take or archive entry"
    );
    check!(
        host.selection.lock().unwrap().locked(),
        "Selection remains held by same room"
    );
    check!(
        profile_files(&root.join("profile"))? == profile,
        "Profile/identity bytes preserved"
    );
    check!(
        locked(&root.join("locks").join(format!(
            "{}-{}.lock",
            active.key,
            now.participant_id.unwrap()
        ))),
        "Identity remains exclusively leased"
    );
    Ok(())
}
async fn exercise(
    host: &mut Actor,
    case: &Path,
    endpoint: &str,
    native_offerer: bool,
    camera_count: &Count,
    audio_count: &Count,
) -> Checked<Value> {
    state(host, "archive", |s| s.archive.available && !s.busy).await?;
    host.send(Command::Create {
        server: endpoint.into(),
        name: "Own late media native adapter".into(),
        room_name: "Explicit late Core camera/audio consent".into(),
    })
    .await;
    let initial = state(host, "late media room", |s| {
        s.connected && s.clock.synchronized && !s.invite_link.is_empty()
    })
    .await?;
    let own = initial.participant_id.ok_or("Native participant")?;
    let profile = profile_files(&case.join("native/profile"))?;
    write(
        case,
        "invite.json",
        &json!({"inviteLink":initial.invite_link,"nativeId":own,
        "nativeOfferer":native_offerer}),
    );
    let web = marker(case, "web-screen-ready.json").await?;
    let peer: Uuid =
        serde_json::from_value(web["participantId"].clone()).map_err(|e| e.to_string())?;
    check!(
        (own < peer) == native_offerer,
        "Both deterministic SDP roles"
    );
    let screen = state(host, "Screen without camera/audio", |s| {
        s.links.len() == 1
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
            && !s.live_camera.allowed
            && !s.live_audio.allowed
    })
    .await?;
    check!(
        camera_count.empty() && audio_count.empty(),
        "No camera/microphone owner before consent"
    );
    same(host, &initial, &profile, &case.join("native"))?;
    write(
        case,
        "late-screen-ready.json",
        &json!({"link":screen.links[0].link_id,
        "camera":camera_count.value(),"audio":audio_count.value()}),
    );
    marker(case, "web-screen-only.json").await?;
    check!(
        camera_count.empty() && audio_count.empty(),
        "No implicit capture during Web observation"
    );
    let (camera, audio) = {
        let c = host.selection.lock().unwrap();
        // Deliberate adapter-level opt-in. Do not alter the normal UI's locked
        // requested bits or claim that UI supports changing them in a room.
        check!(
            !c.live_requested() && !c.audio_requested(),
            "Normal choice policy preserved"
        );
        (
            c.active_live.clone().ok_or("Bound camera handle")?,
            c.active_audio.clone().ok_or("Bound audio handle")?,
        )
    };
    camera.set_enabled(true);
    let camera_ready = state(host, "late camera automatic RTC", |s| {
        s.links.len() == 1
            && s.links[0].link_id != screen.links[0].link_id
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
            && s.live_camera.active
            && !s.live_audio.allowed
    })
    .await?;
    check!(
        camera_count.entered.load(Ordering::Acquire) > 0 && audio_count.empty(),
        "Only explicitly consented camera owner starts"
    );
    same(host, &initial, &profile, &case.join("native"))?;
    write(
        case,
        "late-camera-ready.json",
        &json!({"link":camera_ready.links[0].link_id,
        "camera":camera_count.value(),"audio":audio_count.value()}),
    );
    marker(case, "web-camera-only.json").await?;
    check!(
        audio_count.empty(),
        "No microphone before separate audio consent"
    );
    audio.set_enabled(true);
    let audio_ready = state(host, "late audio automatic RTC", |s| {
        s.links.len() == 1
            && s.links[0].link_id != camera_ready.links[0].link_id
            && s.links[0].control_open
            && s.links[0].files_open
            && s.live_screen.active
            && s.live_camera.active
            && s.live_audio.active
    })
    .await?;
    same(host, &initial, &profile, &case.join("native"))?;
    write(
        case,
        "late-audio-ready.json",
        &json!({"link":audio_ready.links[0].link_id,
        "camera":camera_count.value(),"audio":audio_count.value()}),
    );
    marker(case, "web-late-all.json").await?;
    camera.set_enabled(false);
    audio.set_enabled(false);
    state(host, "pause camera/audio leaves Screen", |s| {
        !s.live_camera.enabled
            && !s.live_camera.active
            && !s.live_audio.enabled
            && !s.live_audio.active
            && s.live_screen.active
    })
    .await?;
    tokio::time::timeout(Duration::from_secs(10), async {
        while !camera_count.joined() || !audio_count.joined() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .map_err(|_| "Actual synthetic owner return deadline")?;
    same(host, &initial, &profile, &case.join("native"))?;
    write(
        case,
        "late-pause-ready.json",
        &json!({"link":host.state.borrow().links[0].link_id,
        "camera":camera_count.value(),"audio":audio_count.value()}),
    );
    marker(case, "web-late-paused.json").await?;
    camera.set_enabled(true);
    audio.set_enabled(true);
    let resumed = state(host, "camera/audio resume without new capability", |s| {
        s.live_camera.active
            && s.live_audio.active
            && s.live_screen.active
            && s.links.len() == 1
            && s.links[0].control_open
            && s.links[0].files_open
    })
    .await?;
    check!(
        resumed.links[0].link_id == audio_ready.links[0].link_id,
        "Pause/resume retains actual RTC link"
    );
    same(host, &initial, &profile, &case.join("native"))?;
    write(
        case,
        "late-resume-ready.json",
        &json!({"link":resumed.links[0].link_id,
        "camera":camera_count.value(),"audio":audio_count.value()}),
    );
    let web = marker(case, "web-finished.json").await?;
    same(host, &initial, &profile, &case.join("native"))?;
    Ok(
        json!({"nativeOfferer":native_offerer,"nativeParticipantId":own,"webParticipantId":peer,
        "screenLink":screen.links[0].link_id,"cameraLink":camera_ready.links[0].link_id,
        "audioLink":audio_ready.links[0].link_id,"resumeLink":resumed.links[0].link_id,
        "sameJoinedRoomProfileAndIdentityLease":true,"noImplicitOriginal":true,
        "privateCoreAdapterOptInNormalUiPolicyUnchanged":true,"web":web}),
    )
}

#[test]
#[ignore = "Explicit existing Web/native harness; private Core opt-in, own window, synthetic camera/microphone, no physical sensors."]
fn late_native_camera_audio_consent_decodes_both_sdp_roles() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_INTEROP_ROOT").expect("fresh root"));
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
                let mut target = screen_source::fixture::Fixture::create();
                let selected = target.selected.as_ref().unwrap().clone();
                assert_eq!(target.pid, std::process::id());
                let (selection, camera_count, audio_count) = choices();
                {
                    let mut c = selection.lock().unwrap();
                    c.set_screen(Some(
                        screen_source::Screen::guarded_sdr(selected.clone()).unwrap(),
                    ))
                    .unwrap();
                    c.choose_screen_live(true).unwrap();
                }
                let mut host = Actor::spawn(&case.join("native"), selection.clone(), true);
                let result = exercise(
                    &mut host,
                    &case,
                    &endpoint,
                    native_offerer,
                    &camera_count,
                    &audio_count,
                )
                .await;
                host.send(Command::Disconnect).await;
                host.closed().await;
                assert!(!selected.busy());
                host.shutdown().await;
                let mut proof = result.unwrap();
                assert!(camera_count.joined() && audio_count.joined());
                proof["cameraOwners"] = camera_count.value();
                proof["audioOwners"] = audio_count.value();
                let archive = Archive::open(case.join("native/original")).unwrap();
                drop(archive);
                selection.lock().unwrap().clear().unwrap();
                drop((selected, selection));
                target.close();
                proof["actualSessionAndMediaOwnersEndedBeforeSelectionRelease"] = json!(true);
                proof["archiveReopenedAfterActorShutdown"] = json!(true);
                proof["ownTargetAndCreationQueueThreadJoined"] = json!(true);
                write(&case, "proof.json", &proof);
            }
        });
}
