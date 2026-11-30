//! Actual actor, coordinator, recorder factory and SessionClose worker. Only
//! the SDK boundary is synthetic. All storage and HTTP/WS belong to this test.
use super::super::fixtures::*;
use crate::ios_audio::selection::Owner;
use crate::session_close::SessionClose;
use localtake_native_core::{Command, Lifecycle, Snapshot, Store};
use localtake_server::coordinator::{Config, Coordinator};
use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
use tokio::sync::{mpsc as async_mpsc, oneshot, watch};

pub(super) struct Core {
    root: tempfile::TempDir,
    pub(super) store: Arc<Store>,
    pub(super) endpoint: String,
    pub(super) sender: async_mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
    pub(super) close: SessionClose,
    picker: std::rc::Rc<crate::folder_picker::FolderPicker>,
}
impl Core {
    pub(super) fn new(h: &Harness, life: Lifecycle) -> Self {
        let root = tempfile::tempdir().unwrap();
        let store = Arc::new(
            Store::open(
                root.path().join("profiles/default"),
                root.path().join("locks"),
            )
            .unwrap(),
        );
        let (sender, commands) = async_mpsc::channel(16);
        let (updates, state) = watch::channel(Snapshot::default());
        let (stop, stopped) = oneshot::channel();
        let (ready, startup) = mpsc::sync_channel(1);
        let picker = crate::bind(&h.app, sender.clone());
        let recorder = crate::media_recorder::factory(h.selection.clone(), None);
        let playback = h.playback_factory();
        let worker_store = store.clone();
        let shutdown = sender.clone();
        let worker = thread::Builder::new()
            .name("ios-test-core-session".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                runtime.block_on(async move {
                    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                    let endpoint = format!("http://{}", listener.local_addr().unwrap());
                    let mut config = Config::new("x".repeat(64), endpoint.clone());
                    config.turn_enabled = false;
                    assert!(config.telemetry.is_none() && config.client_dir.is_none());
                    let coordinator = Coordinator::new(config).unwrap();
                    let app = coordinator.clone();
                    let (server_stop, server_stopped) = oneshot::channel();
                    let server = tokio::spawn(async move {
                        axum::serve(listener, localtake_server::http::router(app))
                            .with_graceful_shutdown(async {
                                let _ = server_stopped.await;
                            })
                            .await
                            .unwrap();
                    });
                    ready.send(endpoint).unwrap();
                    let mut actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
                        worker_store,
                        commands,
                        updates,
                        recorder,
                        Some(playback),
                        life,
                    ));
                    tokio::select! {
                        result = &mut actor => result.unwrap(),
                        _ = stopped => {
                            let _ = shutdown.send(Command::Shutdown).await;
                            actor.await.unwrap();
                        }
                    }
                    coordinator.shutdown();
                    let _ = server_stop.send(());
                    tokio::time::timeout(Duration::from_secs(5), server)
                        .await
                        .unwrap()
                        .unwrap();
                });
                Ok(())
            })
            .unwrap();
        let endpoint = startup.recv_timeout(Duration::from_secs(5)).unwrap();
        let driver = h.driver.clone();
        let selection = h.selection.clone();
        let mut close = SessionClose::new(stop, move || {
            driver.retire()?;
            selection.lock().unwrap().clear()
        });
        let ui = h.ui.clone();
        close.cancel_before_stop(move || ui.shutdown());
        close.attach(worker);
        Self {
            root,
            store,
            endpoint,
            sender,
            state,
            close,
            picker,
        }
    }
    pub(super) fn tick(&mut self, h: &Harness, bridge: bool) -> Snapshot {
        if bridge {
            h.driver.pump();
        }
        let state = self.state.borrow_and_update().clone();
        crate::render(&h.app, state.clone());
        h.render_playback();
        state
    }
    pub(super) async fn wait(
        &mut self,
        h: &Harness,
        ready: impl Fn(&Snapshot) -> bool,
    ) -> Snapshot {
        let mut last = Snapshot::default();
        until(|| {
            last = self.tick(h, true);
            ready(&last)
        })
        .await;
        last
    }
    pub(super) fn create(&self, h: &Harness) {
        h.app.invoke_create_room(
            self.endpoint.clone().into(),
            "Synthetic native owner".into(),
            "Owned actor/UI room".into(),
        );
    }
    pub(super) async fn connected(&mut self, h: &Harness) -> Snapshot {
        let s = self
            .wait(h, |s| s.connected && !s.busy && s.session_open)
            .await;
        assert!(h.app.get_connected() && h.app.get_source_choice_locked());
        assert!(h.selection.lock().unwrap().locked());
        s
    }
    pub(super) async fn media(&mut self, h: &Harness, starts: usize, outputs: usize) {
        use std::sync::atomic::Ordering;
        h.app.invoke_toggle_playback();
        until(|| {
            self.tick(h, true);
            h.driver.capture_starts.load(Ordering::Acquire) == starts
                && h.outputs.load(Ordering::Acquire) == outputs
                && h.app.get_playback_enabled()
                && h.app
                    .get_playback_status()
                    .starts_with("Audioausgabe aktiv")
        })
        .await;
    }
    pub(super) async fn disconnected(&mut self, h: &Harness) -> Snapshot {
        let s = self
            .wait(h, |s| !s.connected && !s.busy && !s.session_open)
            .await;
        assert!(!h.app.get_connected() && !h.app.get_source_choice_locked());
        assert!(!h.selection.lock().unwrap().locked());
        s
    }
    pub(super) fn identity(&self, s: &Snapshot) -> Identity {
        let key = s.active.as_ref().unwrap().key.clone();
        let participant = s.participant_id.unwrap();
        let path = self
            .root
            .path()
            .join("profiles/default/rooms")
            .join(format!("{key}.json"));
        let bytes = fs::read(&path).unwrap();
        let lock = File::options()
            .read(true)
            .write(true)
            .open(
                self.root
                    .path()
                    .join("locks")
                    .join(format!("{key}-{participant}.lock")),
            )
            .unwrap();
        Identity {
            key,
            participant,
            path,
            bytes,
            lock,
        }
    }
    pub(super) fn no_originals(&self) {
        assert_eq!(self.store.list().unwrap().rooms.len(), 1);
        assert!(!self.root.path().join("originals").exists());
        assert!(!self.root.path().join("archive").exists());
    }
    pub(super) async fn finish(&mut self, h: &Harness) {
        self.picker.shutdown();
        self.close.request();
        until(|| {
            h.driver.pump();
            self.close.poll()
        })
        .await;
        self.close.result().unwrap();
        let e = self.close.evidence();
        assert!(e.worker_joined && e.selections_retired && e.stop_sent);
        h.finish();
    }
}
pub(super) struct Identity {
    pub(super) key: String,
    participant: uuid::Uuid,
    path: PathBuf,
    bytes: Vec<u8>,
    lock: File,
}
impl Identity {
    pub(super) fn held(&self) {
        assert!(matches!(
            self.lock.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        self.unchanged();
    }
    pub(super) fn free(&self) {
        self.lock.try_lock().unwrap();
        self.lock.unlock().unwrap();
        self.unchanged();
    }
    fn unchanged(&self) {
        assert_eq!(fs::read(&self.path).unwrap(), self.bytes);
    }
    pub(super) fn resumed(&self, s: &Snapshot) {
        assert_eq!(s.active.as_ref().unwrap().key, self.key);
        assert_eq!(s.participant_id, Some(self.participant));
        self.held();
    }
}
