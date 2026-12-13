use super::*;
use crate::{RecorderTake, protocol::RoomState};
use tokio::net::TcpListener;

fn take(own: Uuid, phase: &str) -> RecorderTake {
    RecorderTake {
        id: Uuid::new_v4(),
        created_at: "synthetic shared take".into(),
        command_id: Uuid::new_v4(),
        phase: phase.into(),
        participants: vec![own],
        ready: vec![own],
        excluded: Default::default(),
        start_at: (phase != "preparing").then_some(1000.),
        stop_at: None,
        markers: Vec::new(),
    }
}

fn host() -> Snapshot {
    let own = Uuid::new_v4();
    Snapshot {
        session_open: true,
        connected: true,
        participant_id: Some(own),
        participants: vec![Peer {
            id: own,
            name: "Synthetic host".into(),
            role: "host".into(),
            connected: true,
            connection_id: Some(Uuid::new_v4()),
            reconnecting: None,
            ready: false,
            archive_ready: false,
            recording: None,
        }],
        room_take: Some(take(own, "recording")),
        ..Snapshot::default()
    }
}

#[test]
fn shared_stop_survives_local_failure_or_absent_capture_without_restarting_it() {
    let mut state = host();
    let id = state.room_take.as_ref().unwrap().id;
    #[cfg(all(feature = "rtc", feature = "originals"))]
    for phase in [
        crate::recording::Phase::Unavailable,
        crate::recording::Phase::Idle,
        crate::recording::Phase::Finished,
        crate::recording::Phase::Finalizing,
    ] {
        state.recorder.phase = phase;
        state.recorder.recording_id = Some(Uuid::new_v4());
        assert_eq!(state.stop_recording_id(), Some(id));
        assert_eq!(state.recorder.phase, phase);
    }
    assert_eq!(state.stop_recording_id(), Some(id));
    state.room_take.as_mut().unwrap().phase = "preparing".into();
    assert_eq!(state.stop_recording_id(), Some(id));
}

#[tokio::test]
async fn shared_stop_revalidates_role_phase_identity_and_lifecycle_before_queueing() {
    let good = host();
    let id = good.room_take.as_ref().unwrap().id;
    let (control, mut receiver) = mpsc::channel(16);
    let (stop, _) = watch::channel(false);
    let running = Some(Running {
        task: tokio::spawn(async {}),
        control,
        stop,
    });
    let request = |command_id, recording_id| {
        Control::RecordStop(RecordStop {
            command_id,
            recording_id,
            local_cutoff: None,
            epoch: "synthetic-stop-epoch".into(),
        })
    };
    let mut cases: Vec<(&str, Snapshot)> = Vec::new();
    for phase in ["stopping", "done", "cancelled"] {
        let mut state = good.clone();
        state.room_take.as_mut().unwrap().phase = phase.into();
        cases.push((phase, state));
    }
    let mut add = |label, change: fn(&mut Snapshot)| {
        let mut state = good.clone();
        change(&mut state);
        cases.push((label, state));
    };
    add("guest", |s| s.participants[0].role = "guest".into());
    add("other participant", |s| {
        s.participant_id = Some(Uuid::new_v4())
    });
    add("missing participant", |s| s.participant_id = None);
    add("offline peer", |s| s.participants[0].connected = false);
    add("disconnected", |s| s.connected = false);
    add("closed", |s| s.session_open = false);
    add("busy", |s| s.busy = true);
    add("suspended", |s| s.lifecycle.suspended = true);
    add("dialog", |s| s.lifecycle.dialog = true);
    add("reopen required", |s| s.lifecycle.reopen_required = true);
    add("no shared take", |s| s.room_take = None);
    for (label, state) in cases {
        assert_eq!(state.stop_recording_id(), None, "{label}");
        let (updates, _) = watch::channel(state);
        let command_id = Uuid::new_v4();
        assert!(
            record_control(
                &running,
                &updates,
                command_id,
                request(command_id, id),
            )
            .is_err(),
            "{label}"
        );
        assert!(receiver.try_recv().is_err(), "{label} queued a stop");
    }
    let (updates, _) = watch::channel(good);
    for (command_id, recording_id) in [(Uuid::nil(), id), (Uuid::new_v4(), Uuid::new_v4())] {
        assert!(
            record_control(
                &running,
                &updates,
                command_id,
                request(command_id, recording_id),
            )
            .is_err()
        );
        assert!(receiver.try_recv().is_err());
    }
    let command_id = Uuid::new_v4();
    record_control(
        &running,
        &updates,
        command_id,
        request(command_id, id),
    )
    .unwrap();
    assert!(
        matches!(receiver.try_recv().unwrap(), Control::RecordStop(request) if request.recording_id == id)
    );
    assert!(receiver.try_recv().is_err());
    running.unwrap().task.await.unwrap();
}

async fn wait(state: &mut watch::Receiver<Snapshot>, predicate: impl Fn(&Snapshot) -> bool) {
    timeout(Duration::from_secs(4), async {
        loop {
            if predicate(&state.borrow_and_update()) {
                return;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("shared stop state deadline");
}

#[tokio::test]
async fn shared_stop_uses_validated_welcome_and_state_and_clears_on_room_close() {
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut initial = host();
    let own = initial.participant_id.unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic shared control".into(),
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
    let before = std::fs::read(&room_file).unwrap();
    let mut room_state = RoomState {
        room_id: room.credentials.room_id,
        name: None,
        peers: initial.participants.clone(),
        quality: None,
        archive_destination_id: None,
        take: initial.room_take.take(),
    };
    let (sender, commands) = mpsc::channel(8);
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
    assert!(
        socket
            .next()
            .await
            .unwrap()
            .unwrap()
            .to_text()
            .unwrap()
            .contains("\"auth\"")
    );
    assert_eq!(state.borrow().stop_recording_id(), None);
    socket
        .send(Message::Text(
            json!({"type":"welcome", "participantId":own,
        "serverEpoch":"synthetic-stop-epoch", "state":room_state})
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let first_id = room_state.take.as_ref().unwrap().id;
    wait(&mut state, |s| s.stop_recording_id() == Some(first_id)).await;
    // No capture factory exists. A shared host action must still be possible.
    #[cfg(all(feature = "rtc", feature = "originals"))]
    assert_eq!(
        state
            .borrow()
            .recorder
            .status
            .as_ref()
            .map(|status| status.state),
        Some(crate::originals::SourceState::Failed)
    );
    room_state.take = Some(take(own, "preparing"));
    let current_id = room_state.take.as_ref().unwrap().id;
    socket
        .send(Message::Text(
            json!({"type":"room.state","state":room_state})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    wait(&mut state, |s| s.stop_recording_id() == Some(current_id)).await;
    sender
        .send(Command::RecordStop {
            command_id: Uuid::new_v4(),
            recording_id: first_id,
        })
        .await
        .unwrap();
    wait(&mut state, |s| !s.error.is_empty()).await;
    let command_id = Uuid::new_v4();
    sender
        .send(Command::RecordStop {
            command_id,
            recording_id: current_id,
        })
        .await
        .unwrap();
    let stopped = next_stop(&mut socket).await;
    assert_eq!(stopped["recordingId"], current_id.to_string());
    assert_eq!(stopped["commandId"], command_id.to_string());
    // Drop the transport before the coordinator acknowledges or applies the stop.
    drop(socket);
    let tcp = timeout(Duration::from_secs(4), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
    assert!(
        socket
            .next()
            .await
            .unwrap()
            .unwrap()
            .to_text()
            .unwrap()
            .contains("\"auth\"")
    );
    socket
        .send(Message::Text(
            json!({"type":"welcome", "participantId":own,
        "serverEpoch":"synthetic-stop-epoch", "state":room_state})
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    assert_eq!(next_stop(&mut socket).await, stopped);
    room_state.take.as_mut().unwrap().phase = "cancelled".into();
    socket
        .send(Message::Text(
            json!({"type":"room.state","state":room_state})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    wait(&mut state, |s| {
        s.room_take.as_ref().is_some_and(|t| t.phase == "cancelled")
    })
    .await;
    assert_eq!(state.borrow().stop_recording_id(), None);
    room_state.take = Some(take(own, "recording"));
    let offline_id = room_state.take.as_ref().unwrap().id;
    socket
        .send(Message::Text(
            json!({"type":"room.state","state":room_state})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    wait(&mut state, |s| s.record_stop_target() == Some(offline_id)).await;
    drop(socket);
    wait(&mut state, |s| {
        !s.connected && s.record_stop_target() == Some(offline_id)
    })
    .await;
    let offline_command = Uuid::new_v4();
    sender
        .send(Command::RecordStop {
            command_id: offline_command,
            recording_id: offline_id,
        })
        .await
        .unwrap();
    wait(&mut state, |s| s.group_stop_pending).await;
    let tcp = timeout(Duration::from_secs(4), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
    socket.next().await.unwrap().unwrap();
    socket
        .send(Message::Text(
            json!({"type":"welcome","participantId":own,
        "serverEpoch":"synthetic-stop-epoch","state":room_state})
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let received = next_stop(&mut socket).await;
    assert_eq!(received["recordingId"], offline_id.to_string());
    assert_eq!(received["commandId"], offline_command.to_string());
    socket
        .send(Message::Text(
            json!({
                "type": "error", "code": "record_stop_rejected", "commandId": offline_command,
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    wait(&mut state, |s| {
        s.connected && !s.group_stop_pending && s.record_stop_target() == Some(offline_id)
    })
    .await;
    sender
        .send(Command::RecordStop {
            command_id: offline_command,
            recording_id: offline_id,
        })
        .await
        .unwrap();
    let retried = next_stop(&mut socket).await;
    assert_eq!(retried["commandId"], offline_command.to_string());
    sender.send(Command::Disconnect).await.unwrap();
    wait(&mut state, |s| !s.session_open && !s.busy).await;
    assert!(state.borrow().room_take.is_none());
    // A rejected welcome for another room must not republish the previous take.
    sender
        .send(Command::Resume { key: room.key() })
        .await
        .unwrap();
    let tcp = timeout(Duration::from_secs(4), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    let mut replacement = tokio_tungstenite::accept_async(tcp).await.unwrap();
    replacement.next().await.unwrap().unwrap();
    assert!(state.borrow().room_take.is_none());
    room_state.room_id = Uuid::new_v4();
    room_state.take = Some(take(own, "recording"));
    replacement
        .send(Message::Text(
            json!({"type":"welcome", "participantId":own,
        "serverEpoch":"synthetic-other-room", "state":room_state})
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    wait(&mut state, |s| {
        !s.session_open && !s.busy && !s.error.is_empty()
    })
    .await;
    assert!(state.borrow().room_take.is_none());
    assert_eq!(state.borrow().stop_recording_id(), None);
    sender.send(Command::Shutdown).await.unwrap();
    timeout(Duration::from_secs(4), actor)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(room_file).unwrap(), before);
}

async fn next_stop(socket: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>) -> Value {
    timeout(Duration::from_secs(4), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "record.stop" {
                    return value;
                }
            }
        }
    })
    .await
    .expect("shared stop message deadline")
}
