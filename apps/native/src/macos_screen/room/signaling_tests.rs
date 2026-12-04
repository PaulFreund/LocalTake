//! Actual workspace coordinator HTTP/WS, Core Session/clock/archive selection,
//! productive media factory and Main Pump. Only SDK/pixels/codecs are fakes.
use super::*;
use crate::macos_screen::{
    controller::{Controller, Id},
    pump::Pump,
    room::Lease,
};
use localtake_server::coordinator::{Config, Coordinator};
use std::{collections::BTreeMap, net::SocketAddr, path::Path};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle, time::timeout};
use uuid::Uuid;

#[path = "signaling_cases.rs"]
mod cases;
#[path = "peer_tests.rs"]
mod peer;
#[path = "periodic_clock_tests.rs"]
mod periodic_clock;

type Main = Pump<FakePlatform>;
struct Server {
    address: SocketAddr,
    coordinator: Arc<Coordinator>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}
impl Server {
    async fn start(address: &str, take_state_dir: Option<&Path>) -> Self {
        let listener = TcpListener::bind(address).await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut config = Config::new("n".repeat(64), format!("http://{address}"));
        config.turn_enabled = false;
        config.take_state_dir = take_state_dir.map(Path::to_owned);
        assert!(config.telemetry.is_none() && config.client_dir.is_none());
        let coordinator = Coordinator::new(config).unwrap();
        let app = coordinator.clone();
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(async move {
            axum::serve(
                listener,
                localtake_server::http::router(app)
                    .into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
        });
        Self {
            address,
            coordinator,
            stop,
            task,
        }
    }
    async fn close(self) {
        let coordinator = Arc::downgrade(&self.coordinator);
        self.coordinator.shutdown();
        drop(self.coordinator);
        let _ = self.stop.send(());
        timeout(Duration::from_secs(5), async {
            self.task.await.unwrap();
            // Upgraded WebSockets can outlive the HTTP listener and still own the volume.
            while coordinator.strong_count() != 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
}
async fn wait(
    state: &mut watch::Receiver<Snapshot>,
    ready: impl Fn(&Snapshot) -> bool,
) -> Snapshot {
    let result = timeout(Duration::from_secs(5), async {
        loop {
            let current = state.borrow_and_update().clone();
            if ready(&current) {
                return current;
            }
            state.changed().await.unwrap();
        }
    })
    .await;
    result.unwrap_or_else(|_| {
        let s = state.borrow();
        panic!("isolated coordinator/Core state deadline: connected={}, synchronized={}, session_open={}, busy={}, archive_available={}, archive_error={:?}, status={:?}, error={:?}", s.connected, s.clock.synchronized, s.session_open, s.busy, s.archive.available, s.archive.error, s.status, s.error)
    })
}
#[cfg(windows)]
async fn external_ready(state: &mut watch::Receiver<Snapshot>) -> Snapshot {
    timeout(Duration::from_secs(30), async {
        loop {
            let s = state.borrow_and_update().clone();
            if s.connected {
                eprintln!("external Core clock: {:?}", s.clock);
            }
            if s.connected && s.clock.synchronized {
                return s;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("actual mixed-room clock readiness (30s like existing Web/native harness)")
}
struct Connected {
    root: tempfile::TempDir,
    worker: Option<thread::JoinHandle<()>>,
    core: mpsc::Sender<Command>,
    restart: mpsc::Sender<()>,
    state: watch::Receiver<Snapshot>,
    choices: Selection,
    saved: SavedRoom,
    lock: PathBuf,
    identity_file: PathBuf,
    identity_bytes: Vec<u8>,
    archive_choice: Option<Vec<u8>>,
}
impl Connected {
    fn new(archive: bool) -> Self {
        Self::with_media(archive, None)
    }
    fn with_take_state() -> Self {
        Self::open(true, None, None, true)
    }
    fn with_media(
        archive: bool,
        playback: Option<localtake_native_core::playback::Factory>,
    ) -> Self {
        Self::with_endpoint(archive, playback, None)
    }
    fn with_endpoint(
        archive: bool,
        playback: Option<localtake_native_core::playback::Factory>,
        endpoint: Option<String>,
    ) -> Self {
        Self::open(archive, playback, endpoint, false)
    }
    fn open(
        archive: bool,
        playback: Option<localtake_native_core::playback::Factory>,
        endpoint: Option<String>,
        durable: bool,
    ) -> Self {
        let external = endpoint.is_some();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_owned();
        if archive {
            fs::create_dir(path.join("archive")).unwrap();
        }
        let choices: Selection = Default::default();
        choices.lock().unwrap().reserve_macos_screen().unwrap();
        let selection = choices.clone();
        let (ready, result) = sync_channel::sync_channel(1);
        let worker = thread::spawn(move || {
            runtime().block_on(async move {
                let take_state_dir = durable.then(|| path.join("take-state"));
                let mut server = if endpoint.is_none() {
                    Some(Server::start("127.0.0.1:0", take_state_dir.as_deref()).await)
                } else {
                    None
                };
                let profile = path.join("profile");
                let locks = path.join("locks");
                let store = Arc::new(Store::open(&profile, &locks).unwrap());
                let (core, commands) = mpsc::channel(8);
                let (updates, mut state) = watch::channel(Snapshot::default());
                // The real factory freezes synchronously. No Scope fields, Io,
                // PreparedTake, room-clock probes or archive Arc are substituted.
                let recorder = media_recorder::factory(selection, None);
                let mut actor = if let Some(playback) = playback {
                    tokio::spawn(localtake_native_core::run_with_media(
                        store.clone(),
                        commands,
                        updates,
                        recorder,
                        playback,
                    ))
                } else {
                    tokio::spawn(localtake_native_core::run_with_recorder(
                        store.clone(),
                        commands,
                        updates,
                        recorder,
                    ))
                };
                wait(&mut state, |s| !s.status.is_empty()).await;
                if archive {
                    core.send(Command::Archive {
                        directory: Some(path.join("archive")),
                    })
                    .await
                    .unwrap();
                    wait(&mut state, |s| s.archive.available && !s.busy).await;
                }
                core.send(Command::Create {
                    server: endpoint.unwrap_or_else(|| format!("http://{}", server.as_ref().unwrap().address)),
                    name: "Synthetic Main host".into(),
                    room_name: "Isolated Mac screen".into(),
                })
                .await
                .unwrap();
                #[cfg(windows)]
                let initial = if external {
                    external_ready(&mut state).await
                } else {
                    wait(&mut state, |s| s.connected && s.clock.synchronized).await
                };
                #[cfg(not(windows))]
                let initial = wait(&mut state, |s| s.connected && s.clock.synchronized).await;
                let saved = store.load(&initial.active.as_ref().unwrap().key).unwrap();
                let identity_file = profile.join("rooms").join(format!("{}.json", saved.key()));
                let lock = locks.join(format!(
                    "{}-{}.lock",
                    saved.key(),
                    saved.credentials.participant_id
                ));
                let (restart, mut restarts) = mpsc::channel(1);
                ready
                    .send((core, restart, state, saved, lock, identity_file))
                    .unwrap();
                loop {
                    tokio::select! {
                        result=&mut actor => { result.unwrap(); break; },
                        Some(())=restarts.recv()=>{
                            let current = server.take().expect("restart belongs to the fixture's own coordinator");
                            let address = current.address.to_string();
                            current.close().await;
                            server = Some(Server::start(&address, take_state_dir.as_deref()).await);
                        },
                    }
                }
                if let Some(server) = server {
                    server.close().await;
                }
            })
        });
        let (core, restart, state, saved, lock, identity_file) = result
            .recv_timeout(Duration::from_secs(if external { 40 } else { 7 }))
            .unwrap();
        let identity_bytes = fs::read(&identity_file).unwrap();
        let archive_choice =
            archive.then(|| fs::read(root.path().join("profile/archive-choice.json")).unwrap());
        Self {
            root,
            worker: Some(worker),
            core,
            restart,
            state,
            choices,
            saved,
            lock,
            identity_file,
            identity_bytes,
            archive_choice,
        }
    }
    fn send(&self, command: Command) {
        self.core.try_send(command).unwrap();
    }
    fn setup(&self, live: bool) -> (Main, FakePlatform, Lease) {
        let (origin, screen) = self.choices.lock().unwrap().macos_screen_scope().unwrap();
        let platform = FakePlatform::new();
        let (main, lease) = Pump::for_room(Controller::new(platform.clone(), screen), origin);
        let mut choices = self.choices.lock().unwrap();
        choices.bind_macos_room(&lease).unwrap();
        choices.choose_macos_screen_live(live).unwrap();
        (main, platform, lease)
    }
    fn request(&self) -> Request {
        Request {
            origin: self.choices.lock().unwrap().macos_screen_origin().unwrap(),
            ..request()
        }
    }
    fn selected(&self, channel: &Channel, codec: &Factory) {
        let mut choices = self.choices.lock().unwrap();
        choices
            .select_macos_screen(channel.clone(), profile)
            .unwrap();
        choices.macos_screen_codec(codec.clone());
    }
    fn arm(&self, main: &Main, codec: &Factory) -> (Id, Channel) {
        let (id, channel) = main
            .request_original(self.request(), OriginalConsent::granted(11, true).unwrap())
            .unwrap();
        self.selected(&channel, codec);
        (id, channel)
    }
    fn prepare(&self, channel: &Channel, clock: &pump::Clock) -> Uuid {
        clock.step(Duration::ZERO);
        self.until(clock, "source readiness", || {
            let s = self.state.borrow();
            s.recorder.source_ready
                && s.participants.iter().any(|p| {
                    p.id == self.saved.credentials.participant_id && p.ready && p.archive_ready
                })
        });
        let previous = self.state.borrow().recorder.recording_id;
        let command_id = Uuid::new_v4();
        for _ in 0..2 {
            self.send(Command::RecordPrepare { command_id });
        }
        // Bind the optional synthetic live codec before servicing Main. It is
        // an SDK/codec fixture only; all real Core recording inputs stay intact.
        handoff::until_without_main(|| channel.bound_for_test());
        channel.live_factory(Factory::new(settings()));
        handoff::until_without_main(|| {
            self.state
                .borrow()
                .recorder
                .recording_id
                .is_some_and(|id| Some(id) != previous)
        });
        self.state.borrow().recorder.recording_id.unwrap()
    }
    fn until(&self, clock: &pump::Clock, phase: &str, ready: impl FnMut() -> bool) {
        if let Err(panic) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| clock.until(ready)))
        {
            let current = self.state.borrow();
            eprintln!(
                "Core fixture {phase}: phase={:?},id={:?},ready={},connected={},reason={:?},error={:?}",
                current.recorder.phase,
                current.recorder.recording_id,
                current.recorder.source_ready,
                current.connected,
                current.recorder.reason,
                current.error
            );
            std::panic::resume_unwind(panic);
        }
    }
    fn recording(
        &self,
        codec: &Factory,
        platform: &FakePlatform,
        index: usize,
        clock: &pump::Clock,
    ) {
        self.until(clock, "recording", || {
            self.state.borrow().recorder.phase == Phase::Recording
        });
        clock.until(|| platform.0.borrow().probes.len() > index);
        // Core's actual coordinator schedules a future start. Wait for real
        // encoded inputs rather than inventing a start instant or sleeping it.
        self.until(clock, "encoded inputs after scheduled start", || {
            let _ = platform.probe(index).emit([10, 20, 30, 255], Color::Srgb);
            codec.inputs().len() >= 3
        });
        assert_eq!(platform.probe(index).starts.load(Ordering::Acquire), 1);
    }
    fn stop(&self, id: Uuid, channel: &Channel, clock: &pump::Clock) {
        let command_id = Uuid::new_v4();
        for _ in 0..2 {
            self.send(Command::RecordStop {
                command_id,
                recording_id: id,
            });
        }
        self.until(clock, "saved status", || {
            let s = self.state.borrow();
            s.recorder.phase == Phase::Finished
                && s.recorder
                    .status
                    .as_ref()
                    .is_some_and(|v| v.recording_id == id && v.state == SourceState::Saved)
                && s.participants.iter().any(|p| {
                    p.recording
                        .as_ref()
                        .is_some_and(|r| r.recording_id == Some(id) && r.state == "saved")
                })
        });
        clock.until(|| channel.closed());
    }
    fn directory(&self, id: Uuid) -> PathBuf {
        self.root
            .path()
            .join("archive/local")
            .join(id.to_string())
            .join(self.saved.credentials.participant_id.to_string())
    }
    fn completion(&self, id: Uuid) -> Completion {
        serde_json::from_slice(&fs::read(self.directory(id).join("completion.json")).unwrap())
            .unwrap()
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
            Err(e) => panic!("identity lock: {e}"),
        }
    }
    fn unchanged(&self) {
        assert_eq!(fs::read(&self.identity_file).unwrap(), self.identity_bytes);
        assert_eq!(
            self.state.borrow().participant_id,
            Some(self.saved.credentials.participant_id)
        );
        if let Some(old) = &self.archive_choice {
            assert_eq!(
                &fs::read(self.root.path().join("profile/archive-choice.json")).unwrap(),
                old
            );
        }
    }
    fn close(mut self, main: Main, lease: Lease, clock: &pump::Clock) {
        self.send(Command::Disconnect);
        clock.until(|| !self.leased());
        assert!(lease.closed());
        self.send(Command::Shutdown);
        clock.until(|| self.worker.as_ref().unwrap().is_finished());
        self.worker.take().unwrap().join().unwrap();
        assert!(!self.choices.lock().unwrap().locked());
        assert!(self.choices.lock().unwrap().macos_screen_origin().is_none());
        assert_eq!(fs::read(&self.identity_file).unwrap(), self.identity_bytes);
        if self.archive_choice.is_some() {
            let _reopen = Archive::open(self.root.path().join("archive")).unwrap();
        }
        pump::end(main, clock);
    }
}
impl Drop for Connected {
    fn drop(&mut self) {
        let _ = self.core.try_send(Command::Shutdown);
    }
}
fn take_bytes(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let kind = e.file_type().unwrap();
            assert!(!kind.is_symlink());
            if kind.is_dir() {
                visit(root, &e.path(), out);
            } else {
                assert!(
                    kind.is_file()
                        && e.metadata().unwrap().len() < 2 * 1024 * 1024
                        && out.len() < 100
                );
                out.insert(
                    e.path().strip_prefix(root).unwrap().to_owned(),
                    fs::read(e.path()).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    assert!(out.values().map(Vec::len).sum::<usize>() < 4 * 1024 * 1024);
    out
}
fn only_codec_probe(codec: &Factory) {
    // The productive codec prime validates SPS/format with one discarded
    // neutral NV12 frame before any picker/source capture can be confirmed.
    let profile = settings();
    let mut neutral = vec![128; profile.frame_bytes().unwrap()];
    neutral[..profile.width as usize * profile.height as usize].fill(16);
    let inputs = codec.inputs();
    assert!(inputs.len() <= 1);
    if let Some((time, key, pixels)) = inputs.first() {
        assert_eq!(time.timestamp_us, 0);
        assert_eq!(
            time.duration_us,
            (1_000_000u64 * u64::from(profile.rate_den) / u64::from(profile.rate_num)) as u32
        );
        assert!(*key);
        assert_eq!(*pixels, neutral);
    }
}
