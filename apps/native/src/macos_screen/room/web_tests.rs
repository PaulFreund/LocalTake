//! Explicit Windows-host/Web decoder proof of the private Mac Screen path.
//! Only the SDK/picker/pixels are synthetic; the OS encoder, Core, coordinator,
//! SDP/ICE/DTLS/SRTP, browser decoder, archive, identity leases and joins are real.
use super::*;
use serde_json::{Value, json};
#[path = "web_media_tests.rs"]
mod media;

const BLUE: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const RED: [u8; 4] = [0, 0, 255, 255];

fn write(root: &Path, name: &str, value: Value) {
    let bytes = serde_json::to_vec_pretty(&value).unwrap();
    assert!(bytes.len() < 256 * 1024);
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join(name))
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}
struct Service<'a> {
    root: &'a Path,
    main: &'a Main,
    platform: &'a FakePlatform,
    clock: &'a pump::Clock,
    emit: Option<(usize, [u8; 4])>,
    last: Instant,
}
impl Service<'_> {
    fn tick(&mut self) {
        assert!(
            !self.root.parent().unwrap().join("abort.txt").exists(),
            "owned Web runner aborted"
        );
        self.clock.step(Duration::from_millis(10));
        if let Some((index, pixel)) = self.emit {
            if self.last.elapsed() >= Duration::from_millis(34) {
                let p = self.platform.probe(index);
                if p.starts.load(Ordering::Acquire) > 0 && p.stops.load(Ordering::Acquire) == 0 {
                    let _ = p.emit(pixel, Color::Srgb);
                }
                self.last = Instant::now();
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    #[track_caller]
    fn until(&mut self, label: &str, mut ready: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(70);
        while !ready() {
            assert!(
                Instant::now() < end,
                "Web interop {label}; Main={:?}",
                self.main.observe().snapshot().view
            );
            self.tick();
        }
    }
    fn marker(&mut self, name: &str) -> Value {
        let mut value = None;
        self.until(name, || {
            value = fs::read(self.root.join(name))
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok());
            value.is_some()
        });
        value.unwrap()
    }
    fn linked(&mut self, room: &Connected) -> Uuid {
        self.until("actual reliable mesh", || {
            let s = room.state.borrow();
            s.connected && s.links.len() == 1 && s.links[0].control_open && s.links[0].files_open
        });
        room.state.borrow().links[0].link_id.unwrap()
    }
}
fn codec() -> Factory {
    let f = Factory::new(settings());
    f.real_windows();
    f
}
fn mixed(
    room: &Connected,
    main: &Main,
    p: &FakePlatform,
    clock: &pump::Clock,
    root: &Path,
    native_offerer: bool,
) -> Value {
    mixed_with_media(room, main, p, clock, root, native_offerer, None)
}
fn mixed_with_media(
    room: &Connected,
    main: &Main,
    p: &FakePlatform,
    clock: &pump::Clock,
    root: &Path,
    native_offerer: bool,
    receive: Option<&media::Receive>,
) -> Value {
    let mut s = Service {
        root,
        main,
        platform: p,
        clock,
        emit: None,
        last: Instant::now(),
    };
    let original_codec = codec();
    let live_codec = codec();
    live_codec.periodic_idr();
    let (_, channel) = original(room, main, &original_codec);
    assert_eq!(channel.revision(), 11);
    clock.step(Duration::ZERO);
    s.until("original ready before Web joins", || {
        room.state.borrow().recorder.source_ready
    });
    room.send(Command::RecordPrepare {
        command_id: Uuid::new_v4(),
    });
    handoff::until_without_main(|| channel.bound_for_test());
    channel.live_factory(live_codec.clone());
    handoff::until_without_main(|| room.state.borrow().recorder.recording_id.is_some());
    let id = room.state.borrow().recorder.recording_id.unwrap();
    s.until("explicit picker", || p.picks() == 1);
    p.complete(0, Ok(()));
    s.until("source registered", || !p.0.borrow().probes.is_empty());
    s.emit = Some((0, BLUE));
    s.until("actual original and live codec input", || {
        original_codec.inputs().len() >= 3
            && live_codec.inputs().len() >= 2
            && room.state.borrow().live_screen.active
    });
    assert_eq!(original_codec.creates(), 1);
    assert_eq!(live_codec.creates(), 1);
    write(
        root,
        "invite.json",
        json!({"inviteLink":room.state.borrow().invite_link,"nativeId":room.saved.credentials.participant_id,"nativeOfferer":native_offerer}),
    );
    let web = s.marker("web-screen-ready.json");
    let peer: Uuid = serde_json::from_value(web["participantId"].clone()).unwrap();
    assert_eq!(room.saved.credentials.participant_id < peer, native_offerer);
    let link = s.linked(room);
    let blue = s.marker("web-blue.json");
    assert!(!room.state.borrow().live_camera.active && !room.state.borrow().live_audio.active);
    assert!(room.leased());
    room.unchanged();

    // Live-off has a different consent revision. Original input must continue
    // while its optional actual codec joins; re-enabling alone cannot rearm it.
    let original_before = original_codec.inputs().len();
    room.choices
        .lock()
        .unwrap()
        .choose_macos_screen_live(false)
        .unwrap();
    s.until("optional codec actually dropped", || {
        live_codec.drops() == 1
    });
    s.until("original continues after live revocation", || {
        original_codec.inputs().len() >= original_before + 3
    });
    assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 0);
    assert!(!room.state.borrow().live_screen.active);
    write(
        root,
        "live-off.json",
        json!({"originalInputsBefore":original_before,"originalInputsAfter":original_codec.inputs().len(),"liveCreates":live_codec.creates(),"liveDrops":live_codec.drops(),"originalConsentRevision":channel.revision()}),
    );
    let off = s.marker("web-live-off.json");
    room.choices
        .lock()
        .unwrap()
        .choose_macos_screen_live(true)
        .unwrap();
    let after = original_codec.inputs().len();
    s.until("original continues after live-only reconfirmation", || {
        original_codec.inputs().len() >= after + 3
    });
    assert_eq!(live_codec.creates(), 1);
    assert!(!room.state.borrow().live_screen.active);
    assert_eq!(p.picks(), 1);
    write(
        root,
        "live-not-rearmed.json",
        json!({"noImplicitCodecOrPick":true}),
    );
    let no_rearm = s.marker("web-not-rearmed.json");

    room.send(Command::RecordStop {
        command_id: Uuid::new_v4(),
        recording_id: id,
    });
    s.until("Saved real original and all source owners", || {
        room.state
            .borrow()
            .recorder
            .status
            .as_ref()
            .is_some_and(|v| v.recording_id == id && v.state == SourceState::Saved)
            && channel.closed()
    });
    s.emit = None;
    let completion = room.completion(id);
    assert!(
        completion
            .sources
            .iter()
            .all(|v| v.state == SourceState::Saved)
    );
    let bytes = take_bytes(&room.directory(id));
    if receive.is_some() {
        media::saved(root, &bytes);
    }
    assert!(
        bytes
            .keys()
            .any(|p| p.extension().is_some_and(|e| e == "mp4"))
    );
    assert_eq!(original_codec.drops(), 1);
    assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);

    p.real_windows_codec();
    let old = live(room, main, p, 1, clock);
    // Original capture adds an SDK probe, while its separate original/live
    // factories are supplied by the room. Only later live-only picks enter
    // FakePlatform.factories, whose first index is therefore zero here.
    p.factory(0).periodic_idr();
    s.emit = Some((1, GREEN));
    write(
        root,
        "green-ready.json",
        json!({"savedRecordingId":id,"originalClosed":channel.closed(),"explicitNewPick":true}),
    );
    let green = s.marker("web-green.json");

    // Two queued picks coalesce, but neither can outrun the exact SDK retire
    // or the real OS codec owner's destructor/JoinHandle.
    let held = handoff::HeldSdk::new(p.probe(1));
    let block = p.factory(0).block_drop();
    let discarded = main.request(request(room)).unwrap();
    let next = main.request(request(room)).unwrap();
    assert_ne!(next, discarded);
    s.emit = None;
    s.until("real live codec destructor", || block.entered());
    assert_eq!(p.picks(), 2);
    assert!(room.leased());
    assert!(!matches!(
        main.handle(old).unwrap().unwrap().progress().source,
        Progress::Ended(_)
    ));
    block.open();
    s.until("actual source thread joined while SDK retained", || {
        main.handle(old)
            .unwrap()
            .unwrap()
            .progress()
            .source_worker_joined
    });
    assert_eq!(p.picks(), 2);
    assert_eq!(p.probe(1).disposed.load(Ordering::Acquire), 0);
    held.open();
    s.until("last queued picker after actual joins", || p.picks() == 3);
    assert_eq!(p.factory(0).drops(), 1);
    assert_eq!(p.probe(1).disposed.load(Ordering::Acquire), 1);
    p.complete(2, Ok(()));
    s.until("replacement source running", || {
        main.handle(next)
            .unwrap()
            .is_some_and(|h| h.progress().source == Progress::Running)
    });
    p.factory(1).periodic_idr();
    s.emit = Some((2, RED));
    write(
        root,
        "red-ready.json",
        json!({"coalescedPicks":true,"sdkAndCodecJoinsBeforePick":true}),
    );
    let red = s.marker("web-red.json");
    assert_eq!(s.linked(room), link);
    let received = receive.map(|r| r.exchange(&mut s, peer));
    let rebuilt_web = s.marker("web-rebuilt.json");
    s.until("actual replacement RTC link", || {
        let st = room.state.borrow();
        st.links.len() == 1
            && st.links[0].link_id != Some(link)
            && st.links[0].control_open
            && st.links[0].files_open
    });
    let received_after_rebuild = receive.map(|r| {
        let now = r.pictures(&mut s, peer, true);
        assert_ne!(
            now["screenStream"],
            received.as_ref().unwrap()["initial"]["screenStream"]
        );
        assert_ne!(
            now["cameraStream"],
            received.as_ref().unwrap()["initial"]["cameraStream"]
        );
        now
    });
    assert_eq!(bytes, take_bytes(&room.directory(id)));
    room.unchanged();
    write(
        root,
        "reconnected.json",
        json!({"originalBytesUnchanged":true,"identityBytesUnchanged":true}),
    );
    let final_web = s.marker("web-finished.json");
    assert_eq!(bytes, take_bytes(&room.directory(id)));
    assert_eq!(p.picks(), 3);
    json!({"nativeOfferer":native_offerer,"blue":blue,"liveOff":off,"noImplicitRearm":no_rearm,"green":green,"red":red,"rebuilt":rebuilt_web,"web":final_web,"receivedWebMedia":received,"receivedAfterRebuild":received_after_rebuild,"savedOriginalFiles":bytes.len(),"savedOriginalBytes":bytes.values().map(Vec::len).sum::<usize>(),"savedOriginalBytesUnchanged":true,"identityBytesUnchanged":true,"actualSourceSdkAndCodecJoinsBeforeReplacement":true,"coalescedPicks":true,"actualWindowsCodecThroughPrivateMacScreen":true,"macSdkOrVideoToolboxProven":false})
}

#[test]
#[ignore = "Explicit existing Web/native runner, isolated coordinator and generated pixels; actual Windows codec, no physical sensors or Apple SDK."]
fn private_macos_screen_and_web_decode_both_sdp_roles() {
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
    pump::headless(move |clock| {
        for native_offerer in [true, false] {
            let case = root.join(if native_offerer {
                "native-offer"
            } else {
                "web-offer"
            });
            fs::create_dir(&case).unwrap();
            let playback: playback::Factory = Arc::new(|| {
                playback::Port::spawn(Default::default(), |_, mut stop| async move {
                    let _ = stop.wait_for(|v| *v).await;
                })
                .with_screen(
                    incoming_screen::Screen::available(),
                    |s, mut stop| async move {
                        let _ = stop.wait_for(|v| *v).await;
                        assert!(s.state().closed);
                    },
                )
            });
            let room = Connected::with_endpoint(true, Some(playback), Some(endpoint.clone()));
            let (main, p, lease) = room.setup(true);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mixed(&room, &main, &p, clock, &case, native_offerer)
            }));
            room.close(main, lease, clock);
            assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
            let mut proof = match result {
                Ok(proof) => proof,
                Err(panic) => std::panic::resume_unwind(panic),
            };
            assert!(
                p.0.borrow()
                    .probes
                    .iter()
                    .all(|v| v.disposed.load(Ordering::Acquire) == 1)
            );
            assert!(
                p.0.borrow()
                    .factories
                    .iter()
                    .all(|f| f.creates() == f.drops())
            );
            proof["actualSessionAndMediaOwnersEndedBeforeSelectionRelease"] = json!(true);
            write(&case, "proof.json", proof);
        }
    });
}
