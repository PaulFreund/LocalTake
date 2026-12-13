use super::*;
use tokio::net::TcpListener;

#[tokio::test]
async fn room_diagnostics_sends_source_types_while_local_snapshot_keeps_names() {
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let own = Uuid::new_v4();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic diagnostics".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: own,
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    store.save(&room).unwrap();
    let (sender, commands) = mpsc::channel(4);
    let (updates, state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(run_inner(
        store,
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
    let (tcp, _) = timeout(Duration::from_secs(4), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let auth = timeout(Duration::from_secs(4), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(auth.to_text().unwrap()).unwrap()["type"],
        "auth"
    );

    crate::diagnostics::set_inputs(Some("Synthetic microphone"), Some("Synthetic camera"));
    crate::diagnostics::set_output(Some("Synthetic output"));
    socket
        .send(Message::Text(
            json!({
                "type": "welcome",
                "participantId": own,
                "serverEpoch": "synthetic-diagnostics-epoch",
                "features": ["diag"],
                "state": {
                    "roomId": room.credentials.room_id,
                    "peers": [{"id": own, "name": room.name, "role": "host", "connected": true,
                               "connectionId": Uuid::new_v4(), "ready": false}],
                },
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let message = timeout(Duration::from_secs(5), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] == "diag" {
                    break message;
                }
            }
        }
    })
    .await;
    let local = state.borrow().diagnostics.clone();
    crate::diagnostics::set_inputs(None, None);
    crate::diagnostics::set_output(None);
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(4), actor)
        .await
        .unwrap()
        .unwrap();

    let message = message.expect("diagnostic report before coordinator filtering");
    assert_eq!(message["diag"]["mic"], "Mikrofon");
    assert_eq!(message["diag"]["camera"], "Kamera");
    assert_eq!(message["diag"]["output"], "Audioausgabe");
    assert_eq!(local.mic.as_deref(), Some("Synthetic microphone"));
    assert_eq!(local.camera.as_deref(), Some("Synthetic camera"));
    assert_eq!(local.output.as_deref(), Some("Synthetic output"));
}
