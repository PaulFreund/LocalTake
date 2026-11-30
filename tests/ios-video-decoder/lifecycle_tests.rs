//! Actual room actor, store, identity lease and shared Apple Codec/receive owner;
//! synthetic lifecycle signal and codec session, never UIKit or VideoToolbox.
use super::*;
use localtake_native_core::{Command, Lifecycle, Snapshot, Store};
use localtake_server::{
    coordinator::{Config, Coordinator},
    http::router,
};
use std::fs::{self, File};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot, watch},
    time::timeout,
};

async fn state_when(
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
    .expect("owned Apple receive lifecycle deadline")
}

async fn lifecycle_case(screen: bool) {
    let own = tempfile::tempdir().unwrap();
    let base = own.path();
    let store = Arc::new(Store::open(base.join("profiles/default"), base.join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = Coordinator::new(Config::new("q".repeat(64), endpoint.clone())).unwrap();
    let (server_stop, stopped) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, router(coordinator))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
    });
    let lifecycle = Lifecycle::initially_suspended();
    let control = lifecycle.clone();
    let codec_state = Arc::new(Mutex::new(State::default()));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    codec_state.lock().unwrap().drop_gate = Some(gate.clone());
    let release = Release(gate);
    let video = Arc::new(Mutex::new(None::<port::Video>));
    let camera_controls = super::super::super::Controls::default();
    let screen_controls = super::super::super::ScreenControls::default();
    let factories = Arc::new(AtomicUsize::new(0));
    let video_copy = video.clone();
    let codec_copy = codec_state.clone();
    let camera_copy = camera_controls.clone();
    let screen_copy = screen_controls.clone();
    let factory_count = factories.clone();
    let playback = Arc::new(move || {
        factory_count.fetch_add(1, Ordering::SeqCst);
        let state = codec_copy.clone();
        let backend: super::super::super::Backend =
            Arc::new(move || Ok(Box::new(Codec::with_session(Fake(state.clone())))));
        let audio = crate::playback::factory_with(
            Default::default(),
            Arc::new(|_| panic!("muted synthetic output")),
        );
        let room = if screen {
            super::super::super::attach_screen_with(audio, screen_copy.clone(), backend)()
        } else {
            super::super::super::attach_with(audio, camera_copy.clone(), backend)()
        };
        *video_copy.lock().unwrap() = Some(if screen {
            (*room.screen).clone()
        } else {
            room.video.clone()
        });
        room
    });
    let (sender, commands) = mpsc::channel(16);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store.clone(),
        commands,
        updates,
        crate::media_recorder::factory(Default::default(), None),
        Some(playback),
        lifecycle,
    ));
    state_when(&mut state, |s| s.lifecycle.suspended).await;
    assert_eq!(factories.load(Ordering::SeqCst), 0);
    control.resume();
    state_when(&mut state, |s| !s.lifecycle.suspended).await;
    sender
        .send(Command::Create {
            server: endpoint,
            name: "Synthetic Apple receiver".into(),
            room_name: "Owned receive lifecycle".into(),
        })
        .await
        .unwrap();
    let connected = state_when(&mut state, |s| s.connected && !s.busy).await;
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
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    let port = video.lock().unwrap().clone().unwrap();
    let source = port.source(uuid::Uuid::new_v4()).unwrap();
    let first = unit(true, 700);
    timeout(Duration::from_secs(5), async {
        // submit is deliberately nonblocking. Keep admission and publication
        // inside the same existing deadline, without refreshing receive age.
        while !source.submit(
            0,
            port::Unit {
                timestamp: first.timestamp,
                key: first.key,
                sender_time: first.sender_time,
                received: first.received,
                bytes: first.bytes.clone(),
            },
        ) {
            assert_eq!(source.active(), Some(0));
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        while !port.state().rows.iter().any(|r| r.frame.is_some()) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(codec_state.lock().unwrap().copies, 1);
    control.suspend();
    control.resume(); // A short interruption must still close the old generation.
    timeout(Duration::from_secs(5), async {
        while !codec_state.lock().unwrap().drop_entered {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(codec_state.lock().unwrap().drops, 0);
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert_eq!(factories.load(Ordering::SeqCst), 1);
    assert!(if screen {
        screen_controls.state().is_some()
    } else {
        camera_controls.state().is_some()
    });
    drop(release);
    let closed = state_when(&mut state, |s| {
        !s.connected && !s.busy && s.lifecycle.reopen_required && s.lifecycle.generation == 1
    })
    .await;
    assert!(!closed.lifecycle.suspended);
    assert_eq!(codec_state.lock().unwrap().drops, 1);
    assert!(if screen {
        screen_controls.state().is_none()
    } else {
        camera_controls.state().is_none()
    });
    assert!(!source.submit(0, unit(false, 900)));
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert_eq!(factories.load(Ordering::SeqCst), 1, "no automatic reopen");
    sender
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    let resumed = state_when(&mut state, |s| {
        s.connected && !s.busy && !s.lifecycle.reopen_required
    })
    .await;
    assert_eq!(resumed.active.unwrap().key, key);
    assert_eq!(resumed.participant_id, Some(participant));
    assert_eq!(factories.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert!(!base.join("originals").exists());
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(5), actor)
        .await
        .unwrap()
        .unwrap();
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    let _ = server_stop.send(());
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    let s = codec_state.lock().unwrap();
    assert_eq!((s.starts, s.copies, s.drops), (1, 1, 1));
    assert!(s.threads.iter().all(|id| *id == s.threads[0]));
}

#[tokio::test]
async fn camera_interruption_retains_identity_until_actual_decoder_join_and_explicit_resume() {
    lifecycle_case(false).await;
}
#[tokio::test]
async fn screen_interruption_retains_identity_until_actual_decoder_join_and_explicit_resume() {
    lifecycle_case(true).await;
}
