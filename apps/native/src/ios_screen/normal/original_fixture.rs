//! Own loopback room/normal recorder and synthetic original SDK/consumer.
use super::*;
use crate::ios_screen::{
    Backend, Callbacks,
    frames::{
        Chroma, Key, Meta, Orientation, Tag, Time, VIDEO,
        ordered::Frame,
        pixels::{Info, Pixel},
    },
    original::{
        owner::{MainOwner, Owner as BoundOwner},
        scope::Scope as OriginalScope,
        worker::Consumer,
    },
};
use localtake_native_core::{Command, Snapshot, Store, live::Screen, recording};
use localtake_server::{
    coordinator::{Config, Coordinator},
    http::router,
};
use std::{
    fs::{self, File},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
    time::Instant,
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};

pub(super) const PLAN: Plan = Plan {
    width: 4,
    height: 4,
};
pub(super) const WAIT: Duration = Duration::from_secs(5);
#[derive(Default)]
pub(super) struct Gate {
    open: Mutex<bool>,
    changed: Condvar,
    pub entered: AtomicBool,
}
impl Gate {
    pub fn wait(&self) {
        self.entered.store(true, Ordering::SeqCst);
        let (ready, _) = self
            .changed
            .wait_timeout_while(self.open.lock().unwrap(), WAIT, |open| !*open)
            .unwrap();
        assert!(*ready, "new synthetic original gate timeout");
    }
    pub fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }
}
#[derive(Default)]
pub(super) struct Probe {
    pub start: Gate,
    pub drop_gate: Gate,
    pub hold_drop: AtomicBool,
    pub created: AtomicUsize,
    pub frames: AtomicUsize,
    pub drops: AtomicUsize,
    pub fail_finish: AtomicBool,
    pub calls: Mutex<Vec<(&'static str, ThreadId)>>,
    pub finished: Mutex<Option<Result<()>>>,
}
impl Probe {
    fn call(&self, stage: &'static str) {
        self.calls
            .lock()
            .unwrap()
            .push((stage, thread::current().id()));
    }
    pub fn joined(&self, expected_frames: usize) {
        assert_eq!(self.created.load(Ordering::SeqCst), 1);
        assert_eq!(self.frames.load(Ordering::SeqCst), expected_frames);
        assert_eq!(self.drops.load(Ordering::SeqCst), 1);
        let calls = self.calls.lock().unwrap();
        let id = calls[0].1;
        assert_ne!(id, thread::current().id());
        assert!(calls.iter().all(|(_, on)| *on == id));
        assert_eq!(calls.last().unwrap().0, "drop-return");
    }
}
struct SyntheticConsumer {
    probe: Arc<Probe>,
    local: Rc<()>,
}
impl Consumer for SyntheticConsumer {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        assert_eq!(Rc::strong_count(&self.local), 1);
        self.probe.call("frame");
        assert_eq!(frame.bytes(), &[31; 24]);
        assert_eq!(frame.plan(), PLAN);
        assert_eq!(frame.sequence(), 1);
        let meta = frame.meta();
        assert_eq!(
            (
                meta.pts.value,
                meta.pts.scale,
                meta.pts.flags,
                meta.pts.epoch
            ),
            (1_000_000, 1_000_000, 1, 0)
        );
        assert_eq!(
            (meta.duration.value, meta.duration.scale),
            (33_000, 1_000_000)
        );
        assert_eq!(meta.orientation, Orientation::Exif(6));
        assert_eq!(frame.chroma(), Chroma::Center);
        assert_eq!(
            frame.color(),
            crate::video_source::Color::Bt709Limited(crate::video_source::Transfer::Srgb)
        );
        self.probe.frames.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        self.probe.call("finish");
        *self.probe.finished.lock().unwrap() = Some(input);
        if self.probe.fail_finish.load(Ordering::SeqCst) {
            Err(Error::Format)
        } else {
            Ok(())
        }
    }
}
impl Drop for SyntheticConsumer {
    fn drop(&mut self) {
        self.probe.call("drop-enter");
        if self.probe.hold_drop.load(Ordering::SeqCst) {
            self.probe.drop_gate.wait();
        }
        self.probe.drops.fetch_add(1, Ordering::SeqCst);
        self.probe.call("drop-return");
    }
}
#[derive(Default)]
pub(super) struct Control {
    callbacks: Mutex<Option<Callbacks>>,
    stop: Mutex<Option<Callbacks>>,
    pub auto_start: AtomicBool,
    pub opens: AtomicUsize,
    pub drops: AtomicUsize,
    pub touched_after_hook: AtomicUsize,
    pub preflight: AtomicBool,
}
struct Sdk {
    control: Arc<Control>,
    hook: Option<Box<dyn FnOnce()>>,
}
impl Backend for Sdk {
    fn start(&mut self, callbacks: Callbacks) -> Result<()> {
        self.control.opens.fetch_add(1, Ordering::SeqCst);
        if self.control.preflight.load(Ordering::SeqCst) {
            return Err(Error::Unavailable);
        }
        *self.control.callbacks.lock().unwrap() = Some(callbacks.clone());
        if let Some(hook) = self.hook.take() {
            hook();
            // Reentrant close has happened before source attachment. Neither
            // a late start ack nor a video callback may touch borrowed pixels.
            callbacks.started(Ok(()));
            assert!(!callbacks.sample(0, false, || {
                self.control
                    .touched_after_hook
                    .fetch_add(1, Ordering::SeqCst);
                Err(Error::Format)
            }));
        } else if self.control.auto_start.load(Ordering::SeqCst) {
            callbacks.started(Ok(()));
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, callbacks: Callbacks) {
        *self.control.stop.lock().unwrap() = Some(callbacks);
    }
}
impl Drop for Sdk {
    fn drop(&mut self) {
        self.control.drops.fetch_add(1, Ordering::SeqCst);
    }
}
struct Pixels([u8; 24]);
// SAFETY: Fixed owned packed NV12 extents live unchanged through unlock.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        Info {
            format: VIDEO,
            width: 4,
            height: 4,
            planes: 2,
            y_width: 4,
            y_height: 4,
            uv_width: 2,
            uv_height: 2,
            y_stride: 4,
            uv_stride: 4,
            bytes: 24,
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        unsafe { self.0.as_ptr().add(if index == 0 { 0 } else { 16 }) }
    }
    fn tag(&self, key: Key) -> Tag {
        match key {
            Key::Transfer => Tag::Srgb,
            _ => Tag::Bt709,
        }
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
fn meta() -> Meta {
    Meta {
        pts: Time {
            value: 1_000_000,
            scale: 1_000_000,
            flags: 1,
            epoch: 0,
        },
        duration: Time {
            value: 33_000,
            scale: 1_000_000,
            flags: 1,
            epoch: 0,
        },
        received: Instant::now(),
        orientation: Orientation::Exif(6),
    }
}
impl Control {
    pub fn cb(&self) -> Callbacks {
        self.callbacks.lock().unwrap().as_ref().unwrap().clone()
    }
    pub fn frame(&self) -> bool {
        let cb = self.cb();
        cb.sample(0, false, || cb.copy_ordered(meta(), &Pixels([31; 24])))
    }
    pub fn held_frame(self: &Arc<Self>, gate: Arc<Gate>) -> thread::JoinHandle<bool> {
        let cb = self.cb();
        thread::spawn(move || {
            cb.sample(0, false, || {
                gate.wait();
                cb.copy_ordered(meta(), &Pixels([31; 24]))
            })
        })
    }
    pub fn start_ack(&self) {
        self.cb().started(Ok(()));
    }
    pub fn stop_pending(&self) -> bool {
        self.stop.lock().unwrap().is_some()
    }
    pub fn stop_ack(&self) {
        self.stop.lock().unwrap().as_ref().unwrap().stopped(Ok(()));
    }
    pub fn open(
        self: &Arc<Self>,
        scope: &OriginalScope,
        probe: Arc<Probe>,
        sdk_gate: Arc<AtomicBool>,
        gate: Arc<AtomicBool>,
        hook: Option<Box<dyn FnOnce()>>,
        wake: crate::ios_screen::Wake,
    ) -> Result<Box<dyn MainOwner>> {
        BoundOwner::start_bound(
            scope,
            PLAN,
            sdk_gate,
            gate,
            Sdk {
                control: self.clone(),
                hook,
            },
            wake,
            move || {
                probe.start.wait();
                probe.call("create");
                probe.created.fetch_add(1, Ordering::SeqCst);
                Ok(SyntheticConsumer {
                    probe,
                    local: Rc::new(()),
                })
            },
        )
        .map(|owner| Box::new(owner) as Box<dyn MainOwner>)
    }
}

pub(super) struct Room {
    pub root: tempfile::TempDir,
    pub selection: Selection,
    pub lifecycle: Lifecycle,
    pub main: Service<super::super::lifecycle_fixture::FakeCapture>,
    pub commands: mpsc::Sender<Command>,
    pub state: watch::Receiver<Snapshot>,
    pub observed: watch::Receiver<Option<(usize, Instant, Screen)>>,
    pub count: Arc<AtomicUsize>,
    pub actor: Option<JoinHandle<()>>,
    server: Option<JoinHandle<()>>,
    server_stop: Option<oneshot::Sender<()>>,
    pub key: String,
    pub participant: uuid::Uuid,
    room_path: PathBuf,
    bytes: Vec<u8>,
    lock: File,
    pub sdk_gate: Arc<AtomicBool>,
    pub gate: Arc<AtomicBool>,
}
impl Room {
    pub async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let store =
            Arc::new(Store::open(base.join("profiles/default"), base.join("locks")).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let coordinator = Coordinator::new(Config::new("o".repeat(64), endpoint.clone())).unwrap();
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
        let (seen, observed) = watch::channel(None);
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let factory: recording::Factory = Arc::new(move |scope| {
            let pin = (
                counter.fetch_add(1, Ordering::SeqCst) + 1,
                scope.origin,
                scope.screen.clone(),
            );
            let recorder = normal(scope);
            seen.send_replace(Some(pin));
            recorder
        });
        let (commands, receiver) = mpsc::channel(16);
        let (updates, mut state) = watch::channel(Snapshot::default());
        let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
            store,
            receiver,
            updates,
            factory,
            None,
            lifecycle.clone(),
        ));
        commands
            .send(Command::Create {
                server: endpoint,
                name: "Synthetic original barrier".into(),
                room_name: "Own loopback original".into(),
            })
            .await
            .unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                if state.borrow().connected && !state.borrow().busy && observed.borrow().is_some() {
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
        let room_path = base
            .join("profiles/default/rooms")
            .join(format!("{key}.json"));
        let bytes = fs::read(&room_path).unwrap();
        let lock = File::options()
            .read(true)
            .write(true)
            .open(base.join("locks").join(format!("{key}-{participant}.lock")))
            .unwrap();
        let room = Self {
            root,
            selection,
            lifecycle,
            main,
            commands,
            state,
            observed,
            count,
            actor: Some(actor),
            server: Some(server),
            server_stop: Some(server_stop),
            key,
            participant,
            room_path,
            bytes,
            lock,
            sdk_gate: Default::default(),
            gate: Default::default(),
        };
        room.held();
        room
    }
    pub fn lease(&self) -> Lease {
        self.selection.lock().unwrap().ios_screen_room().unwrap()
    }
    pub fn held(&self) {
        assert!(matches!(
            self.lock.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        assert_eq!(fs::read(&self.room_path).unwrap(), self.bytes);
    }
    pub fn free(&self) {
        self.lock.try_lock().unwrap();
        self.lock.unlock().unwrap();
        assert_eq!(fs::read(&self.room_path).unwrap(), self.bytes);
    }
    pub fn open(&mut self, control: &Arc<Control>, probe: Arc<Probe>) -> OriginalScope {
        let room = self.main.prepare_original(PLAN).unwrap();
        let scope = room.original();
        assert_eq!(scope.origin(), self.observed.borrow().as_ref().unwrap().1);
        let result = control.open(
            &scope,
            probe,
            self.sdk_gate.clone(),
            self.gate.clone(),
            None,
            Arc::new(|| {}),
        );
        self.main.original_started(room, result).unwrap();
        scope
    }
    pub async fn until(&mut self, mut ready: impl FnMut(&Self) -> bool) {
        tokio::time::timeout(WAIT, async {
            loop {
                self.main.poll();
                if ready(self) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("new original actor deadline");
    }
    pub async fn finish(
        mut self,
        control: &Control,
        scope: &OriginalScope,
        probe: &Probe,
        expected_frames: usize,
    ) {
        self.commands.send(Command::Shutdown).await.unwrap();
        self.until(|_| control.stop_pending()).await;
        control.stop_ack();
        self.until(|r| scope.ended() && r.actor.as_ref().unwrap().is_finished())
            .await;
        tokio::time::timeout(WAIT, self.actor.take().unwrap())
            .await
            .unwrap()
            .unwrap();
        probe.joined(expected_frames);
        assert_eq!(control.drops.load(Ordering::SeqCst), 1);
        assert!(!self.gate.load(Ordering::SeqCst) && !self.sdk_gate.load(Ordering::SeqCst));
        assert!(!self.selection.lock().unwrap().locked());
        self.free();
        self.stop_server().await;
    }
    pub async fn stop_server(&mut self) {
        self.server_stop.take().unwrap().send(()).unwrap();
        tokio::time::timeout(WAIT, self.server.take().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert!(!self.root.path().join("profiles/default/local").exists());
    }
}
