//! Real common actor/coordinator/store/identity lease; synthetic scene events
//! and a deliberately held Rust media owner. No UIKit, capture or audio output.
use super::*;
use localtake_native_core::{
    Command, Snapshot, Store,
    playback::{Audio, Port},
};
use localtake_server::{
    coordinator::{Config, Coordinator},
    http::router,
};
use std::{
    fs::{self, File},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{Notify, mpsc, oneshot, watch},
    time::timeout,
};

async fn wait(
    state: &mut watch::Receiver<Snapshot>,
    predicate: impl Fn(&Snapshot) -> bool,
) -> Snapshot {
    timeout(Duration::from_secs(5), async {
        loop {
            let value = state.borrow_and_update().clone();
            if predicate(&value) {
                return value;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("owned iOS gate room deadline")
}
struct Release(Option<oneshot::Sender<()>>);
impl Drop for Release {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

#[tokio::test]
async fn scene_interruption_holds_actual_identity_until_media_join_then_requires_explicit_resume() {
    let own = tempfile::tempdir().unwrap();
    let base =
        crate::ios_storage::below_support(&own.path().join("Library/Application Support")).unwrap();
    let store = Arc::new(Store::open(base.join("profiles/default"), base.join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = Coordinator::new(Config::new("s".repeat(64), endpoint.clone())).unwrap();
    let (server_stop, server_stopped) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, router(coordinator))
            .with_graceful_shutdown(async {
                let _ = server_stopped.await;
            })
            .await
            .unwrap();
    });
    let (signal, _owner, callback) = setup();
    let (sender, commands) = mpsc::channel(16);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let (released, release_rx) = oneshot::channel();
    let mut release = Release(Some(released));
    let held = Arc::new(Mutex::new(Some(release_rx)));
    let closing = Arc::new(Notify::new());
    let entered = closing.clone();
    let joined = Arc::new(AtomicBool::new(false));
    let joined_owner = joined.clone();
    let factories = Arc::new(AtomicUsize::new(0));
    let factory_count = factories.clone();
    let playback = Arc::new(move || {
        factory_count.fetch_add(1, Ordering::SeqCst);
        let release = held.lock().unwrap().take();
        let closing = entered.clone();
        let joined = joined_owner.clone();
        Port::spawn(Audio::default(), move |_, mut stop| async move {
            let child = release.map(|release| {
                std::thread::spawn(move || {
                    let _ = release.blocking_recv();
                })
            });
            while !*stop.borrow_and_update() {
                if stop.changed().await.is_err() {
                    break;
                }
            }
            if let Some(child) = child {
                closing.notify_one();
                tokio::task::spawn_blocking(move || child.join().unwrap())
                    .await
                    .unwrap();
                joined.store(true, Ordering::SeqCst);
            }
        })
    });
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store.clone(),
        commands,
        updates,
        crate::media_recorder::factory(Default::default(), None),
        Some(playback),
        signal,
    ));
    wait(&mut state, |s| s.lifecycle.suspended).await;
    let create = || Command::Create {
        server: endpoint.clone(),
        name: "Synthetic scene owner".into(),
        room_name: "Owned iOS lifecycle fixture".into(),
    };
    sender.send(create()).await.unwrap();
    wait(&mut state, |s| !s.error.is_empty()).await;
    assert!(store.list().unwrap().rooms.is_empty());
    assert_eq!(factories.load(Ordering::SeqCst), 0);
    let scene = callback.connected().unwrap();
    callback.active(scene);
    let first = wait(&mut state, |s| !s.lifecycle.suspended).await;
    assert_eq!(first.lifecycle.generation, 0);
    assert!(!first.lifecycle.reopen_required);
    sender.send(create()).await.unwrap();
    let connected = wait(&mut state, |s| s.connected && !s.busy).await;
    let key = connected.active.unwrap().key;
    let participant = connected.participant_id.unwrap();
    let room_file = base
        .join("profiles/default/rooms")
        .join(format!("{key}.json"));
    let bytes = fs::read(&room_file).unwrap();
    let lock_path = base.join("locks").join(format!("{key}-{participant}.lock"));
    let lock = File::options()
        .read(true)
        .write(true)
        .open(lock_path)
        .unwrap();
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    callback.inactive(scene);
    callback.active(scene);
    timeout(Duration::from_secs(5), closing.notified())
        .await
        .unwrap();
    assert!(!joined.load(Ordering::SeqCst));
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    assert_eq!(fs::read(&room_file).unwrap(), bytes);
    assert_eq!(factories.load(Ordering::SeqCst), 1);
    release.0.take().unwrap().send(()).unwrap();
    let closed = wait(&mut state, |s| {
        !s.connected && !s.busy && s.lifecycle.reopen_required && s.lifecycle.generation == 1
    })
    .await;
    assert!(!closed.lifecycle.suspended);
    assert!(joined.load(Ordering::SeqCst));
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(factories.load(Ordering::SeqCst), 1);
    assert_eq!(store.list().unwrap().rooms.len(), 1);
    assert_eq!(fs::read(&room_file).unwrap(), bytes);
    assert!(!base.join("originals").exists());
    sender
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    let resumed = wait(&mut state, |s| {
        s.connected && !s.busy && !s.lifecycle.reopen_required
    })
    .await;
    assert_eq!(resumed.active.unwrap().key, key);
    assert_eq!(resumed.participant_id, Some(participant));
    assert_eq!(factories.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read(&room_file).unwrap(), bytes);
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(5), actor)
        .await
        .unwrap()
        .unwrap();
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(fs::read(&room_file).unwrap(), bytes);
    let _ = server_stop.send(());
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
}
