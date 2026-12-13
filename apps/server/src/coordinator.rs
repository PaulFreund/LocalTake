use crate::{
    auth::{self, Claims},
    protocol::{self, Peer, Take, TakePhase},
    socket::{self, SocketHandle},
    take_store::{Checkpoint, Participant, ROOM_RETENTION_MS, TakeStore},
    telemetry::{TelemetrySink, now_ms, timestamp},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    sync::{Semaphore, watch},
    task::AbortHandle,
};
use uuid::Uuid;

// Stay inside the native prepared plan's 15-second validity window.
const PREPARE_TIMEOUT_SECS: u64 = 12;
const SIGNALING_GRACE: Duration = Duration::from_secs(3);
const STOP_TIMEOUT_MS: f64 = 120_000.0;
const ARCHIVE_PENDING: &str = "Abschluss freigegeben. Originale einzelner Teilnehmer stehen aus.";
const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(60);
const PREPARATION_UNAVAILABLE: &str = "Aufnahmevorbereitung nicht bereit.";

fn shared_exclusion_reason(reason: &str) -> &str {
    match reason {
        "Nur Archiv"
        | "Speicherordner nicht freigegeben"
        | "Quellen und Speicher noch nicht bereit."
        | "Quellen und Speicher werden geprüft."
        | "Lokale Aufnahmefreigabe zurückgezogen."
        | "Verbindung während der Vorbereitung ersetzt."
        | "Verbindung während der Vorbereitung unterbrochen."
        | "Vorbereitung nicht rechtzeitig bestätigt."
        | "Bitte LocalTake neu öffnen. Diese Version bestätigt noch keinen vorbereiteten Recorder." => {
            reason
        }
        _ => PREPARATION_UNAVAILABLE,
    }
}

#[derive(Clone)]
pub struct Config {
    pub secret: String,
    pub origin: String,
    pub max_participants: usize,
    pub turn_enabled: bool,
    pub turn_urls: Vec<String>,
    pub turn_secret: Option<String>,
    pub ice_transport_policy: String,
    pub client_dir: Option<PathBuf>,
    pub take_state_dir: Option<PathBuf>,
    pub telemetry: Option<Arc<dyn TelemetrySink>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take_snapshot(app: &Coordinator, id: &str) -> Take {
        app.with_room(id, None, |room| room.take.clone().unwrap())
            .unwrap()
    }

    #[tokio::test]
    async fn stop_state_uses_the_shared_lifecycle_vectors() {
        let app =
            Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into())).unwrap();
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../packages/protocol/fixtures/recording-lifecycle-v1.json"
        ))
        .unwrap();
        for case in vectors["settle"].as_array().unwrap() {
            let room_id = Uuid::new_v4().to_string();
            let participant = Uuid::new_v4().to_string();
            let take_id = Uuid::new_v4().to_string();
            let token = auth::sign(
                &app.claims(
                    "session",
                    room_id.clone(),
                    "Test".into(),
                    Some(participant.clone()),
                    "host",
                ),
                &app.config.secret,
            );
            app.authenticate(
                &SocketHandle::test_handle(),
                &json!({"type":"auth", "token":token, "name":"Test"}),
            )
            .unwrap();
            app.with_room(&room_id, None, |room| {
                room.take = Some(Take {
                    id: take_id.clone(),
                    command_id: Uuid::new_v4().to_string(),
                    phase: serde_json::from_value(case["phase"].clone()).unwrap(),
                    created_at: timestamp(),
                    participants: vec![participant.clone()],
                    ready: vec![participant.clone()],
                    excluded: Default::default(),
                    start_at: Some(0.),
                    stop_at: Some(1.),
                    reason: None,
                    markers: Vec::new(),
                });
                let member = &mut room.members[0];
                if case["recordersOnline"] == false {
                    member.socket = None;
                }
                if case["allFinal"] == true {
                    member.peer.recording = Some(json!({"recordingId":take_id, "state":"saved"}));
                }
                room.settle(case["deadlineElapsed"] == true);
                let take = room.take.as_ref().unwrap();
                assert_eq!(take.phase == TakePhase::Done, case["released"] == true);
                assert_eq!(
                    take.reason.as_deref() == Some(ARCHIVE_PENDING),
                    case["archivePending"] == true
                );
            })
            .unwrap();
        }
    }

    #[tokio::test]
    async fn signaling_reuses_only_the_live_session_generation() {
        let app =
            Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into())).unwrap();
        let room_id = Uuid::new_v4().to_string();
        let participant = Uuid::new_v4().to_string();
        let token = auth::sign(
            &app.claims(
                "session",
                room_id.clone(),
                "Test".into(),
                Some(participant),
                "host",
            ),
            &app.config.secret,
        );
        let attach = |session: Uuid| {
            app.authenticate(
                &SocketHandle::test_handle(),
                &json!({"type":"auth", "token":token, "name":"Test", "signalingSession":session.to_string()}),
            )
            .unwrap()
        };
        let session = Uuid::new_v4();
        let first = attach(session);
        app.disconnect_transport(&first, true);
        let resumed = attach(session);
        assert_eq!(resumed.connection_id, first.connection_id);
        assert_ne!(resumed.socket_id, first.socket_id);
        app.disconnect(&first);
        assert_eq!(
            app.with_room(&room_id, None, |room| room.connected())
                .unwrap(),
            1
        );
        let different = attach(Uuid::new_v4());
        assert_ne!(resumed.connection_id, different.connection_id);
        app.disconnect(&different);
        assert_ne!(attach(session).connection_id, first.connection_id);
    }

    #[tokio::test]
    async fn stop_waits_for_a_durable_checkpoint_and_the_same_command_can_retry() {
        let directory = tempfile::tempdir().unwrap();
        let mut config = Config::new("a".repeat(64), "https://test.invalid".into());
        config.take_state_dir = Some(directory.path().to_owned());
        let app = Coordinator::new(config).unwrap();
        let room_id = Uuid::new_v4().to_string();
        let participant_id = Uuid::new_v4().to_string();
        let id = Uuid::new_v4().to_string();
        let token = auth::sign(
            &app.claims(
                "session",
                room_id.clone(),
                "Test".into(),
                Some(participant_id.clone()),
                "host",
            ),
            &app.config.secret,
        );
        let identity = app
            .authenticate(
                &SocketHandle::test_handle(),
                &json!({"type":"auth", "token":token, "name":"Test"}),
            )
            .unwrap();
        app.with_room(&room_id, None, |room| {
            room.take = Some(Take {
                id: id.clone(),
                command_id: Uuid::new_v4().to_string(),
                phase: TakePhase::Recording,
                created_at: timestamp(),
                participants: vec![participant_id.clone()],
                ready: vec![participant_id.clone()],
                excluded: Default::default(),
                start_at: Some(app.clock()),
                stop_at: None,
                reason: None,
                markers: Vec::new(),
            });
            assert!(app.checkpoint(room, CheckpointUpdate::Change));
        })
        .unwrap();
        let checkpoint = directory.path().join(format!("take-{room_id}.json"));
        let previous = directory.path().join("previous.json");
        std::fs::rename(&checkpoint, &previous).unwrap();
        std::fs::create_dir(&checkpoint).unwrap();
        let command =
            json!({"type":"record.stop","recordingId":id,"commandId":Uuid::new_v4().to_string()});

        assert!(app.handle(&identity, command.clone(), 0.0).is_err());
        assert_eq!(take_snapshot(&app, &room_id).phase, TakePhase::Recording);
        assert!(take_snapshot(&app, &room_id).stop_at.is_none());
        assert!(
            app.with_room(&room_id, None, |room| room.timer.is_none())
                .unwrap()
        );

        std::fs::remove_dir(&checkpoint).unwrap();
        std::fs::rename(previous, checkpoint).unwrap();
        app.handle(&identity, command, 0.0).unwrap();
        let persisted = app
            .take_store
            .as_ref()
            .unwrap()
            .load(&room_id)
            .unwrap()
            .unwrap();
        assert_eq!(persisted.take.phase, TakePhase::Stopping);
        assert!(persisted.take.stop_at.is_some());
    }

    #[tokio::test]
    async fn an_occupied_room_writer_does_not_block_another_room() {
        let temp = tempfile::tempdir().unwrap();
        let mut config = Config::new("a".repeat(64), "https://test.invalid".into());
        config.take_state_dir = Some(temp.path().to_owned());
        let app = Coordinator::new(config).unwrap();
        let room_a = Uuid::new_v4().to_string();
        let room_b = Uuid::new_v4().to_string();
        app.with_room(&room_a, None, |_| ()).unwrap();
        let (entered, waiting) = tokio::sync::oneshot::channel();
        let (resume, blocked) = tokio::sync::oneshot::channel::<()>();
        let slow = app.clone();
        let stalled = tokio::spawn(async move {
            let lane = room_a.clone();
            slow.room_work(Some(&lane), move |app| {
                app.with_room(&room_a, None, |_room| {
                    let _ = entered.send(());
                    let _ = blocked.blocking_recv();
                })
            })
            .await
        });
        waiting.await.unwrap();
        let lane = room_b.clone();
        let other = tokio::time::timeout(
            Duration::from_secs(2),
            app.room_work(Some(&lane), move |app| {
                app.with_room(&room_b, Some("B"), |room| room.name.clone())
            }),
        )
        .await;
        let _ = resume.send(());
        stalled.await.unwrap().unwrap().unwrap();
        assert_eq!(other.unwrap().unwrap().unwrap(), "B");
    }

    #[tokio::test]
    async fn restored_stop_releases_the_room_and_tracks_pending_originals() {
        for recorder_returns_first in [false, true] {
            let app = Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into()))
                .unwrap();
            let room_id = Uuid::new_v4().to_string();
            let take_id = Uuid::new_v4().to_string();
            let host_id = Uuid::new_v4().to_string();
            let recorder_id = Uuid::new_v4().to_string();
            let join = |id: &str, role: &str| {
                let claims = app.claims(
                    "session",
                    room_id.clone(),
                    "Test".into(),
                    Some(id.into()),
                    role,
                );
                let token = auth::sign(&claims, &app.config.secret);
                app.authenticate(
                    &SocketHandle::test_handle(),
                    &json!({"type":"auth", "token":token,"name":role}),
                )
                .unwrap()
            };
            let checkpoint = Checkpoint::new(
                room_id.clone(),
                "Test".into(),
                "1080".into(),
                Some(host_id.clone()),
                vec![
                    Participant {
                        id: host_id.clone(),
                        name: "Archiv".into(),
                        host: true,
                        recording: None,
                    },
                    Participant {
                        id: recorder_id.clone(),
                        name: "Aufnahme".into(),
                        host: false,
                        recording: None,
                    },
                ],
                VecDeque::new(),
                Take {
                    id: take_id.clone(),
                    created_at: timestamp(),
                    command_id: Uuid::new_v4().to_string(),
                    phase: TakePhase::Stopping,
                    participants: vec![recorder_id.clone()],
                    ready: vec![recorder_id.clone()],
                    excluded: Default::default(),
                    start_at: Some(0.0),
                    stop_at: Some(app.clock() - STOP_TIMEOUT_MS),
                    reason: None,
                    markers: Vec::new(),
                },
            );
            app.with_room(&room_id, None, |room| room.restore(checkpoint))
                .unwrap();
            let recording_member = if recorder_returns_first {
                let recorder = join(&recorder_id, "guest");
                tokio::time::timeout(Duration::from_secs(2), async {
                    loop {
                        if take_snapshot(&app, &room_id).phase == TakePhase::Done {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                })
                .await
                .unwrap();
                recorder
            } else {
                join(&host_id, "host");
                join(&recorder_id, "guest")
            };
            let snapshot = || take_snapshot(&app, &room_id);
            assert_eq!(snapshot().phase, TakePhase::Done);
            assert_eq!(snapshot().reason.as_deref(), Some(ARCHIVE_PENDING));
            app.handle(
                &recording_member,
                json!({"type":"record.status","status":{
                    "recordingId":take_id,"state":"saved","sources":[]
                }}),
                app.clock(),
            )
            .unwrap();
            assert_eq!(snapshot().phase, TakePhase::Done);
            assert!(snapshot().reason.is_none());
        }
    }

    #[tokio::test]
    async fn markers_attach_to_the_running_take_once_and_reach_room_state() {
        let app =
            Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into())).unwrap();
        let room_id = Uuid::new_v4().to_string();
        let join = |name: &str, role: &str| {
            let id = Uuid::new_v4().to_string();
            let token = auth::sign(
                &app.claims("session", room_id.clone(), "Test".into(), Some(id.clone()), role),
                &app.config.secret,
            );
            let identity = app
                .authenticate(&SocketHandle::test_handle(), &json!({"type": "auth", "token": token, "name": name}))
                .unwrap();
            (id, identity)
        };
        let (_, host) = join("Host", "host");
        let (guest_id, guest) = join("Gast", "guest");
        let msg = |v: Value| crate::protocol::client_message(v).unwrap();
        for who in [&host, &guest] {
            app.handle(who, json!({"type": "ready", "ready": true}), 0.0).unwrap();
        }
        app.handle(
            &host,
            msg(json!({"type": "record.prepare", "commandId": Uuid::new_v4().to_string()})),
            0.0,
        )
        .unwrap();
        let take_id = take_snapshot(&app, &room_id).id;
        let marker = |id: &str, kind: &str, at: f64| {
            msg(json!({"type": "marker", "recordingId": take_id, "markerId": id, "kind": kind, "name": " Schnitt ", "at": at}))
        };
        // Before the take records: dropped without an error reply.
        let early = Uuid::new_v4().to_string();
        app.handle(&guest, marker(&early, "A", 0.0), 0.0).unwrap();
        assert!(take_snapshot(&app, &room_id).markers.is_empty());
        for who in [&host, &guest] {
            app.handle(who, msg(json!({"type": "record.ready", "recordingId": take_id, "ready": true, "prepared": true})), 0.0).unwrap();
        }
        let start = take_snapshot(&app, &room_id).start_at.unwrap();
        let id = Uuid::new_v4().to_string();
        app.handle(&guest, marker(&id, "A", start), 0.0).unwrap();
        app.handle(&guest, marker(&id, "B", start), 0.0).unwrap(); // same id: once
        app.handle(
            &guest,
            marker(&Uuid::new_v4().to_string(), "B", start - 5.0),
            0.0,
        )
        .unwrap(); // before start
        let state = app.with_room(&room_id, None, |room| room.state()).unwrap();
        let markers = state["take"]["markers"].as_array().unwrap();
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0]["kind"], "A");
        assert_eq!(markers[0]["name"], "Schnitt");
        assert_eq!(markers[0]["seconds"], 0.0);
        assert_eq!(markers[0]["by"], guest_id);
        for bad in [
            json!({"type": "marker", "recordingId": take_id, "markerId": id, "kind": "D", "at": 1.0}),
            json!({"type": "marker", "recordingId": take_id, "markerId": id, "kind": "A", "name": "x".repeat(41), "at": 1.0}),
            json!({"type": "marker", "recordingId": take_id, "markerId": id, "kind": "A"}),
        ] {
            assert!(crate::protocol::client_message(bad).is_err());
        }
    }
    #[tokio::test]
    async fn diagnostics_reach_only_other_hosts() {
        let app =
            Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into())).unwrap();
        let room_id = Uuid::new_v4().to_string();
        let join = |name: &str, role: &str| {
            let id = Uuid::new_v4().to_string();
            let token = auth::sign(
                &app.claims("session", room_id.clone(), "Test".into(), Some(id.clone()), role),
                &app.config.secret,
            );
            let (handle, receiver) = SocketHandle::test_pair();
            let identity = app
                .authenticate(&handle, &json!({"type": "auth", "token": token, "name": name}))
                .unwrap();
            (id, identity, receiver)
        };
        let (_, host, mut host_rx) = join("Host", "host");
        let (guest_id, guest, mut guest_rx) = join("Gast", "guest");
        let (_, _other, mut other_rx) = join("Andere", "guest");
        SocketHandle::test_texts(&mut host_rx);
        SocketHandle::test_texts(&mut guest_rx);
        SocketHandle::test_texts(&mut other_rx);
        let message = crate::protocol::client_message(json!({"type": "diag", "diag": {
            "mic": "USB-Mikrofon", "output": "Test-Ausgabegerät", "version": "v0.1.0", "platform": "Lokale Diagnose", "rttMs": 23.5, "sendKbps": 1800,
            "wallOffsetMs": -317.0,
            "secret": "dropped",
            "peers": [{"id": Uuid::new_v4().to_string(), "videoKbps": 900, "videoLoss": 1.5}]
        }}))
        .unwrap();
        app.handle(&guest, message, 0.0).unwrap();
        let host_texts = SocketHandle::test_texts(&mut host_rx);
        assert_eq!(host_texts.len(), 1);
        let relayed: Value = serde_json::from_str(&host_texts[0]).unwrap();
        assert_eq!(relayed["type"], "peer.diag");
        assert_eq!(relayed["from"], guest_id);
        assert_eq!(relayed["diag"]["mic"], "Mikrofon");
        assert_eq!(relayed["diag"]["output"], "Audioausgabe");
        assert_eq!(relayed["diag"]["version"], "v0.1.0");
        assert!(relayed["diag"].get("platform").is_none());
        assert!(relayed["diag"].get("secret").is_none());
        assert_eq!(relayed["diag"]["wallOffsetMs"], -317.0);
        assert!(SocketHandle::test_texts(&mut guest_rx).is_empty());
        assert!(SocketHandle::test_texts(&mut other_rx).is_empty());
        // The host's own report goes to no one.
        let own = crate::protocol::client_message(json!({"type": "diag", "diag": {}})).unwrap();
        app.handle(&host, own, 0.0).unwrap();
        assert!(SocketHandle::test_texts(&mut guest_rx).is_empty());
        assert!(SocketHandle::test_texts(&mut host_rx).is_empty());
        for bad in [
            json!({"type": "diag", "diag": {"mic": "x".repeat(121)}}),
            json!({"type": "diag", "diag": {"rttMs": -1}}),
            json!({"type": "diag", "diag": {"peers": [{"id": "nope"}]}}),
            json!({"type": "diag"}),
        ] {
            assert!(crate::protocol::client_message(bad).is_err());
        }
    }
    #[tokio::test(start_paused = true)]
    async fn preparation_times_out_and_cancellation_stops_its_timer() {
        let app =
            Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into())).unwrap();
        let room_id = Uuid::new_v4().to_string();
        let participant_id = Uuid::new_v4().to_string();
        let token = auth::sign(
            &app.claims(
                "session",
                room_id.clone(),
                "Test".into(),
                Some(participant_id),
                "host",
            ),
            &app.config.secret,
        );
        let identity = app
            .authenticate(
                &SocketHandle::test_handle(),
                &json!({"type": "auth", "token": token, "name": "Host"}),
            )
            .unwrap();
        app.handle(&identity, json!({"type": "ready", "ready": true}), 0.0)
            .unwrap();
        app.handle(
            &identity,
            json!({"type": "record.prepare", "commandId": Uuid::new_v4().to_string()}),
            0.0,
        )
        .unwrap();
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(PREPARE_TIMEOUT_SECS)).await;
        tokio::task::yield_now().await;
        {
            let take = take_snapshot(&app, &room_id);
            assert_eq!(take.phase, TakePhase::Cancelled);
            assert!(take.participants.is_empty());
            assert_eq!(
                take.excluded[&identity.participant_id],
                "Vorbereitung nicht rechtzeitig bestätigt."
            );
        }
        app.handle(
            &identity,
            json!({"type": "record.prepare", "commandId": Uuid::new_v4().to_string()}),
            0.0,
        )
        .unwrap();
        let recording_id = take_snapshot(&app, &room_id).id;
        app.handle(&identity, json!({"type": "record.ready", "recordingId": recording_id, "ready": false, "reason": "Disk"}), 0.0).unwrap();
        tokio::time::advance(Duration::from_secs(20)).await;
        tokio::task::yield_now().await;
        assert_eq!(
            take_snapshot(&app, &room_id).excluded[&identity.participant_id],
            PREPARATION_UNAVAILABLE
        );
        assert!(
            app.with_room(&room_id, None, |room| room.timer.is_none())
                .unwrap()
        );
        app.handle(
            &identity,
            json!({"type":"record.prepare","commandId":Uuid::new_v4().to_string()}),
            0.0,
        )
        .unwrap();
        let id = take_snapshot(&app, &room_id).id;
        app.handle(
            &identity,
            json!({"type":"record.ready","recordingId":id,"ready":true}),
            0.0,
        )
        .unwrap();
        assert_eq!(take_snapshot(&app, &room_id).phase, TakePhase::Cancelled);
        assert!(
            take_snapshot(&app, &room_id).excluded[&identity.participant_id].contains("neu öffnen")
        );
        app.handle(
            &identity,
            json!({"type":"record.prepare","commandId":Uuid::new_v4().to_string()}),
            0.0,
        )
        .unwrap();
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(PREPARE_TIMEOUT_SECS - 1)).await;
        tokio::task::yield_now().await;
        let id = take_snapshot(&app, &room_id).id;
        assert_eq!(take_snapshot(&app, &room_id).phase, TakePhase::Preparing);
        app.handle(
            &identity,
            json!({"type":"record.ready","recordingId":id,"ready":true,"prepared":true}),
            0.0,
        )
        .unwrap();
        assert_eq!(take_snapshot(&app, &room_id).phase, TakePhase::Recording);
        app.handle(
            &identity,
            json!({"type":"record.stop","recordingId":id,"commandId":Uuid::new_v4().to_string()}),
            0.0,
        )
        .unwrap();
        assert!(take_snapshot(&app, &room_id).stop_at.is_some());
    }
    #[tokio::test]
    async fn room_and_command_caps_expire_inactive_state() {
        let app =
            Coordinator::new(Config::new("a".repeat(64), "https://test.invalid".into())).unwrap();
        for i in 0..256 {
            app.with_room(&i.to_string(), None, |_| ()).unwrap();
        }
        assert!(app.with_room("overflow", None, |_| ()).is_err());
        app.with_room("0", None, |room| {
            for i in 0..300 {
                assert!(room.remember(&i.to_string()));
            }
            assert_eq!(room.commands.len(), 256);
            assert!(!room.remember("299"));
            assert!(room.remember("0"));
        })
        .unwrap();
        app.cleanup(now_ms() + 3_600_001);
        assert!(app.rooms.lock().unwrap().is_empty());
        app.with_room("new", None, |_| ()).unwrap();
    }
}
impl Config {
    pub fn new(secret: String, origin: String) -> Self {
        Self {
            secret,
            origin,
            max_participants: 4,
            turn_enabled: true,
            turn_urls: Vec::new(),
            turn_secret: None,
            ice_transport_policy: "all".into(),
            client_dir: None,
            take_state_dir: None,
            telemetry: None,
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if !["all", "relay"].contains(&self.ice_transport_policy.as_str()) {
            return Err("ICE_TRANSPORT_POLICY muss all oder relay sein.");
        }
        if self.ice_transport_policy == "relay"
            && (!self.turn_enabled
                || self.turn_secret.as_ref().is_none_or(String::is_empty)
                || !self
                    .turn_urls
                    .iter()
                    .any(|u| u.starts_with("turn:") || u.starts_with("turns:")))
        {
            return Err("ICE-Relay-Testmodus erfordert einen aktiven TURN-Dienst.");
        }
        Ok(())
    }
}
pub struct Member {
    pub peer: Peer,
    pub socket: Option<SocketHandle>,
    socket_id: Uuid,
    signaling_session: Option<String>,
    reconnect_until: Option<Instant>,
    logged_status: String,
    last_status_log: u64,
}
pub struct Room {
    pub id: String,
    pub name: String,
    pub members: Vec<Member>,
    pub take: Option<Take>,
    touched: u64,
    commands: VecDeque<String>,
    pub archive_destination_id: Option<String>,
    pub quality: String,
    timer: Option<AbortHandle>,
    logged_take: Option<(String, TakePhase)>,
    last_checkpoint: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckpointUpdate {
    Heartbeat,
    Change,
    Supersede,
}

impl Room {
    fn restore(&mut self, checkpoint: Checkpoint) {
        self.name = checkpoint.name;
        self.quality = checkpoint.quality;
        self.archive_destination_id = checkpoint.archive_destination_id;
        self.members = checkpoint
            .participants
            .into_iter()
            .map(|member| Member {
                peer: Peer {
                    id: member.id,
                    name: member.name,
                    role: if member.host { "host" } else { "guest" }.into(),
                    connected: false,
                    connection_id: Uuid::new_v4().to_string(),
                    reconnecting: None,
                    media: protocol::initial_media(),
                    ready: false,
                    ready_reason: None,
                    archive_ready: false,
                    upload: None,
                    recording: member.recording.and_then(|mut status| {
                        protocol::recording(&mut status).ok().map(|()| status)
                    }),
                },
                socket: None,
                socket_id: Uuid::new_v4(),
                signaling_session: None,
                reconnect_until: None,
                logged_status: String::new(),
                last_status_log: 0,
            })
            .collect();
        self.commands = checkpoint.commands;
        let mut take = checkpoint.take;
        for reason in take.excluded.values_mut() {
            *reason = shared_exclusion_reason(reason).to_owned();
        }
        self.take = Some(take);
    }

    pub fn state(&self) -> Value {
        json!({"roomId": self.id, "name": self.name, "peers": self.members.iter().map(|m| &m.peer).collect::<Vec<_>>(), "take": self.take, "archiveDestinationId": self.archive_destination_id, "quality": self.quality})
    }
    pub fn connected(&self) -> usize {
        self.members.iter().filter(|m| m.socket.is_some()).count()
    }
    fn broadcast(&self, value: Value) {
        let encoded = socket::encode(&value);
        for member in &self.members {
            if let Some(socket) = &member.socket {
                socket.send(encoded.clone());
            }
        }
    }
    fn send_to_take_participants(&self, kind: &str, prepare_until: Option<f64>) {
        let Some(take) = &self.take else { return };
        let mut message = json!({"type": kind, "take": take});
        if let Some(deadline) = prepare_until {
            message["prepareUntil"] = json!(deadline);
        }
        let encoded = socket::encode(&message);
        for member in &self.members {
            if take.participants.contains(&member.peer.id)
                && let Some(socket) = &member.socket
            {
                socket.send(encoded.clone());
            }
        }
    }
    fn exclude_preparing(&mut self, id: &str, reason: &str) {
        if let Some(take) = self.take.as_mut().filter(|take| {
            take.phase == TakePhase::Preparing && take.participants.iter().any(|peer| peer == id)
        }) {
            take.ready.retain(|peer| peer != id);
            take.excluded
                .entry(id.to_owned())
                .or_insert_with(|| shared_exclusion_reason(reason).to_owned());
        }
    }
    fn resolve_preparation(&mut self, now: f64, timed_out: bool) -> bool {
        let Some(take) = self
            .take
            .as_mut()
            .filter(|take| take.phase == TakePhase::Preparing)
        else {
            return false;
        };
        for id in &take.participants {
            if !take.ready.contains(id) && !take.excluded.contains_key(id) {
                if !timed_out {
                    return false;
                }
                take.excluded.insert(
                    id.clone(),
                    "Vorbereitung nicht rechtzeitig bestätigt.".into(),
                );
            }
        }
        take.participants.retain(|id| take.ready.contains(id));
        if take.participants.is_empty() {
            take.phase = TakePhase::Cancelled;
            take.reason = Some("Kein Teilnehmer hat die Aufnahmevorbereitung bestätigt.".into());
        } else {
            take.phase = TakePhase::Recording;
            take.start_at = Some(now + 1000.0);
        }
        self.clear_timer();
        true
    }
    fn settle(&mut self, timed_out: bool) -> bool {
        let Some(take) = self.take.as_mut() else {
            return false;
        };
        if take.phase != TakePhase::Stopping
            && !(take.phase == TakePhase::Done && take.reason.as_deref() == Some(ARCHIVE_PENDING))
        {
            return false;
        }
        let mut pending = false;
        for id in &take.participants {
            let member = self.members.iter().find(|m| &m.peer.id == id);
            if member.is_some_and(|m| final_status(m.peer.recording.as_ref(), &take.id)) {
                continue;
            }
            if !timed_out && member.is_some_and(|m| m.socket.is_some()) {
                return false;
            }
            pending = true;
        }
        if take.phase == TakePhase::Done && pending {
            return false;
        }
        take.phase = TakePhase::Done;
        take.reason = pending.then(|| ARCHIVE_PENDING.to_owned());
        self.clear_timer();
        true
    }
    fn remember(&mut self, id: &str) -> bool {
        if self.commands.iter().any(|c| c == id) {
            return false;
        }
        if self.commands.len() >= 256 {
            self.commands.pop_front();
        }
        self.commands.push_back(id.to_owned());
        true
    }
    fn clear_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.abort();
        }
    }
}
fn final_status(status: Option<&Value>, recording_id: &str) -> bool {
    status.is_some_and(|s| {
        s["recordingId"].as_str() == Some(recording_id)
            && matches!(s["state"].as_str(), Some("saved" | "partial" | "failed"))
    })
}
fn recording_progress(state: &Value) -> u8 {
    match state.as_str() {
        Some("finalizing") => 1,
        Some("failed") => 2,
        Some("partial") => 3,
        Some("saved") => 4,
        _ => 0,
    }
}
fn regresses_final_inventory(previous: &Value, sources: &[Value]) -> bool {
    previous["sources"].as_array().is_some_and(|known| {
        known.iter().any(|old| {
            !sources.iter().any(|source| {
                source["trackId"] == old["trackId"]
                    && source["bytes"].as_f64() >= old["bytes"].as_f64()
                    && source["segments"].as_f64() >= old["segments"].as_f64()
            })
        })
    })
}
#[derive(Clone)]
pub struct Identity {
    pub room_id: String,
    pub participant_id: String,
    pub connection_id: String,
    socket_id: Uuid,
}

pub struct Coordinator {
    pub config: Config,
    pub epoch: String,
    started: Instant,
    take_store: Option<TakeStore>,
    rooms: Mutex<HashMap<String, Arc<RoomSlot>>>,
    shutdown: watch::Sender<bool>,
    pub connections: Arc<Semaphore>,
}
#[derive(Default)]
struct RoomSlot {
    room: std::sync::OnceLock<Mutex<Room>>,
    queue: Arc<tokio::sync::Mutex<()>>,
}

impl Coordinator {
    pub fn new(mut config: Config) -> Result<Arc<Self>, &'static str> {
        config.validate()?;
        config.max_participants = config.max_participants.clamp(2, 4);
        let take_store = config
            .take_state_dir
            .as_deref()
            .map(TakeStore::open)
            .transpose()
            .map_err(|error| {
                eprintln!("Aufnahme-Wiederanlaufstatus: {error}");
                "Der Speicher für den Aufnahme-Wiederanlauf konnte nicht geöffnet werden."
            })?;
        let (shutdown, _) = watch::channel(false);
        let app = Arc::new(Self {
            config,
            epoch: take_store.as_ref().map_or_else(
                || Uuid::new_v4().to_string(),
                |store| store.epoch().to_owned(),
            ),
            started: Instant::now(),
            take_store,
            rooms: Mutex::new(HashMap::new()),
            shutdown,
            connections: Arc::new(Semaphore::new(2048)),
        });
        let weak = Arc::downgrade(&app);
        tokio::spawn(async move {
            let mut timer = tokio::time::interval_at(
                tokio::time::Instant::now() + Duration::from_secs(60),
                Duration::from_secs(60),
            );
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                timer.tick().await;
                let Some(app) = weak.upgrade() else {
                    break;
                };
                if *app.shutdown.borrow() {
                    break;
                }
                let _ = app.room_work(None, |app| app.cleanup(now_ms())).await;
            }
        });
        Ok(app)
    }
    pub fn clock(&self) -> f64 {
        self.take_store.as_ref().map_or_else(
            || self.started.elapsed().as_secs_f64() * 1000.0,
            TakeStore::clock,
        )
    }
    pub fn shutdown_receiver(&self) -> watch::Receiver<bool> {
        self.shutdown.subscribe()
    }
    pub fn telemetry_enabled(&self) -> bool {
        self.config
            .telemetry
            .as_ref()
            .is_some_and(|t| t.status()["enabled"] == true)
    }
    pub(crate) async fn room_work<T: Send + 'static>(
        self: &Arc<Self>,
        room_id: Option<&str>,
        work: impl FnOnce(&Arc<Self>) -> T + Send + 'static,
    ) -> Result<T, &'static str> {
        if self.take_store.is_none() {
            return Ok(work(self));
        }
        let slot = room_id.and_then(|id| self.existing_room(id));
        let queued = match &slot {
            Some(slot) => Some(slot.queue.clone().lock_owned().await),
            None => None,
        };
        let app = self.clone();
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            let _queued = queued;
            work(&app)
        })
        .await
        .map_err(|_| "Raumaktion konnte nicht abgeschlossen werden.")
    }

    fn existing_room(&self, id: &str) -> Option<Arc<RoomSlot>> {
        self.rooms.lock().unwrap().get(id).cloned()
    }

    pub(crate) fn with_room<T>(
        &self,
        id: &str,
        name: Option<&str>,
        work: impl FnOnce(&mut Room) -> T,
    ) -> Result<T, &'static str> {
        let slot = {
            let mut rooms = self.rooms.lock().unwrap();
            if let Some(slot) = rooms.get(id) {
                slot.clone()
            } else {
                if rooms.len() >= 256 {
                    return Err("Der Dienst ist ausgelastet. Bitte später erneut versuchen.");
                }
                let slot = Arc::new(RoomSlot::default());
                rooms.insert(id.to_owned(), slot.clone());
                slot
            }
        };
        let mut room = slot
            .room
            .get_or_init(|| {
                let mut room = Room {
                    id: id.to_owned(),
                    name: name.unwrap_or("Raum").to_owned(),
                    members: Vec::new(),
                    take: None,
                    touched: now_ms(),
                    commands: VecDeque::new(),
                    archive_destination_id: None,
                    quality: "1080".into(),
                    timer: None,
                    logged_take: None,
                    last_checkpoint: None,
                };
                if let Some(store) = &self.take_store {
                    match store.load(id) {
                        Ok(Some(checkpoint)) => room.restore(checkpoint),
                        Ok(None) => {}
                        Err(error) => {
                            eprintln!("Aufnahme-Wiederanlaufstatus für Raum {id}: {error}")
                        }
                    }
                }
                Mutex::new(room)
            })
            .lock()
            .unwrap();
        room.touched = now_ms();
        Ok(work(&mut room))
    }
    fn checkpoint(&self, room: &mut Room, update: CheckpointUpdate) -> bool {
        let (Some(store), Some(take)) = (&self.take_store, &room.take) else {
            return true;
        };
        if take.phase == TakePhase::Preparing
            || (update == CheckpointUpdate::Heartbeat
                && room
                    .last_checkpoint
                    .is_some_and(|at| at.elapsed() < CHECKPOINT_INTERVAL))
        {
            return true;
        }
        let participants = room
            .members
            .iter()
            .map(|member| Participant {
                id: member.peer.id.clone(),
                name: member.peer.name.clone(),
                host: member.peer.role == "host",
                recording: member
                    .peer
                    .recording
                    .as_ref()
                    .filter(|status| {
                        status["recordingId"] == take.id
                            && take.participants.contains(&member.peer.id)
                    })
                    .cloned(),
            })
            .collect();
        let snapshot = Checkpoint::new(
            room.id.clone(),
            room.name.clone(),
            room.quality.clone(),
            room.archive_destination_id.clone(),
            participants,
            room.commands.clone(),
            take.clone(),
        );
        if let Err(error) = store.save(snapshot) {
            eprintln!("Aufnahme-Wiederanlaufstatus für Raum {}: {error}", room.id);
            if update == CheckpointUpdate::Supersede {
                if let Err(error) = store.discard(&room.id) {
                    eprintln!(
                        "Aufnahme-Wiederanlaufstatus für Raum {} verwerfen: {error}",
                        room.id
                    );
                }
                room.broadcast(json!({
                    "type": "error",
                    "code": "unavailable",
                    "message": "Der aktuelle Aufnahmestand konnte für einen Koordinator-Neustart nicht gespeichert werden."
                }));
            }
            return false;
        }
        room.last_checkpoint = Some(Instant::now());
        true
    }
    fn resolve_preparation(&self, room: &mut Room, timed_out: bool) {
        if room.resolve_preparation(self.clock(), timed_out) {
            let checkpointed = self.checkpoint(room, CheckpointUpdate::Supersede);
            if room
                .take
                .as_ref()
                .is_some_and(|take| take.phase == TakePhase::Recording)
            {
                let take = room.take.as_mut().unwrap();
                if checkpointed && take.start_at.is_some_and(|at| at - self.clock() >= 250.0) {
                    room.send_to_take_participants("record.start", None);
                } else {
                    take.phase = TakePhase::Cancelled;
                    take.start_at = None;
                    take.reason = Some(
                        "Aufnahmestart konnte nicht rechtzeitig dauerhaft gespeichert werden."
                            .into(),
                    );
                    self.checkpoint(room, CheckpointUpdate::Supersede);
                }
            }
        }
    }
    fn schedule_stop_deadline(self: &Arc<Self>, room: &mut Room) {
        let Some(take) = room
            .take
            .as_ref()
            .filter(|t| t.phase == TakePhase::Stopping)
        else {
            return;
        };
        if room.timer.is_some() {
            return;
        }
        let now = self.clock();
        let remaining =
            (take.stop_at.unwrap_or(now) + STOP_TIMEOUT_MS - now).clamp(0.0, STOP_TIMEOUT_MS);
        let delay = Duration::from_secs_f64(remaining / 1000.0);
        let take_id = take.id.clone();
        let room_id = room.id.clone();
        let weak = Arc::downgrade(self);
        let timer = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            if let Some(app) = weak.upgrade() {
                let lane = room_id.clone();
                let _ = app
                    .room_work(Some(&lane), move |app| {
                        let Some(slot) = app.existing_room(&room_id) else {
                            return;
                        };
                        let Some(room) = slot.room.get() else {
                            return;
                        };
                        let room = &mut *room.lock().unwrap();
                        if room.take.as_ref().is_some_and(|take| {
                            take.id == take_id && take.phase == TakePhase::Stopping
                        }) {
                            room.timer = None;
                            if room.settle(true) {
                                app.checkpoint(room, CheckpointUpdate::Change);
                                app.publish(room);
                            }
                        }
                    })
                    .await;
            }
        });
        room.timer = Some(timer.abort_handle());
    }
    fn log(&self, event: &str, detail: Value, room: Option<&Room>, member: Option<&Member>) {
        let Some(sink) = &self.config.telemetry else {
            return;
        };
        let mut record = json!({"version": 1, "at": timestamp(), "source": "server", "serverEpoch": self.epoch, "event": event});
        let obj = record.as_object_mut().unwrap();
        if !detail.is_null() {
            obj.insert("detail".into(), detail);
        }
        if let Some(room) = room {
            obj.insert("roomId".into(), room.id.clone().into());
            if let Some(take) = &room.take {
                obj.insert("recordingId".into(), take.id.clone().into());
            }
        }
        if let Some(member) = member {
            obj.insert("participantId".into(), member.peer.id.clone().into());
            obj.insert(
                "connectionId".into(),
                member.peer.connection_id.clone().into(),
            );
        }
        sink.enqueue(record);
    }
    pub fn connection_log(&self, event: &str, detail: Value, identity: Option<&Identity>) {
        let slot = identity.and_then(|id| self.existing_room(&id.room_id));
        let guard = slot
            .as_ref()
            .and_then(|slot| slot.room.get())
            .and_then(|room| room.try_lock().ok());
        let room = guard.as_deref();
        let member = room.and_then(|r| {
            r.members
                .iter()
                .find(|m| identity.is_some_and(|id| m.peer.id == id.participant_id))
        });
        self.log(event, detail, room, member);
    }
    fn publish(&self, room: &mut Room) {
        let key = room.take.as_ref().map(|t| (t.id.clone(), t.phase));
        if key != room.logged_take {
            room.logged_take = key;
            if let Some(take) = &room.take {
                self.log("record.phase", json!({"take": take}), Some(room), None);
            }
        }
        room.broadcast(json!({"type": "room.state", "state": room.state()}));
    }
    fn ice_servers(&self, participant_id: &str) -> Value {
        let urls = &self.config.turn_urls;
        let stun: Vec<_> = urls
            .iter()
            .filter(|u| u.starts_with("stun:") || u.starts_with("stuns:"))
            .collect();
        let turn: Vec<_> = urls
            .iter()
            .filter(|u| u.starts_with("turn:") || u.starts_with("turns:"))
            .collect();
        let mut result = Vec::new();
        if self.config.ice_transport_policy == "all" && !stun.is_empty() {
            result.push(json!({"urls": stun}));
        }
        if self.config.turn_enabled
            && !turn.is_empty()
            && let Some(secret) = self.config.turn_secret.as_deref().filter(|s| !s.is_empty())
        {
            let username = format!("{}:{participant_id}", now_ms() / 1000 + 86400);
            result.push(json!({"urls": turn, "credential": auth::turn_credential(&username, secret), "username": username}));
        }
        Value::Array(result)
    }
    pub fn authenticate(
        self: &Arc<Self>,
        socket: &SocketHandle,
        message: &Value,
    ) -> Result<Identity, &'static str> {
        if message["type"] != "auth" {
            return Err("Bitte zuerst anmelden.");
        }
        let claims = auth::verify(
            message["token"].as_str().unwrap(),
            &self.config.secret,
            "session",
            now_ms(),
        )?;
        let participant_id = claims.participant_id.as_deref().unwrap();
        self.with_room(&claims.room_id, claims.room_name.as_deref(), |room| {
        let previous_index = room
            .members
            .iter()
            .position(|m| m.peer.id == participant_id);
        if previous_index.is_none_or(|i| room.members[i].socket.is_none())
            && room.connected() >= self.config.max_participants
        {
            return Err("Der Raum ist voll.");
        }
        if previous_index.is_none() && room.members.len() >= 32 {
            return Err("Zu viele Raumidentitäten. Bitte neuen Raum öffnen.");
        }
        let mut peer = previous_index
            .map(|i| room.members[i].peer.clone())
            .unwrap_or_else(|| Peer {
                id: participant_id.to_owned(),
                name: String::new(),
                role: claims.role.clone(),
                connected: true,
                connection_id: String::new(),
                reconnecting: None,
                media: protocol::initial_media(),
                ready: false,
                ready_reason: None,
                archive_ready: false,
                upload: None,
                recording: None,
            });
        peer.name = message["name"].as_str().unwrap().to_owned();
        peer.role = claims.role;
        peer.connected = true;
        let signaling_session = message["signalingSession"].as_str().map(str::to_owned);
        let resuming = previous_index.is_some_and(|index| {
            let previous = &room.members[index];
            signaling_session.is_some() && signaling_session == previous.signaling_session
                && (previous.socket.is_some()
                    || previous.reconnect_until.is_some_and(|until| Instant::now() < until))
        });
        if !resuming {
            peer.connection_id = Uuid::new_v4().to_string();
        }
        peer.reconnecting = None;
        peer.ready = false;
        peer.archive_ready = false;
        peer.ready_reason = Some("Quellen und Speicher werden geprüft.".into());
        if peer.role == "host" {
            room.archive_destination_id = Some(peer.id.clone());
        }
        let identity = Identity {
            room_id: room.id.clone(),
            participant_id: peer.id.clone(),
            connection_id: peer.connection_id.clone(),
            socket_id: Uuid::new_v4(),
        };
        let member = Member {
            peer,
            socket: Some(socket.clone()),
            socket_id: identity.socket_id,
            signaling_session,
            reconnect_until: None,
            logged_status: String::new(),
            last_status_log: 0,
        };
        let index = if let Some(i) = previous_index {
            if let Some(previous) = &room.members[i].socket {
                previous.close(4001, "Replaced by reconnect");
            }
            room.members[i] = member;
            i
        } else {
            room.members.push(member);
            room.members.len() - 1
        };
        if previous_index.is_some() {
            room.exclude_preparing(
                participant_id,
                "Verbindung während der Vorbereitung ersetzt.",
            );
        }
        if room.settle(false) {
            self.checkpoint(room, CheckpointUpdate::Change);
        }
        self.schedule_stop_deadline(room);
        socket.json(json!({"type": "welcome", "participantId": participant_id, "iceServers": self.ice_servers(participant_id), "iceTransportPolicy": self.config.ice_transport_policy, "serverEpoch": self.epoch, "telemetry": {"enabled": self.telemetry_enabled()}, "features": ["diag", "marker"], "state": room.state()}));
        if previous_index.is_some() {
            self.resolve_preparation(room, false);
        }
        self.log(
            if previous_index.is_some() {
                "participant.reconnected"
            } else {
                "participant.connected"
            },
            json!({"role": room.members[index].peer.role}),
            Some(room),
            Some(&room.members[index]),
        );
        self.publish(room);
        Ok(identity)
        })?
    }
    pub(crate) fn authenticate_lane(&self, message: &Value) -> Option<String> {
        auth::verify(
            message["token"].as_str()?,
            &self.config.secret,
            "session",
            now_ms(),
        )
        .ok()
        .map(|claims| claims.room_id)
    }
    pub fn handle(
        self: &Arc<Self>,
        identity: &Identity,
        message: Value,
        t2: f64,
    ) -> Result<(), &'static str> {
        let Some(slot) = self.existing_room(&identity.room_id) else {
            return Ok(());
        };
        let Some(room) = slot.room.get() else {
            return Ok(());
        };
        let room = &mut *room.lock().unwrap();
        let Some(index) = room.members.iter().position(|m| {
            m.peer.id == identity.participant_id && m.socket_id == identity.socket_id
        }) else {
            return Ok(());
        };
        let Some(socket) = room.members[index].socket.clone() else {
            return Ok(());
        };
        room.touched = now_ms();
        match message["type"].as_str().unwrap() {
            "auth" => {}
            "clock.probe" => {
                socket.json(json!({"type": "clock.reply", "t1": message["t1"], "t2": t2, "t3": self.clock(), "epoch": self.epoch}));
                self.checkpoint(room, CheckpointUpdate::Heartbeat);
            }
            "peer.signal" => {
                let target = room.members.iter().find(|m| m.peer.id == message["to"]);
                let mut forwarded = json!({"type": "peer.signal", "from": identity.participant_id, "connectionId": identity.connection_id});
                for key in ["linkId", "restart", "description", "candidate"] {
                    if let Some(value) = message.get(key) {
                        forwarded[key] = value.clone();
                    }
                }
                let sent = target
                    .and_then(|m| m.socket.as_ref())
                    .is_some_and(|target| {
                        message["to"] != identity.participant_id && target.json(forwarded)
                    });
                if message.get("description").is_some() || message.get("restart").is_some() {
                    let mut detail = json!({"to": message["to"], "forwarded": sent});
                    for key in ["linkId", "restart"] {
                        if let Some(v) = message.get(key) {
                            detail[key] = v.clone();
                        }
                    }
                    if let Some(t) = message.get("description").and_then(|v| v.get("type")) {
                        detail["description"] = t.clone();
                    }
                    if let Some(target) = target.and_then(|m| m.socket.as_ref()) {
                        detail["targetState"] = 1.into();
                        detail["bufferedAmount"] = target.buffered().into();
                    }
                    self.log(
                        "signal.forwarded",
                        detail,
                        Some(room),
                        Some(&room.members[index]),
                    );
                }
            }
            "media" => {
                room.members[index].peer.media = message["media"].clone();
                self.publish(room);
            }
            "ready" => {
                let peer = &mut room.members[index].peer;
                peer.ready = message["ready"].as_bool().unwrap();
                peer.archive_ready = message["archiveReady"].as_bool().unwrap_or(peer.ready);
                peer.ready_reason = (!peer.ready).then(|| {
                    if peer.archive_ready && message["reason"] == "Nur Archiv" {
                        "Nur Archiv"
                    } else if peer.archive_ready {
                        "Quellen und Speicher noch nicht bereit."
                    } else {
                        "Speicherordner nicht freigegeben"
                    }
                    .to_owned()
                });
                self.publish(room);
            }
            "room.quality" => {
                if room.members[index].peer.role != "host" {
                    return Err("Nur der Host bestimmt die Aufnahmequalität.");
                }
                if room
                    .take
                    .as_ref()
                    .is_some_and(|t| matches!(t.phase, TakePhase::Preparing | TakePhase::Recording))
                {
                    return Err("Qualität erst nach Ende der Aufnahme ändern.");
                }
                room.quality = message["quality"].as_str().unwrap().to_owned();
                self.checkpoint(room, CheckpointUpdate::Change);
                self.publish(room);
            }
            "archive.status" => {
                let mut status = message["status"].clone();
                if let Some(fields) = status.as_object_mut() {
                    fields.remove("reason");
                }
                room.members[index].peer.upload = Some(status);
                self.publish(room);
            }
            "diag" => {
                // Hosts receive the protocol's redacted diagnostics.
                let forwarded = socket::encode(
                    &json!({"type": "peer.diag", "from": identity.participant_id, "diag": message["diag"]}),
                );
                for member in &room.members {
                    if member.peer.role == "host" && member.peer.id != identity.participant_id {
                        if let Some(target) = &member.socket {
                            target.send(forwarded.clone());
                        }
                    }
                }
            }
            "chat" => {
                room.broadcast(json!({"type": "chat", "from": identity.participant_id, "name": room.members[index].peer.name, "text": message["text"], "id": Uuid::new_v4().to_string()}));
            }
            "record.prepare" => {
                if room.members[index].peer.role != "host" {
                    return Err("Nur der Host kann eine gemeinsame Aufnahme starten.");
                }
                if !room.remember(message["commandId"].as_str().unwrap()) {
                    return Ok(());
                }
                if room
                    .take
                    .as_ref()
                    .is_some_and(|t| !matches!(t.phase, TakePhase::Done | TakePhase::Cancelled))
                {
                    return Err("Eine Aufnahme ist bereits aktiv.");
                }
                let destination = room
                    .members
                    .iter()
                    .find(|m| Some(&m.peer.id) == room.archive_destination_id.as_ref());
                if destination.is_none_or(|m| m.socket.is_none() || !m.peer.archive_ready) {
                    socket::error(
                        &socket,
                        "rejected",
                        &format!(
                            "Ziel-PC {}: Empfangsordner freigeben und Schreibzugriff prüfen.",
                            destination
                                .map(|m| m.peer.name.as_str())
                                .unwrap_or("für Originale")
                        ),
                    );
                    return Ok(());
                }
                room.clear_timer();
                let id = Uuid::new_v4().to_string();
                room.take = Some(Take {
                    id: id.clone(),
                    created_at: timestamp(),
                    command_id: message["commandId"].as_str().unwrap().to_owned(),
                    phase: TakePhase::Preparing,
                    participants: room
                        .members
                        .iter()
                        .filter(|m| m.socket.is_some() && m.peer.ready)
                        .map(|m| m.peer.id.clone())
                        .collect(),
                    ready: Vec::new(),
                    excluded: room
                        .members
                        .iter()
                        .filter(|m| m.socket.is_some() && !m.peer.ready)
                        .map(|m| {
                            (
                                m.peer.id.clone(),
                                m.peer
                                    .ready_reason
                                    .as_deref()
                                    .filter(|reason| !reason.is_empty())
                                    .unwrap_or("Quellen und Speicher noch nicht bereit.")
                                    .to_owned(),
                            )
                        })
                        .collect(),
                    start_at: None,
                    stop_at: None,
                    reason: None,
                    markers: Vec::new(),
                });
                if room
                    .take
                    .as_ref()
                    .is_some_and(|take| take.participants.is_empty())
                {
                    self.resolve_preparation(room, false);
                    self.publish(room);
                    return Ok(());
                }
                let room_id = room.id.clone();
                let weak = Arc::downgrade(self);
                let timeout = Duration::from_secs(PREPARE_TIMEOUT_SECS);
                let deadline = tokio::time::Instant::now() + timeout;
                let prepare_until = self.clock() + timeout.as_secs_f64() * 1000.0;
                let timer = tokio::spawn(async move {
                    tokio::time::sleep_until(deadline).await;
                    if let Some(app) = weak.upgrade() {
                        let lane = room_id.clone();
                        let _ = app
                            .room_work(Some(&lane), move |app| {
                                let Some(slot) = app.existing_room(&room_id) else {
                                    return;
                                };
                                let Some(room) = slot.room.get() else {
                                    return;
                                };
                                let room = &mut *room.lock().unwrap();
                                if room.take.as_ref().is_some_and(|take| {
                                    take.id == id && take.phase == TakePhase::Preparing
                                }) {
                                    room.timer = None;
                                    app.resolve_preparation(room, true);
                                    app.publish(room);
                                }
                            })
                            .await;
                    }
                });
                room.timer = Some(timer.abort_handle());
                room.send_to_take_participants("record.prepare", Some(prepare_until));
                self.publish(room);
            }
            "record.ready" => {
                let Some(take) = room.take.as_mut().filter(|t| {
                    t.id == message["recordingId"]
                        && t.phase == TakePhase::Preparing
                        && t.participants.contains(&identity.participant_id)
                }) else {
                    return Ok(());
                };
                let id = &identity.participant_id;
                if message["ready"] == false {
                    room.exclude_preparing(
                        id,
                        message["reason"]
                            .as_str()
                            .unwrap_or(PREPARATION_UNAVAILABLE),
                    );
                } else if message["prepared"] != true {
                    room.exclude_preparing(id, "Bitte LocalTake neu öffnen. Diese Version bestätigt noch keinen vorbereiteten Recorder.");
                } else if !take.excluded.contains_key(id) && !take.ready.contains(id) {
                    take.ready.push(identity.participant_id.clone());
                }
                self.resolve_preparation(room, false);
                self.publish(room);
            }
            "record.stop" => {
                if room.members[index].peer.role != "host" {
                    return Err("Nur der Host kann alle Aufnahmen stoppen.");
                }
                let Some(previous_take) = room
                    .take
                    .as_ref()
                    .filter(|t| t.id == message["recordingId"])
                    .cloned()
                else {
                    return Ok(());
                };
                let previous_commands = room.commands.clone();
                if !room.remember(message["commandId"].as_str().unwrap()) {
                    return Ok(());
                }
                let take = room.take.as_mut().unwrap();
                let transition = matches!(take.phase, TakePhase::Preparing | TakePhase::Recording);
                if take.phase == TakePhase::Preparing {
                    take.phase = TakePhase::Cancelled;
                    take.reason = Some("Der Host hat die Aufnahmevorbereitung beendet.".into());
                } else if take.phase == TakePhase::Recording {
                    take.phase = TakePhase::Stopping;
                    take.stop_at = Some(self.clock().max(take.start_at.unwrap_or(0.0)));
                }
                let stop_at = take.stop_at;
                // Commit the stop before replacing timers or publishing any
                // phase change. A failed write preserves the in-memory phase
                // and allows the host to resubmit the same command.
                if !self.checkpoint(room, CheckpointUpdate::Change) {
                    room.take = Some(previous_take);
                    room.commands = previous_commands;
                    return Err(
                        "Raumstopp nicht dauerhaft bestätigt. Lokalen Aufnahmestand prüfen.",
                    );
                }
                if transition {
                    room.clear_timer();
                }
                if room.settle(false) {
                    self.checkpoint(room, CheckpointUpdate::Change);
                }
                self.schedule_stop_deadline(room);
                let mut stopped = json!({"type": "record.stop", "recordingId": message["recordingId"], "commandId": message["commandId"]});
                if let Some(at) = stop_at {
                    stopped["stopAt"] = json!(at);
                }
                room.broadcast(stopped);
                self.publish(room);
            }
            "marker" => {
                // Anyone in the room may mark a running take. The press time
                // comes from the client's room clock (no network delay), but
                // must lie inside the take and near the coordinator's now. A
                // late or stale press is dropped silently: an error reply
                // would show the client a rejection banner.
                let now = self.clock();
                let by = identity.participant_id.clone();
                let Some(take) = room
                    .take
                    .as_mut()
                    .filter(|t| t.id == message["recordingId"])
                else {
                    return Ok(());
                };
                let Some(start) = take
                    .start_at
                    .filter(|_| matches!(take.phase, TakePhase::Recording | TakePhase::Stopping))
                else {
                    return Ok(());
                };
                let at = message["at"].as_f64().unwrap();
                let end = take.stop_at.unwrap_or(now + 1000.0);
                if at < start || at > end || at < now - 10_000.0 {
                    return Ok(());
                }
                let marker_id = message["markerId"].as_str().unwrap();
                if take.markers.iter().any(|m| m.id == marker_id) {
                    return Ok(());
                }
                if take.markers.len() >= crate::protocol::MAX_MARKERS {
                    return Ok(());
                }
                take.markers.push(crate::protocol::Marker {
                    id: marker_id.to_owned(),
                    kind: message["kind"].as_str().unwrap().to_owned(),
                    name: crate::protocol::trim(message["name"].as_str().unwrap_or("")).to_owned(),
                    seconds: ((at - start) / 1000.0 * 1000.0).round() / 1000.0,
                    by,
                });
                self.checkpoint(room, CheckpointUpdate::Change);
                self.publish(room);
            }
            "record.status" => {
                let status = &message["status"];
                let previous = room.members[index].peer.recording.as_ref();
                let current_take = room
                    .take
                    .as_ref()
                    .is_some_and(|take| take.id == status["recordingId"]);
                if let Some(take) = &room.take {
                    if current_take {
                        if take.phase == TakePhase::Cancelled
                            || !take.participants.contains(&identity.participant_id)
                        {
                            return Ok(());
                        }
                        if take.phase == TakePhase::Preparing {
                            // Older clients may finish a prepared writer with
                            // a failure before sending a take-specific decline.
                            if status["state"] == "failed" {
                                let reason = status["sources"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .filter_map(|source| source["error"].as_str())
                                    .find(|error| !error.is_empty())
                                    .unwrap_or("Aufnahmevorbereitung fehlgeschlagen.");
                                room.exclude_preparing(&identity.participant_id, reason);
                                self.resolve_preparation(room, false);
                                self.publish(room);
                            }
                            return Ok(());
                        }
                    } else if matches!(
                        take.phase,
                        TakePhase::Preparing | TakePhase::Recording | TakePhase::Stopping
                    ) || previous.is_some_and(|v| v["recordingId"] == take.id)
                    {
                        return Ok(());
                    }
                }
                let previous = previous.filter(|old| old["recordingId"] == status["recordingId"]);
                let progress = recording_progress(&status["state"]);
                let sources = status["sources"].as_array().unwrap();
                if previous.is_some_and(|old| {
                    let old_progress = recording_progress(&old["state"]);
                    old_progress > progress
                        || (progress >= 2
                            && old_progress == progress
                            && regresses_final_inventory(old, sources))
                }) {
                    return Ok(());
                }
                // The first confirmed running status is needed for resume
                // after a crash, even before the next heartbeat checkpoint.
                let durable_update = current_take
                    && (status["state"] == "recording" || progress >= 2)
                    && previous.is_none_or(|old| {
                        old["state"] != status["state"]
                            || (progress >= 2 && old["sources"] != status["sources"])
                    });
                let key = json!([
                    status["recordingId"],
                    status["state"],
                    sources.iter()
                        .map(|s| json!([s["state"], s["error"], s["warning"]]))
                        .collect::<Vec<_>>()
                ])
                .to_string();
                if key != room.members[index].logged_status
                    || now_ms().saturating_sub(room.members[index].last_status_log) >= 30_000
                {
                    self.log(
                        "record.status",
                        status.clone(),
                        Some(room),
                        Some(&room.members[index]),
                    );
                    room.members[index].logged_status = key;
                    room.members[index].last_status_log = now_ms();
                }
                room.members[index].peer.recording = Some(status.clone());
                let mut finished_without_stop = false;
                if let Some(take) = room
                    .take
                    .as_mut()
                    .filter(|t| t.phase == TakePhase::Recording && t.id == status["recordingId"])
                    && take.participants.iter().all(|id| {
                        room.members
                            .iter()
                            .find(|m| &m.peer.id == id)
                            .is_some_and(|m| final_status(m.peer.recording.as_ref(), &take.id))
                    })
                {
                    take.phase = TakePhase::Done;
                    finished_without_stop = true;
                }
                let settled = room.settle(false);
                if finished_without_stop {
                    self.checkpoint(room, CheckpointUpdate::Supersede);
                } else if durable_update || settled {
                    self.checkpoint(room, CheckpointUpdate::Change);
                }
                self.publish(room);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    pub fn disconnect(self: &Arc<Self>, identity: &Identity) {
        self.disconnect_transport(identity, false);
    }

    pub fn disconnect_transport(self: &Arc<Self>, identity: &Identity, recoverable: bool) {
        let Some(slot) = self.existing_room(&identity.room_id) else {
            return;
        };
        let Some(room) = slot.room.get() else {
            return;
        };
        let room = &mut *room.lock().unwrap();
        let Some(index) = room.members.iter().position(|m| {
            m.peer.id == identity.participant_id && m.socket_id == identity.socket_id
        }) else {
            return;
        };
        let member = &mut room.members[index];
        member.socket = None;
        member.peer.connected = false;
        member.peer.ready = false;
        member.peer.archive_ready = false;
        let keep_generation = recoverable && member.signaling_session.is_some();
        member.peer.reconnecting = keep_generation.then_some(true);
        member.reconnect_until = keep_generation.then(|| Instant::now() + SIGNALING_GRACE);
        if keep_generation {
            let identity = identity.clone();
            let app = Arc::downgrade(self);
            tokio::spawn(async move {
                tokio::time::sleep(SIGNALING_GRACE).await;
                if let Some(app) = app.upgrade() {
                    let lane = identity.room_id.clone();
                    let _ = app
                        .room_work(Some(&lane), move |app| app.disconnect(&identity))
                        .await;
                }
            });
        } else {
            member.signaling_session = None;
        }
        if !keep_generation
            && member.peer.recording.is_none()
            && room
                .take
                .as_ref()
                .is_none_or(|t| !t.participants.contains(&identity.participant_id))
        {
            room.members.remove(index);
        }
        room.exclude_preparing(
            &identity.participant_id,
            "Verbindung während der Vorbereitung unterbrochen.",
        );
        self.resolve_preparation(room, false);
        if room.settle(false) {
            self.checkpoint(room, CheckpointUpdate::Change);
        }
        self.publish(room);
    }
    pub fn cleanup(&self, now: u64) {
        self.log(
            "telemetry.status",
            self.config
                .telemetry
                .as_ref()
                .map(|t| t.status())
                .unwrap_or(Value::Null),
            None,
            None,
        );
        self.rooms.lock().unwrap().retain(|_, slot| {
            // A checked-out room can still accept an operation while the
            // registry lock is free. Expire only rooms with no such owner.
            if Arc::strong_count(slot) != 1 {
                return true;
            }
            let Some(mut room) = slot.room.get().and_then(|room| room.try_lock().ok()) else {
                return true;
            };
            if now.saturating_sub(room.touched) <= ROOM_RETENTION_MS || room.connected() > 0 {
                return true;
            }
            room.clear_timer();
            false
        });
        if let Some(store) = &self.take_store
            && let Err(error) = store.expire(now, |id, path| {
                let rooms = self.rooms.lock().unwrap();
                if id.is_none_or(|id| !rooms.contains_key(id)) {
                    std::fs::remove_file(path)?;
                }
                Ok(())
            })
        {
            eprintln!("Alten Aufnahme-Wiederanlaufstatus löschen: {error}");
        }
    }
    pub fn shutdown(&self) {
        self.shutdown.send_replace(true);
        let slots: Vec<_> = self.rooms.lock().unwrap().values().cloned().collect();
        for slot in slots {
            let Some(mut room) = slot.room.get().map(|room| room.lock().unwrap()) else {
                continue;
            };
            room.clear_timer();
            for member in &room.members {
                if let Some(socket) = &member.socket {
                    socket.close(1001, "Server shutdown");
                }
            }
        }
        if let Some(sink) = &self.config.telemetry {
            sink.shutdown();
        }
    }
    pub fn claims(
        &self,
        purpose: &str,
        room_id: String,
        room_name: String,
        participant_id: Option<String>,
        role: &str,
    ) -> Claims {
        Claims {
            purpose: purpose.into(),
            room_id,
            room_name: Some(room_name),
            participant_id,
            role: role.into(),
            exp: (now_ms() / 1000 + 365 * 86400) as f64,
        }
    }
}
