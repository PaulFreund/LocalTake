//! Actual normal actor/recorder lifecycle and identity retention, with the
//! existing synthetic SDK callbacks/pixels/codec. No OS suspend or Apple SDK.
use super::{lifecycle_fixture::*, *};
use crate::video_encoder::macos::ios_screen::fixture::{Factory, Gate};
use localtake_native_core::{Command, Snapshot, Store, live::Screen, recording};
use localtake_server::{
    coordinator::{Config, Coordinator},
    http::router,
};
use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};

#[derive(Clone)]
struct Observed {
    number: usize,
    origin: Instant,
    screen: Screen,
}
struct Room {
    _root: tempfile::TempDir,
    _store: Arc<Store>,
    main: Service<FakeCapture>,
    selection: Selection,
    lifecycle: Lifecycle,
    commands: mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
    scopes: watch::Receiver<Option<Observed>>,
    count: Arc<AtomicUsize>,
    occupied: Arc<AtomicBool>,
    actor: Option<JoinHandle<()>>,
    server: Option<JoinHandle<()>>,
    server_stop: Option<oneshot::Sender<()>>,
    key: String,
    participant: uuid::Uuid,
    room_file: PathBuf,
    room_bytes: Vec<u8>,
    lock: File,
}
impl Room {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let store =
            Arc::new(Store::open(base.join("profiles/default"), base.join("locks")).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let coordinator = Coordinator::new(Config::new("l".repeat(64), endpoint.clone())).unwrap();
        let (server_stop, stopped) = oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, router(coordinator))
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
                .unwrap();
        });
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let main = Service::new(selection.clone(), lifecycle.clone()).unwrap();
        let normal = crate::media_recorder::factory(selection.clone(), None);
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let (scope_sender, scopes) = watch::channel(None);
        let factory: recording::Factory = Arc::new(move |scope| {
            let observed = Observed {
                number: counter.fetch_add(1, Ordering::SeqCst) + 1,
                origin: scope.origin,
                screen: scope.screen.clone(),
            };
            let recorder = normal(scope);
            scope_sender.send_replace(Some(observed));
            recorder
        });
        let (commands, receiver) = mpsc::channel(16);
        let (updates, mut state) = watch::channel(Snapshot::default());
        let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
            store.clone(),
            receiver,
            updates,
            factory,
            None,
            lifecycle.clone(),
        ));
        commands
            .send(Command::Create {
                server: endpoint,
                name: "Synthetic lifecycle screen owner".into(),
                room_name: "Own loopback lifecycle".into(),
            })
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if state.borrow().connected && !state.borrow().busy && scopes.borrow().is_some() {
                    break;
                }
                state.changed().await.unwrap();
            }
        })
        .await
        .unwrap();
        let connected = state.borrow().clone();
        let key = connected.active.unwrap().key;
        let participant = connected.participant_id.unwrap();
        let room_file = base
            .join("profiles/default/rooms")
            .join(format!("{key}.json"));
        let room_bytes = fs::read(&room_file).unwrap();
        let lock = File::options()
            .read(true)
            .write(true)
            .open(base.join("locks").join(format!("{key}-{participant}.lock")))
            .unwrap();
        let room = Self {
            _root: root,
            _store: store,
            main,
            selection,
            lifecycle,
            commands,
            state,
            scopes,
            count,
            occupied: Arc::new(AtomicBool::new(false)),
            actor: Some(actor),
            server: Some(server),
            server_stop: Some(server_stop),
            key,
            participant,
            room_file,
            room_bytes,
            lock,
        };
        room.held();
        assert_eq!(room.count.load(Ordering::SeqCst), 1);
        room
    }
    fn lease(&self) -> Lease {
        self.selection.lock().unwrap().ios_screen_room().unwrap()
    }
    fn observed(&self) -> Observed {
        self.scopes.borrow().clone().unwrap()
    }
    fn held(&self) {
        assert!(matches!(
            self.lock.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        assert_eq!(fs::read(&self.room_file).unwrap(), self.room_bytes);
    }
    fn free(&self) {
        self.lock.try_lock().unwrap();
        self.lock.unlock().unwrap();
        assert_eq!(fs::read(&self.room_file).unwrap(), self.room_bytes);
    }
    fn open(&mut self, control: &Arc<Control>, factory: Factory) -> Lease {
        let lease = self.main.prepare(PLAN, settings()).unwrap();
        assert_eq!(lease.origin(), self.observed().origin);
        let c = control.clone();
        let result = Owner::start(
            &lease,
            PLAN,
            settings(),
            self.occupied.clone(),
            move |a, b, fps| c.open(a, b, fps),
            factory,
        );
        self.main.started(lease.clone(), result).unwrap();
        lease
    }
    async fn until(&mut self, mut ready: impl FnMut(&Self) -> bool) {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                self.main.poll();
                if ready(self) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("new iOS normal lifecycle deadline");
    }
    async fn reject(&mut self, command: Command) {
        self.state.borrow_and_update();
        self.commands.send(command).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), self.state.changed())
            .await
            .unwrap()
            .unwrap();
        let state = self.state.borrow();
        assert!(state.error.contains("Systemunterbrechung"));
        assert!(
            state.lifecycle.reopen_required
                && !state.session_open
                && !state.connected
                && !state.busy
        );
        assert_eq!(self.count.load(Ordering::SeqCst), 1);
        assert!(self.main.active.is_none());
        drop(state);
        self.free();
    }
    async fn reopen(&mut self, old: &Lease) -> Lease {
        self.reject(Command::Resume {
            key: self.key.clone(),
        })
        .await;
        for generation in [0, 2] {
            self.reject(Command::ConfirmLifecycle {
                generation,
                command: Box::new(Command::Resume {
                    key: self.key.clone(),
                }),
            })
            .await;
        }
        assert!(old.ended());
        assert!(!self.occupied.load(Ordering::SeqCst));
        self.commands
            .send(Command::ConfirmLifecycle {
                generation: 1,
                command: Box::new(Command::Resume {
                    key: self.key.clone(),
                }),
            })
            .await
            .unwrap();
        self.until(|r| {
            r.state.borrow().connected
                && !r.state.borrow().busy
                && !r.state.borrow().lifecycle.reopen_required
                && r.count.load(Ordering::SeqCst) == 2
        })
        .await;
        let state = self.state.borrow();
        assert_eq!(state.active.as_ref().unwrap().key, self.key);
        assert_eq!(state.participant_id, Some(self.participant));
        assert_eq!(state.lifecycle.generation, 1);
        drop(state);
        self.held();
        let observed = self.observed();
        let fresh = self.lease();
        assert_eq!(observed.number, 2);
        assert_eq!(fresh.origin(), observed.origin);
        assert!(!fresh.is(old));
        assert_eq!(fresh.progress(), Phase::Starting);
        assert_eq!(fresh.stats().attempted_frames, 0);
        assert!(!observed.screen.state().enabled && !observed.screen.state().active);
        assert!(self.main.active.is_none() && self.main.opening.is_none());
        assert!(self.selection.lock().unwrap().locked());
        fresh
    }
    async fn finish(mut self, sdk: &Control, lease: &Lease, factory: &Factory) {
        self.commands.send(Command::Shutdown).await.unwrap();
        self.until(|_| sdk.stop_pending()).await;
        sdk.stop_ack();
        self.until(|r| lease.ended() && r.actor.as_ref().unwrap().is_finished())
            .await;
        tokio::time::timeout(Duration::from_secs(5), self.actor.take().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(sdk.drops.load(Ordering::SeqCst), 1);
        assert_eq!(factory.0.lock().unwrap().drops, 1);
        assert!(!self.occupied.load(Ordering::SeqCst));
        assert!(!self.selection.lock().unwrap().locked());
        assert_eq!(self.count.load(Ordering::SeqCst), 2);
        self.free();
        self.server_stop.take().unwrap().send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), self.server.take().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert!(!self._root.path().join("profiles/default/local").exists());
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        let _ = self.commands.try_send(Command::Shutdown);
        if let Some(stop) = self.server_stop.take() {
            let _ = stop.send(());
        }
    }
}
struct ReleaseGate(Arc<Gate>);
impl Drop for ReleaseGate {
    fn drop(&mut self) {
        self.0.open();
    }
}

async fn fresh_explicit_attempt(mut room: Room, old: Lease, old_sdk: Arc<Control>) {
    let fresh = room.reopen(&old).await;
    // Authentication opens a new inert recorder scope, never another capture.
    assert_eq!(old_sdk.opens.load(Ordering::SeqCst), 1);
    let sdk = Arc::new(Control::default());
    sdk.auto_start.store(true, Ordering::SeqCst);
    assert_eq!(sdk.opens.load(Ordering::SeqCst), 0);
    let factory = Factory::default();
    let started = room.open(&sdk, factory.clone());
    assert!(started.is(&fresh));
    assert!(sdk.frame());
    room.until(|_| fresh.stats().attempted_frames > 0).await;
    assert!(room.observed().screen.state().active);
    // Late callbacks and the old close handle keep their old owners/screen.
    old.request_close();
    old_sdk.start_ack();
    old_sdk.stop_ack();
    assert!(!old_sdk.frame());
    room.main.poll();
    assert!(room.observed().screen.state().enabled && room.observed().screen.state().active);
    assert!(!sdk.stop_pending());
    assert_eq!(sdk.opens.load(Ordering::SeqCst), 1);
    assert_eq!(old_sdk.opens.load(Ordering::SeqCst), 1);
    room.held();
    room.finish(&sdk, &fresh, &factory).await;
}

#[tokio::test(flavor = "current_thread")]
async fn actual_actor_brief_interrupt_holds_identity_through_encoder_destructor_then_requires_fresh_confirmed_scope()
 {
    let mut room = Room::new().await;
    let sdk = Arc::new(Control::default());
    sdk.auto_start.store(true, Ordering::SeqCst);
    let factory = Factory::default();
    let gate = Arc::new(Gate::default());
    let release = ReleaseGate(gate.clone());
    factory.0.lock().unwrap().block_drop = Some(gate.clone());
    let old = room.open(&sdk, factory.clone());
    assert!(sdk.frame());
    room.until(|_| old.stats().attempted_frames > 0).await;
    room.lifecycle.suspend();
    room.lifecycle.resume(); // generation must latch
    room.until(|r| {
        r.state.borrow().lifecycle.generation == 1 && r.state.borrow().busy && sdk.stop_pending()
    })
    .await;
    sdk.stop_ack();
    room.until(|_| sdk.drops.load(Ordering::SeqCst) == 1 && gate.entered())
        .await;
    assert!(!old.ended() && room.occupied.load(Ordering::SeqCst));
    assert!(room.selection.lock().unwrap().locked());
    assert_eq!(room.main.prepare(PLAN, settings()).err(), Some(Error::Busy));
    assert!(!sdk.frame());
    room.held();
    assert_eq!(room.count.load(Ordering::SeqCst), 1);
    gate.open();
    room.until(|r| {
        old.ended()
            && !r.state.borrow().busy
            && !r.state.borrow().connected
            && r.state.borrow().lifecycle.reopen_required
    })
    .await;
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(!room.state.borrow().lifecycle.suspended);
    room.free();
    drop(release);
    fresh_explicit_attempt(room, old, sdk).await;
}

#[tokio::test(flavor = "current_thread")]
async fn actual_actor_interrupt_during_pending_sdk_start_waits_for_both_acks_and_current_resume_confirmation()
 {
    let mut room = Room::new().await;
    let sdk = Arc::new(Control::default());
    let factory = Factory::default();
    let old = room.open(&sdk, factory.clone());
    room.lifecycle.suspend();
    room.until(|r| {
        r.state.borrow().lifecycle.generation == 1
            && r.state.borrow().lifecycle.suspended
            && r.state.borrow().busy
    })
    .await;
    assert!(!sdk.stop_pending() && !old.ended());
    assert_eq!(sdk.drops.load(Ordering::SeqCst), 0);
    assert!(room.occupied.load(Ordering::SeqCst));
    assert_eq!(room.main.prepare(PLAN, settings()).err(), Some(Error::Busy));
    assert_eq!(factory.0.lock().unwrap().creates, 0);
    room.held();
    sdk.start_ack();
    room.until(|_| sdk.stop_pending()).await;
    assert!(!old.ended());
    room.held();
    sdk.stop_ack();
    room.until(|r| {
        old.ended()
            && !r.state.borrow().busy
            && !r.state.borrow().connected
            && r.state.borrow().lifecycle.reopen_required
    })
    .await;
    assert_eq!(sdk.drops.load(Ordering::SeqCst), 1);
    assert_eq!(factory.0.lock().unwrap().creates, 0);
    assert_eq!(factory.0.lock().unwrap().drops, 0);
    assert!(!room.occupied.load(Ordering::SeqCst));
    room.free();
    room.reject(Command::ConfirmLifecycle {
        generation: 1,
        command: Box::new(Command::Resume {
            key: room.key.clone(),
        }),
    })
    .await;
    room.lifecycle.resume();
    room.until(|r| {
        !r.state.borrow().lifecycle.suspended && r.state.borrow().lifecycle.reopen_required
    })
    .await;
    assert_eq!(room.count.load(Ordering::SeqCst), 1);
    fresh_explicit_attempt(room, old, sdk).await;
}
