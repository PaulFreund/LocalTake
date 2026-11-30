use super::*;
use crate::Lifecycle;
use tokio::net::TcpListener;

async fn wait(state: &mut watch::Receiver<Snapshot>, predicate: impl Fn(&Snapshot) -> bool) {
    timeout(Duration::from_secs(3), async {
        loop {
            if predicate(&state.borrow_and_update()) {
                return;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("dialog lifecycle state deadline");
}

#[tokio::test]
async fn own_dialog_retains_room_identity_and_lease_but_stop_closes_without_auto_reopen() {
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic dialog Activity".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    store.save(&room).unwrap();
    let file = root
        .path()
        .join("profile/rooms")
        .join(format!("{}.json", room.key()));
    let before = std::fs::read(&file).unwrap();
    let signal = Lifecycle::default();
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
    sender
        .send(Command::Resume { key: room.key() })
        .await
        .unwrap();
    let socket = timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    wait(&mut state, |s| s.session_open).await;
    let identity = state.borrow().active.clone().unwrap().key;
    assert!(store.lease(&room).is_err());
    signal.block_for_dialog();
    wait(&mut state, |s| s.lifecycle.dialog).await;
    assert!(state.borrow().session_open);
    assert_eq!(state.borrow().active.as_ref().unwrap().key, identity);
    assert!(!state.borrow().lifecycle.reopen_required);
    sender.send(Command::Reconnect).await.unwrap();
    wait(&mut state, |s| s.error.contains("Systemauswahl")).await;
    assert!(
        store.lease(&room).is_err(),
        "same room still owns the identity lease"
    );
    assert!(
        timeout(Duration::from_millis(15), listener.accept())
            .await
            .is_err()
    );
    signal.resume();
    wait(&mut state, |s| !s.lifecycle.dialog).await;
    assert!(state.borrow().session_open);
    assert_eq!(state.borrow().lifecycle.generation, 0);
    signal.block_for_dialog();
    signal.suspend();
    signal.resume(); // Coalescing must retain the actual background interruption.
    wait(&mut state, |s| {
        s.lifecycle.reopen_required && !s.session_open && !s.busy
    })
    .await;
    assert_eq!(state.borrow().lifecycle.generation, 1);
    assert!(!state.borrow().lifecycle.dialog);
    assert!(store.lease(&room).is_ok());
    assert!(
        timeout(Duration::from_millis(15), listener.accept())
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(file).unwrap(), before);
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(3), actor)
        .await
        .unwrap()
        .unwrap();
    drop(socket);
}
