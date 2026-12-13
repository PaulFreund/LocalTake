use super::*;
use crate::protocol::RoomState;
use tokio::net::TcpListener;

async fn wait_quality(state: &mut watch::Receiver<Snapshot>, epoch: &str, quality: Quality) {
    timeout(Duration::from_secs(4), async {
        loop {
            let latest = state.borrow_and_update().clone();
            if latest.connected
                && latest.server_epoch.as_deref() == Some(epoch)
                && latest.quality == Some(quality)
            {
                return;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("reconnected quality deadline");
}

#[tokio::test]
async fn coordinator_restart_restores_only_the_same_hosts_idle_quality() {
    let mut results = Vec::new();
    for (role, replacement_epoch, active_take, expected) in [
        ("host", "replacement-epoch", false, vec![json!("720")]),
        ("host", "original-epoch", false, vec![]),
        ("guest", "replacement-epoch", false, vec![]),
        ("host", "replacement-epoch", true, vec![]),
    ] {
        let root = tempfile::tempdir().unwrap();
        let store =
            Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let own = Uuid::new_v4();
        let room = SavedRoom {
            version: 1,
            endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap()))
                .unwrap(),
            name: "Synthetic coordinator recovery".into(),
            credentials: Credentials {
                room_id: Uuid::new_v4(),
                participant_id: own,
                token: "synthetic-only".into(),
                invite_token: None,
            },
        };
        store.save(&room).unwrap();
        let room_file = root
            .path()
            .join("profile/rooms")
            .join(format!("{}.json", room.key()));
        let original_credentials = std::fs::read(&room_file).unwrap();
        let mut room_state = RoomState {
            room_id: room.credentials.room_id,
            name: Some("Synthetic coordinator recovery".into()),
            peers: vec![Peer {
                id: own,
                name: room.name.clone(),
                role: role.into(),
                connected: true,
                connection_id: Some(Uuid::new_v4()),
                reconnecting: None,
                ready: false,
                archive_ready: false,
                recording: None,
            }],
            quality: Some(Quality::P720),
            archive_destination_id: None,
            take: None,
        };
        let (sender, commands) = mpsc::channel(16);
        let (updates, mut state) = watch::channel(Snapshot::default());
        let actor = tokio::spawn(run_inner(
            store.clone(),
            commands,
            updates,
            None,
            #[cfg(all(feature = "rtc", feature = "originals"))]
            None,
            #[cfg(feature = "rtc")]
            None,
        ));
        sender
            .send(Command::Resume { key: room.key() })
            .await
            .unwrap();
        let tcp = timeout(Duration::from_secs(4), listener.accept())
            .await
            .unwrap()
            .unwrap()
            .0;
        let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let auth: Value =
            serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(auth["type"], "auth");
        socket
            .send(Message::Text(
                json!({"type":"welcome", "participantId":own,
            "serverEpoch":"original-epoch", "state":room_state})
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        wait_quality(&mut state, "original-epoch", Quality::P720).await;
        drop(socket);

        let tcp = timeout(Duration::from_secs(4), listener.accept())
            .await
            .unwrap()
            .unwrap()
            .0;
        let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let resumed_auth: Value =
            serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(
            resumed_auth, auth,
            "Same room and participant credentials after transport restart"
        );
        room_state.quality = Some(Quality::P1080);
        room_state.peers[0].connection_id = Some(Uuid::new_v4());
        if active_take {
            room_state.take = Some(crate::RecorderTake {
                id: Uuid::new_v4(),
                created_at: "synthetic active take".into(),
                command_id: Uuid::new_v4(),
                phase: "preparing".into(),
                participants: vec![own],
                ready: vec![],
                excluded: Default::default(),
                start_at: None,
                stop_at: None,
                markers: Vec::new(),
            });
        }
        socket
            .send(Message::Text(
                json!({"type":"welcome", "participantId":own,
            "serverEpoch":replacement_epoch, "state":room_state})
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        let mut qualities = Vec::new();
        let end = Instant::now() + Duration::from_millis(800);
        while let Ok(Some(Ok(message))) = tokio::time::timeout_at(end, socket.next()).await {
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "room.quality" {
                    qualities.push(value["quality"].clone());
                    room_state.quality = Some(Quality::P720);
                    socket
                        .send(Message::Text(
                            json!({"type":"room.state", "state":room_state})
                                .to_string()
                                .into(),
                        ))
                        .await
                        .unwrap();
                }
            }
        }
        wait_quality(
            &mut state,
            replacement_epoch,
            if qualities.is_empty() {
                Quality::P1080
            } else {
                Quality::P720
            },
        )
        .await;
        let snapshot = state.borrow().clone();
        sender.send(Command::Shutdown).await.unwrap();
        timeout(Duration::from_secs(4), actor)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read(room_file).unwrap(), original_credentials);
        assert_eq!(snapshot.active.unwrap().room_id, room.credentials.room_id);
        assert_eq!(snapshot.participant_id, Some(own));
        results.push(((role, replacement_epoch, active_take), qualities, expected));
    }
    for (case, observed, expected) in results {
        assert_eq!(observed, expected, "{case:?}");
    }
}
