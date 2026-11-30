use super::*;
use crate::Lifecycle;
use tokio::{net::TcpListener, sync::oneshot};

#[cfg(all(feature = "rtc", feature = "originals"))]
#[test]
fn lifecycle_retired_status_requires_exact_origin_room_participant_and_final_recording_identity() {
    use crate::{
        originals::SourceState,
        recording::{Phase, RecorderSnapshot, TakeStatus},
    };
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse("http://127.0.0.1:1").unwrap(),
        name: "Synthetic".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    let rid = Uuid::new_v4();
    let snapshot = Snapshot {
        active: Some(RoomEntry {
            key: room.key(),
            name: room.name.clone(),
            server: room.endpoint.origin(),
            room_id: room.credentials.room_id,
        }),
        participant_id: Some(room.credentials.participant_id),
        recorder: RecorderSnapshot {
            phase: Phase::Finished,
            recording_id: Some(rid),
            status: Some(TakeStatus {
                recording_id: rid,
                state: SourceState::Partial,
                sources: vec![],
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(
        RetiredRecording::from_snapshot(&snapshot)
            .unwrap()
            .for_room(&room)
            .is_some()
    );
    let mut other = room.clone();
    other.credentials.participant_id = Uuid::new_v4();
    assert!(
        RetiredRecording::from_snapshot(&snapshot)
            .unwrap()
            .for_room(&other)
            .is_none()
    );
    other = room.clone();
    other.credentials.room_id = Uuid::new_v4();
    assert!(
        RetiredRecording::from_snapshot(&snapshot)
            .unwrap()
            .for_room(&other)
            .is_none()
    );
    other = room.clone();
    other.endpoint = Endpoint::parse("http://127.0.0.1:2").unwrap();
    assert!(
        RetiredRecording::from_snapshot(&snapshot)
            .unwrap()
            .for_room(&other)
            .is_none()
    );
    let mut bad = snapshot.clone();
    bad.recorder.phase = Phase::Finalizing;
    assert!(RetiredRecording::from_snapshot(&bad).is_none());
    bad = snapshot.clone();
    bad.recorder.recording_id = Some(Uuid::new_v4());
    assert!(RetiredRecording::from_snapshot(&bad).is_none());
    bad = snapshot;
    bad.recorder.status.as_mut().unwrap().state = SourceState::Recording;
    assert!(RetiredRecording::from_snapshot(&bad).is_none());
}

async fn wait(
    state: &mut watch::Receiver<Snapshot>,
    predicate: impl Fn(&Snapshot) -> bool,
) -> Snapshot {
    timeout(Duration::from_secs(3), async {
        loop {
            let latest = state.borrow_and_update().clone();
            if predicate(&latest) {
                return latest;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("lifecycle state deadline")
}
#[tokio::test]
async fn initially_suspended_platform_blocks_room_until_first_activation_without_false_interruption()
 {
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic initial Activity".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    store.save(&room).unwrap();
    let key = room.key();
    let room_file = root
        .path()
        .join("profile/rooms")
        .join(format!("{key}.json"));
    let original = std::fs::read(&room_file).unwrap();
    let signal = Lifecycle::initially_suspended();
    let (sender, commands) = mpsc::channel(4);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(run_inner(
        store.clone(),
        commands,
        updates,
        Some(signal.subscribe()),
        #[cfg(all(feature = "rtc", feature = "originals"))]
        None,
        #[cfg(feature = "rtc")]
        None,
    ));
    let initial = wait(&mut state, |s| s.lifecycle.suspended).await;
    assert_eq!(initial.lifecycle.generation, 0);
    assert!(!initial.lifecycle.reopen_required);
    assert!(initial.lifecycle.notice().contains("noch nicht aktiv"));
    sender
        .send(Command::Resume { key: key.clone() })
        .await
        .unwrap();
    wait(&mut state, |s| s.error.contains("Rückkehr")).await;
    assert!(
        timeout(Duration::from_millis(15), listener.accept())
            .await
            .is_err()
    );
    signal.resume();
    wait(&mut state, |s| !s.lifecycle.suspended).await;
    assert!(!state.borrow().lifecycle.reopen_required);
    sender.send(Command::Resume { key }).await.unwrap();
    let socket = timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    wait(&mut state, |s| s.session_open).await;
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(3), actor)
        .await
        .unwrap()
        .unwrap();
    assert!(!state.borrow().session_open);
    assert_eq!(std::fs::read(room_file).unwrap(), original);
    drop((socket, store));
    Store::open(root.path().join("profile"), root.path().join("locks")).unwrap();
}

#[tokio::test]
async fn lifecycle_prioritizes_full_queue_and_requires_current_explicit_room_confirmation() {
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic lifecycle".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    store.save(&room).unwrap();
    let key = room.key();
    let room_file = root
        .path()
        .join("profile/rooms")
        .join(format!("{key}.json"));
    let original = std::fs::read(&room_file).unwrap();
    let (sender, commands) = mpsc::channel(4);
    for _ in 0..4 {
        sender
            .try_send(Command::Resume { key: key.clone() })
            .unwrap();
    }
    let signal = Lifecycle::default();
    signal.suspend();
    signal.resume();
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(run_inner(
        store.clone(),
        commands,
        updates,
        Some(signal.subscribe()),
        #[cfg(all(feature = "rtc", feature = "originals"))]
        None,
        #[cfg(feature = "rtc")]
        None,
    ));
    wait(&mut state, |s| {
        s.lifecycle.reopen_required && !s.busy && !s.error.is_empty()
    })
    .await;
    assert!(
        timeout(Duration::from_millis(15), listener.accept())
            .await
            .is_err()
    );
    assert!(!state.borrow().session_open);
    sender
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Shutdown),
        })
        .await
        .unwrap();
    wait(&mut state, |s| s.error.contains("Ungültige Bestätigung")).await;
    sender
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    let first = timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    wait(&mut state, |s| {
        s.session_open && !s.lifecycle.reopen_required
    })
    .await;
    signal.suspend();
    wait(&mut state, |s| {
        s.lifecycle.suspended && !s.session_open && !s.busy
    })
    .await;
    sender
        .send(Command::ConfirmLifecycle {
            generation: 2,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    wait(&mut state, |s| s.error.contains("Rückkehr")).await;
    assert!(
        timeout(Duration::from_millis(15), listener.accept())
            .await
            .is_err()
    );
    signal.resume();
    wait(&mut state, |s| {
        !s.lifecycle.suspended && s.lifecycle.reopen_required
    })
    .await;
    sender
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    assert!(
        timeout(Duration::from_millis(15), listener.accept())
            .await
            .is_err()
    );
    sender
        .send(Command::ConfirmLifecycle {
            generation: 2,
            command: Box::new(Command::Resume { key: key.clone() }),
        })
        .await
        .unwrap();
    let second = timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    assert_eq!(std::fs::read(&room_file).unwrap(), original);
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(3), actor)
        .await
        .unwrap()
        .unwrap();
    assert!(!state.borrow().session_open);
    drop((first, second));
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn lifecycle_signals_room_and_file_before_real_joins_and_retains_cancelled_await_owners() {
    use crate::{
        file_job::{Job, Owned},
        originals::{Archive, OriginalError, WebArchiveFileCheck},
    };
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse("http://127.0.0.1:1").unwrap(),
        name: "Synthetic held lifecycle".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    store.save(&room).unwrap();
    let lease = store.lease(&room).unwrap();
    let other = Store::open(root.path().join("other"), root.path().join("locks")).unwrap();
    let (stop, mut stopped) = watch::channel(false);
    let (room_seen, room_ready) = oneshot::channel();
    let (room_release, room_released) = oneshot::channel();
    let room_task = tokio::spawn(async move {
        let _lease = lease;
        stopped.wait_for(|s| *s).await.unwrap();
        room_seen.send(()).unwrap();
        let _ = room_released.await;
    });
    let mut running = Some(Running {
        task: room_task,
        control: mpsc::channel(1).0,
        stop,
    });
    let archive = Arc::new(Archive::open(root.path().join("archive")).unwrap());
    let (file_seen, file_ready) = oneshot::channel();
    let (file_release, file_released) = std::sync::mpsc::channel();
    let job =
        Owned::<WebArchiveFileCheck>::spawn(archive, store.clone(), move |_archive, cancel| {
            for _ in 0..3000 {
                if cancel.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(cancel.load(std::sync::atomic::Ordering::Acquire));
            file_seen.send(()).unwrap();
            let _ = file_released.recv();
            Err(OriginalError::Cancelled)
        })
        .unwrap();
    let mut export = Some(Job::WebCheck(job));
    let (state, latest) = watch::channel(Snapshot {
        session_open: true,
        busy: true,
        ..Default::default()
    });
    assert!(
        timeout(
            Duration::from_millis(20),
            close_for_interruption(&mut running, &state, &mut export)
        )
        .await
        .is_err()
    );
    timeout(Duration::from_secs(3), async {
        room_ready.await.unwrap();
        file_ready.await.unwrap();
    })
    .await
    .unwrap();
    assert!(running.is_some() && export.is_some() && latest.borrow().busy);
    assert!(matches!(other.lease(&room), Err(Error::IdentityInUse)));
    file_release.send(()).unwrap();
    assert!(
        timeout(
            Duration::from_millis(20),
            close_for_interruption(&mut running, &state, &mut export)
        )
        .await
        .is_err()
    );
    assert!(running.is_some() && export.is_some() && latest.borrow().busy);
    assert!(matches!(other.lease(&room), Err(Error::IdentityInUse)));
    room_release.send(()).unwrap();
    timeout(
        Duration::from_secs(3),
        close_for_interruption(&mut running, &state, &mut export),
    )
    .await
    .unwrap();
    assert!(running.is_none() && export.is_none());
    assert!(other.lease(&room).is_ok());
}
