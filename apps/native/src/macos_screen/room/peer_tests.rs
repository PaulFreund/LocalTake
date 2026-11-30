//! A second real Core actor joins the existing isolated coordinator. Its
//! productive mesh supplies Screen access units; no direct RTP/feed injection.
//! There is deliberately no decoder or device in this synthetic SDK fixture.
use super::*;
use localtake_native_core::{incoming_screen, incoming_video, playback};
use std::sync::atomic::AtomicBool;

#[path = "peer_cases.rs"]
mod cases;
#[cfg(windows)]
#[path = "web_tests.rs"]
mod web;

fn settings() -> crate::video_encoder::Settings {
    crate::video_encoder::Settings {
        width: 64,
        height: 64,
        ..super::settings()
    }
}
fn request(room: &Connected) -> Request {
    Request {
        settings: settings(),
        plan: Plan {
            width: 64,
            height: 64,
            ..plan()
        },
        ..room.request()
    }
}
fn connected(archive: bool) -> Connected {
    // Like the normal media-enabled client, the host independently offers
    // reception even while its own capture is off. No decoder/device opens.
    Connected::with_media(
        archive,
        Some(Arc::new(|| {
            playback::Port::spawn(Default::default(), |_, mut stop| async move {
                let _ = stop.wait_for(|s| *s).await;
            })
            .with_screen(
                incoming_screen::Screen::available(),
                |s, mut stop| async move {
                    let _ = stop.wait_for(|v| *v).await;
                    assert!(s.state().closed);
                },
            )
        })),
    )
}
fn original(room: &Connected, main: &Main, codec: &Factory) -> (Id, Channel) {
    let (id, channel) = main
        .request_original(request(room), OriginalConsent::granted(11, true).unwrap())
        .unwrap();
    fn profile(_: localtake_native_core::Quality) -> crate::video_encoder::Settings {
        settings()
    }
    let mut choices = room.choices.lock().unwrap();
    choices
        .select_macos_screen(channel.clone(), profile)
        .unwrap();
    choices.macos_screen_codec(codec.clone());
    (id, channel)
}
fn no_original_segments(root: &Path) {
    let mut pending = vec![root.to_owned()];
    let mut count = 0;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            count += 1;
            assert!(count <= 100);
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            assert!(!kind.is_symlink());
            if kind.is_dir() {
                pending.push(entry.path());
            } else {
                assert!(kind.is_file());
                assert!(
                    !entry
                        .path()
                        .extension()
                        .is_some_and(|e| e == "mp4" || e == "wav")
                );
            }
        }
    }
}

struct Output {
    screen: incoming_screen::Screen,
    camera: incoming_video::Video,
    release: watch::Sender<bool>,
    stopping: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
}
struct Peer {
    core: mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
    worker: Option<thread::JoinHandle<()>>,
    outputs: sync_channel::Receiver<Output>,
    output: Output,
    saved: SavedRoom,
    lock: PathBuf,
    identity: PathBuf,
    identity_bytes: Vec<u8>,
}
impl Peer {
    fn new(room: &Connected) -> Self {
        let path = room.root.path().to_owned();
        let invitation = room.state.borrow().invite_link.clone();
        let (ready, result) = sync_channel::sync_channel(1);
        let (published, outputs) = sync_channel::sync_channel(2);
        let worker = thread::spawn(move || {
            runtime().block_on(async move {
                let profile = path.join("peer-profile");
                let locks = path.join("locks");
                let store = Arc::new(Store::open(&profile, &locks).unwrap());
                let (core, commands) = mpsc::channel(8);
                let (updates, mut state) = watch::channel(Snapshot::default());
                let playback: playback::Factory = Arc::new(move || {
                    let screen = incoming_screen::Screen::available();
                    let camera = incoming_video::Video::available();
                    let (release, mut released) = watch::channel(true);
                    let stopping = Arc::new(AtomicBool::new(false));
                    let ended = Arc::new(AtomicBool::new(false));
                    let stop_observed = stopping.clone();
                    let end_observed = ended.clone();
                    let port =
                        playback::Port::spawn(Default::default(), |_, mut stop| async move {
                            let _ = stop.wait_for(|s| *s).await;
                        })
                        .with_video(camera.clone(), |v, mut stop| async move {
                            let _ = stop.wait_for(|s| *s).await;
                            assert!(v.state().closed);
                        })
                        .with_screen(
                            screen.clone(),
                            move |s, mut stop| async move {
                                let _ = stop.wait_for(|s| *s).await;
                                assert!(s.state().closed);
                                stop_observed.store(true, Ordering::Release);
                                let _ = released.wait_for(|r| *r).await;
                                end_observed.store(true, Ordering::Release);
                            },
                        );
                    published
                        .try_send(Output {
                            screen,
                            camera,
                            release,
                            stopping,
                            ended,
                        })
                        .unwrap();
                    port
                });
                let actor = tokio::spawn(localtake_native_core::run_with_media(
                    store.clone(),
                    commands,
                    updates,
                    media_recorder::factory(Default::default(), None),
                    playback,
                ));
                wait(&mut state, |s| !s.status.is_empty()).await;
                core.send(Command::Join {
                    link: invitation,
                    name: "Synthetic native receiver".into(),
                })
                .await
                .unwrap();
                let initial = wait(&mut state, |s| s.connected && s.clock.synchronized).await;
                let saved = store.load(&initial.active.as_ref().unwrap().key).unwrap();
                let lock = locks.join(format!(
                    "{}-{}.lock",
                    saved.key(),
                    saved.credentials.participant_id
                ));
                let identity = profile.join("rooms").join(format!("{}.json", saved.key()));
                ready.send((core, state, saved, lock, identity)).unwrap();
                actor.await.unwrap();
            });
        });
        let (core, state, saved, lock, identity) =
            result.recv_timeout(Duration::from_secs(7)).unwrap();
        let identity_bytes = fs::read(&identity).unwrap();
        let output = outputs.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(
            saved.credentials.participant_id,
            room.saved.credentials.participant_id
        );
        assert_eq!(saved.credentials.room_id, room.saved.credentials.room_id);
        Self {
            core,
            state,
            worker: Some(worker),
            outputs,
            output,
            saved,
            lock,
            identity,
            identity_bytes,
        }
    }
    fn send(&self, command: Command) {
        self.core.try_send(command).unwrap();
    }
    fn until(
        &self,
        room: &Connected,
        clock: &pump::Clock,
        phase: &str,
        ready: impl FnMut() -> bool,
    ) {
        if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            room.until(clock, phase, ready)
        })) {
            let host = room.state.borrow();
            let peer = self.state.borrow();
            let screen = self.output.screen.state();
            eprintln!(
                "peer fixture {phase}: host_screen={:?},host_links={},peer_links={},receive_rows={},receive_errors={:?}",
                host.live_screen,
                serde_json::to_string(&host.links).unwrap(),
                serde_json::to_string(&peer.links).unwrap(),
                screen.rows.len(),
                screen.rows.iter().map(|r| &r.error).collect::<Vec<_>>()
            );
            std::panic::resume_unwind(panic);
        }
    }
    fn linked(&self, room: &Connected, clock: &pump::Clock) -> Uuid {
        self.until(room, clock, "second native Core mesh", || {
            [&*room.state.borrow(), &*self.state.borrow()]
                .iter()
                .all(|s| {
                    s.connected
                        && s.participants.iter().filter(|p| p.connected).count() == 2
                        && s.links.len() == 1
                        && s.links[0].control_open
                        && s.links[0].files_open
                })
        });
        let s = self.state.borrow();
        assert_eq!(s.links[0].peer_id, room.saved.credentials.participant_id);
        assert!(!s.live_camera.allowed && !s.live_audio.allowed && !s.live_screen.allowed);
        assert!(!s.archive.available && !s.recorder.source_ready);
        s.links[0].link_id.unwrap()
    }
    fn leased(&self) -> bool {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.lock)
            .unwrap();
        match file.try_lock() {
            Ok(()) => false,
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(e) => panic!("peer identity lock: {e}"),
        }
    }
    fn unchanged(&self) {
        assert_eq!(fs::read(&self.identity).unwrap(), self.identity_bytes);
        assert!(
            !self
                .identity
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("archive-choice.json")
                .exists()
        );
    }
    fn unit(
        &self,
        room: &Connected,
        p: &FakePlatform,
        index: usize,
        codec: &Factory,
        clock: &pump::Clock,
    ) -> incoming_video::Unit {
        codec.periodic_idr();
        let mut found = None;
        let period = Duration::from_millis(34);
        let mut emitted = Instant::now().checked_sub(period).unwrap();
        self.until(room, clock, "native Screen RTP access unit", || {
            if emitted.elapsed() >= period {
                let _ = p.probe(index).emit([10, 20, 30, 255], Color::Srgb);
                emitted = Instant::now();
            }
            let state = self.output.screen.state();
            assert!(state.enabled && !state.closed && state.rows.len() <= incoming_video::PEERS);
            for batch in self.output.screen.take(state.revision).unwrap() {
                assert_eq!(batch.peer, room.saved.credentials.participant_id);
                if let Some(unit) = batch.unit {
                    assert!(unit.bytes.len() <= incoming_video::MAX_UNIT);
                    if unit.key {
                        found = Some(unit);
                    }
                }
            }
            found.is_some()
        });
        let unit = found.unwrap();
        // Match the same fixture's unmodified SPS/PPS after actual H.264 RTP
        // packetization, DTLS/SRTP, reception and access-unit reassembly.
        let avcc = codec.avcc();
        let length = u16::from_be_bytes([avcc[6], avcc[7]]) as usize;
        assert!(
            unit.bytes
                .windows(length)
                .any(|b| b == &avcc[8..8 + length])
        );
        let pps_start = 8 + length + 3;
        let pps_length = u16::from_be_bytes([avcc[8 + length + 1], avcc[8 + length + 2]]) as usize;
        assert!(
            unit.bytes
                .windows(pps_length)
                .any(|b| b == &avcc[pps_start..pps_start + pps_length])
        );
        assert!(unit.bytes.ends_with(&[0x65, 0x80]));
        assert!(self.output.camera.state().rows.is_empty());
        assert!(
            self.output
                .screen
                .state()
                .rows
                .iter()
                .all(|r| r.frame.is_none() && r.error.is_empty())
        );
        assert!(!room.state.borrow().live_camera.active);
        unit
    }
    fn disconnected(&self, clock: &pump::Clock) {
        clock.until(|| !self.state.borrow().session_open && !self.state.borrow().busy);
        assert!(!self.leased());
        assert!(self.output.screen.state().closed && self.output.screen.state().rows.is_empty());
        assert!(self.output.camera.state().closed && self.output.ended.load(Ordering::Acquire));
        self.unchanged();
    }
    fn resume(&mut self, clock: &pump::Clock) {
        self.send(Command::Resume {
            key: self.saved.key(),
        });
        clock.until(|| {
            if let Ok(output) = self.outputs.try_recv() {
                self.output = output;
                true
            } else {
                false
            }
        });
        clock.until(|| self.state.borrow().connected && self.state.borrow().clock.synchronized);
        assert!(self.leased());
        assert_eq!(
            self.state.borrow().participant_id,
            Some(self.saved.credentials.participant_id)
        );
        self.unchanged();
    }
    fn close(mut self, clock: &pump::Clock) {
        self.output.release.send_replace(true);
        self.send(Command::Shutdown);
        clock.until(|| self.worker.as_ref().unwrap().is_finished());
        self.worker.take().unwrap().join().unwrap();
        assert!(!self.leased());
        assert!(self.output.ended.load(Ordering::Acquire));
        self.unchanged();
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.output.release.send_replace(true);
        let _ = self.core.try_send(Command::Shutdown);
    }
}
fn live(room: &Connected, main: &Main, p: &FakePlatform, index: usize, clock: &pump::Clock) -> Id {
    let id = main.request(request(room)).unwrap();
    clock.until(|| p.picks() > index);
    p.complete(index, Ok(()));
    clock.until(|| {
        main.handle(id)
            .unwrap()
            .is_some_and(|h| h.progress().source == Progress::Running)
    });
    id
}
