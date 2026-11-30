//! Full host Disconnect/Resume with real decoder/output destructors held on
//! their owning threads. The existing duplex proof runs unchanged first.
use super::*;
use std::sync::{Condvar, Mutex, atomic::AtomicBool};

#[derive(Clone, Default)]
struct Gate(Arc<GateState>);
#[derive(Default)]
struct GateState {
    armed: AtomicBool,
    entered: AtomicBool,
    ended: AtomicBool,
    port_closed_at_entry: AtomicBool,
    released: Mutex<bool>,
    changed: Condvar,
}
impl Gate {
    fn arm(&self) {
        assert!(!self.0.armed.swap(true, Ordering::AcqRel));
    }
    fn hold(&self, port_closed: bool) -> bool {
        if !self.0.armed.swap(false, Ordering::AcqRel) {
            return false;
        }
        self.0
            .port_closed_at_entry
            .store(port_closed, Ordering::Release);
        assert!(!self.0.entered.swap(true, Ordering::AcqRel));
        let mut released = self.0.released.lock().unwrap();
        while !*released {
            released = self.0.changed.wait(released).unwrap();
        }
        true
    }
    fn entered(&self) -> bool {
        self.0.entered.load(Ordering::Acquire)
    }
    fn ended(&self) -> bool {
        self.0.ended.load(Ordering::Acquire)
    }
    fn open(&self) {
        *self.0.released.lock().unwrap() = true;
        self.0.changed.notify_all();
    }
}
#[derive(Default)]
struct Holds {
    camera: Gate,
    screen: Gate,
    audio: Gate,
    ports: Arc<AtomicUsize>,
    initial: Arc<Mutex<Vec<Value>>>,
}
impl Holds {
    fn arm(&self) {
        for gate in [&self.camera, &self.screen, &self.audio] {
            gate.arm();
        }
    }
    fn open(&self) {
        for gate in [&self.camera, &self.screen, &self.audio] {
            gate.open();
        }
    }
}
impl Drop for Holds {
    fn drop(&mut self) {
        self.open();
    }
}
struct Decoder {
    inner: Option<Box<dyn video_display::Decoder>>,
    controls: video_display::Controls,
    gate: Gate,
}
impl video_display::Decoder for Decoder {
    fn decode(
        &mut self,
        unit: &incoming_video::Unit,
        display: bool,
    ) -> video_display::Result<Option<incoming_video::Frame>> {
        self.inner.as_mut().unwrap().decode(unit, display)
    }
    fn needs_poll(&self) -> bool {
        self.inner.as_ref().unwrap().needs_poll()
    }
    fn poll(&mut self, display: bool) -> video_display::Result<Option<incoming_video::Frame>> {
        self.inner.as_mut().unwrap().poll(display)
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // Armed immediately before Disconnect. Mesh retirement may remove the
        // last peer/decoder before the room port is marked closed; retain that
        // real destructor too, and record which phase actually occurred.
        if self
            .gate
            .hold(self.controls.state().is_some_and(|s| s.closed))
        {
            drop(self.inner.take());
            self.gate.0.ended.store(true, Ordering::Release);
        }
    }
}
fn decoder(controls: video_display::Controls, gate: Gate) -> video_display::Backend {
    let actual = video_display::backend();
    Arc::new(move || {
        Ok(Box::new(Decoder {
            inner: Some(actual()?),
            controls: controls.clone(),
            gate: gate.clone(),
        }))
    })
}
struct Output {
    silent: Silent,
    gate: Gate,
}
impl audio::Output for Output {
    fn capacity(&mut self) -> audio::Result<Option<usize>> {
        self.silent.capacity()
    }
    fn write(&mut self, samples: &[f32]) -> audio::Result<()> {
        self.silent.write(samples)
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        assert!(self.silent.stop.stopped());
        if self.gate.hold(self.silent.stop.stopped()) {
            self.gate.0.ended.store(true, Ordering::Release);
        }
    }
}
fn receiver(holds: &Holds) -> (Receive, playback::Factory) {
    let receive = Receive {
        camera: Default::default(),
        screen: Default::default(),
        audio: Default::default(),
        samples: Arc::new(AtomicUsize::new(0)),
    };
    let count = receive.samples.clone();
    let gate = holds.audio.clone();
    let factory = video_display::attach_screen_with(
        video_display::attach_with(
            audio::factory_with(
                receive.audio.clone(),
                Arc::new(move |stop| {
                    Ok(Box::new(Output {
                        silent: Silent {
                            stop,
                            samples: count.clone(),
                        },
                        gate: gate.clone(),
                    }))
                }),
            ),
            receive.camera.clone(),
            decoder(receive.camera.clone(), holds.camera.clone()),
        ),
        receive.screen.clone(),
        decoder(receive.screen.inner().clone(), holds.screen.clone()),
    );
    let ports = holds.ports.clone();
    let initial = holds.initial.clone();
    (
        receive,
        Arc::new(move || {
            let number = ports.fetch_add(1, Ordering::AcqRel) + 1;
            let port = factory();
            let camera = port.video.state();
            let screen = port.screen.state();
            let audio = port.audio.state();
            assert!(camera.enabled && screen.enabled && !audio.enabled);
            assert!(camera.rows.is_empty() && screen.rows.is_empty() && audio.peers == 0);
            initial.lock().unwrap().push(json!({"number":number,"cameraRows":camera.rows.len(),"screenRows":screen.rows.len(),"audioPeers":audio.peers,"videoReceiveEnabledByExistingDefault":true,"audioOutputEnabled":audio.enabled}));
            port
        }),
    )
}
fn held_identity(room: &Connected, holds: &Holds) {
    let s = room.state.borrow();
    assert!(s.session_open && s.busy && !s.connected);
    assert!(room.leased());
    assert_eq!(holds.ports.load(Ordering::Acquire), 1);
    room.unchanged();
}
fn resume(
    room: &Connected,
    main: Main,
    platform: &FakePlatform,
    lease: &Lease,
    clock: &pump::Clock,
    root: &Path,
    receive: &Receive,
    holds: &Holds,
    before: &Value,
) -> (Main, FakePlatform, Lease, Value) {
    let old_origin = lease.origin();
    let saved_marker: Value =
        serde_json::from_slice(&fs::read(root.join("green-ready.json")).unwrap()).unwrap();
    let id: Uuid = serde_json::from_value(saved_marker["savedRecordingId"].clone()).unwrap();
    let bytes = take_bytes(&room.directory(id));
    let peer: Uuid =
        serde_json::from_value(before["receivedAfterRebuild"]["peer"].clone()).unwrap();
    let old_link = room.state.borrow().links[0].link_id.unwrap();
    let mut s = Service {
        root,
        main: &main,
        platform,
        clock,
        emit: None,
        last: Instant::now(),
    };
    holds.arm();
    room.send(Command::Disconnect);
    s.until("three actual receiver owner destructors held", || {
        holds.camera.entered() && holds.screen.entered() && holds.audio.entered()
    });
    let camera = receive.camera.state().unwrap();
    let screen = receive.screen.state().unwrap();
    let audio = receive.audio.state().unwrap();
    assert!(camera.closed && camera.rows.is_empty() && screen.closed && screen.rows.is_empty());
    assert!(audio.closed && !audio.enabled && !audio.ready && audio.peers == 0);
    assert!(!holds.camera.ended() && !holds.screen.ended() && !holds.audio.ended());
    held_identity(room, holds);
    write(
        root,
        "host-owners-held.json",
        json!({"allFeedsClosed":true,"staleRowsCleared":true,"actualCameraDecoderHeld":true,"actualScreenDecoderHeld":true,"actualAudioOutputHeld":true,"identityStillLeased":true,"portCount":1,"decoderPortClosedWhenDestructorEntered":{"camera":holds.camera.0.port_closed_at_entry.load(Ordering::Acquire),"screen":holds.screen.0.port_closed_at_entry.load(Ordering::Acquire)}}),
    );
    s.marker("web-host-departed.json");
    held_identity(room, holds);
    holds.camera.open();
    s.until("actual camera decoder thread joined", || {
        holds.camera.ended() && receive.camera.state().is_none()
    });
    assert!(!holds.screen.ended() && !holds.audio.ended());
    held_identity(room, holds);
    holds.screen.open();
    s.until("actual Screen decoder thread joined", || {
        holds.screen.ended() && receive.screen.state().is_none()
    });
    assert!(!holds.audio.ended());
    held_identity(room, holds);
    holds.audio.open();
    s.until(
        "actual audio thread joined and old host identity released",
        || !room.leased() && !room.state.borrow().session_open && !room.state.borrow().busy,
    );
    assert!(holds.audio.ended() && lease.closed());
    receive.closed();
    assert!(!room.choices.lock().unwrap().locked());
    assert!(room.choices.lock().unwrap().macos_screen_origin().is_none());
    assert!(
        platform
            .0
            .borrow()
            .probes
            .iter()
            .all(|p| p.disposed.load(Ordering::Acquire) == 1)
    );
    assert!(
        platform
            .0
            .borrow()
            .factories
            .iter()
            .all(|f| f.creates() == f.drops())
    );
    assert_eq!(bytes, take_bytes(&room.directory(id)));
    room.unchanged();
    drop(s);
    pump::end(main, clock);
    write(
        root,
        "host-disconnected.json",
        json!({"actualDecoderAndAudioJoins":true,"identityReleasedOnlyAfterLastOwner":true,"allControlsUnbound":true,"originalBytesUnchanged":true,"sourceOwnersJoined":true}),
    );
    room.send(Command::Resume {
        key: room.saved.key(),
    });
    // Drive the same real Core actor/Store. No new credential or archive choice.
    let end = Instant::now() + Duration::from_secs(70);
    while !(room.state.borrow().connected
        && room.state.borrow().clock.synchronized
        && room.choices.lock().unwrap().macos_screen_origin().is_some())
    {
        assert!(
            Instant::now() < end,
            "full host Resume: connected={}, synchronized={}, session_open={}, busy={}",
            room.state.borrow().connected,
            room.state.borrow().clock.synchronized,
            room.state.borrow().session_open,
            room.state.borrow().busy
        );
        clock.step(Duration::from_millis(10));
        thread::sleep(Duration::from_millis(2));
    }
    assert!(room.leased());
    assert_eq!(holds.ports.load(Ordering::Acquire), 2);
    room.unchanged();
    let (main, p, lease) = room.setup(false);
    assert_ne!(lease.origin(), old_origin);
    let mut s = Service {
        root,
        main: &main,
        platform: &p,
        clock,
        emit: None,
        last: Instant::now(),
    };
    let link = s.linked(room);
    assert_ne!(link, old_link);
    // Preserve the existing receive defaults: video on, audio output off.
    // The actual new ports began empty; current video may already be fresh.
    // Capture/original permission cannot be inherited by the new Main scope.
    assert!(receive.camera.state().unwrap().enabled);
    assert!(receive.screen.state().unwrap().enabled);
    assert!(!receive.audio.state().unwrap().enabled);
    assert_eq!(holds.initial.lock().unwrap().len(), 2);
    assert_eq!(p.picks(), 0);
    assert!(p.0.borrow().probes.is_empty() && p.0.borrow().factories.is_empty());
    assert!(!room.state.borrow().live_screen.active && !room.state.borrow().recorder.source_ready);
    write(
        root,
        "host-resumed-no-capture.json",
        json!({"sameIdentity":true,"sameSavedOriginal":true,"newRoomOrigin":true,"newRtcLink":link,"freshPlaybackPortCount":2,"captureNotRearmed":true,"videoReceiveUsesExistingDefault":true,"audioOutputRequiresExplicitEnable":true,"freshPortsInitiallyEmpty":true,"initialPorts":holds.initial.lock().unwrap().clone()}),
    );
    let web_empty = s.marker("web-resumed-no-screen.json");
    receive.enable();
    let samples = receive.samples.load(Ordering::Acquire);
    let mut picture = None;
    s.until("fresh Web media after full host Resume", || {
        picture = receive.picture(peer, true);
        picture.is_some() && receive.samples.load(Ordering::Acquire) >= samples + 4800
    });
    let picture = picture.unwrap();
    assert_ne!(
        picture["cameraStream"],
        before["receivedAfterRebuild"]["cameraStream"]
    );
    assert_ne!(
        picture["screenStream"],
        before["receivedAfterRebuild"]["screenStream"]
    );
    write(root, "host-resumed-receive.json", picture.clone());
    assert!(main.request(request(room)).is_err());
    assert_eq!(p.picks(), 0);
    room.choices
        .lock()
        .unwrap()
        .choose_macos_screen_live(true)
        .unwrap();
    p.real_windows_codec();
    live(room, &main, &p, 0, clock);
    p.factory(0).periodic_idr();
    s.emit = Some((0, GREEN));
    write(
        root,
        "host-resumed-green-ready.json",
        json!({"newExplicitConsentAndPick":true,"oldOriginalNotRearmed":true}),
    );
    let web_green = s.marker("web-resumed-green.json");
    assert_eq!(bytes, take_bytes(&room.directory(id)));
    room.unchanged();
    // Re-copy the actual current Saved bytes after Resume, so the second Web
    // decode cannot merely re-read the earlier copied fixture.
    let after_root = root.join("after-resume");
    fs::create_dir(&after_root).unwrap();
    saved(&after_root, &bytes);
    write(
        root,
        "host-resumed-original.json",
        json!({"sameActualSavedBytes":true,"sameIdentityBytes":true,"noNewOriginal":true}),
    );
    let web_saved = s.marker("web-resumed-original-decoded.json");
    assert_eq!(bytes, take_bytes(&room.directory(id)));
    assert_eq!(p.picks(), 1);
    let proof = json!({"allThreeActualOwnerBarriers":true,"identityHeldUntilLastJoin":true,"samePersistedStoreIdentity":true,"sameSavedOriginalBytes":true,"freshRoomOrigin":true,"freshPlaybackPorts":2,"newRtcLink":link,"newStreamIds":true,"noImplicitCaptureOrOriginalRearm":true,"webNoScreenBeforeExplicitPick":web_empty,"receivedAfterResume":picture,"webGreenAfterResume":web_green,"webSavedAfterResume":web_saved});
    drop(s);
    (main, p, lease, proof)
}

#[test]
#[ignore = "Explicit full host Disconnect/Resume, actual Windows decoder/audio-owner barriers and both Web SDP roles; no physical sensors or Apple SDK."]
fn private_macos_screen_web_host_disconnect_resume_both_sdp_roles() {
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
            let holds = Holds::default();
            let (receive, factory) = receiver(&holds);
            let mut room = Connected::with_endpoint(true, Some(factory), Some(endpoint.clone()));
            let (main, p, lease) = room.setup(true);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut proof = mixed_with_media(
                    &room,
                    &main,
                    &p,
                    clock,
                    &case,
                    native_offerer,
                    Some(&receive),
                );
                let (main, p, lease, resumed) = resume(
                    &room, main, &p, &lease, clock, &case, &receive, &holds, &proof,
                );
                proof["fullHostDisconnectResume"] = resumed;
                (main, p, lease, proof)
            }));
            holds.open();
            let (main, p, lease, mut proof) = match result {
                Ok(v) => v,
                Err(panic) => {
                    write(
                        &case,
                        "host-abort-state.json",
                        json!({"gates":{"cameraEntered":holds.camera.entered(),"screenEntered":holds.screen.entered(),"audioEntered":holds.audio.entered(),"cameraEnded":holds.camera.ended(),"screenEnded":holds.screen.ended(),"audioEnded":holds.audio.ended()},"ports":holds.ports.load(Ordering::Acquire),"identityStillLeased":room.leased(),"sessionOpen":room.state.borrow().session_open,"busy":room.state.borrow().busy,"connected":room.state.borrow().connected}),
                    );
                    room.send(Command::Shutdown);
                    clock.until(|| room.worker.as_ref().unwrap().is_finished());
                    room.worker.take().unwrap().join().unwrap();
                    std::panic::resume_unwind(panic)
                }
            };
            room.close(main, lease, clock);
            receive.closed();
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
            proof["actualDecoderAndAudioOwnersJoined"] = json!(true);
            write(&case, "proof.json", proof);
        }
    });
}
