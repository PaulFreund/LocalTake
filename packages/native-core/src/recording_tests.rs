use super::*;
use crate::{Credentials, Endpoint, Peer};
use std::time::Duration;
use tokio::sync::oneshot;

#[tokio::test]
async fn admitted_take_with_no_first_status_reports_an_explicit_failure_without_local_evidence() {
    let vectors: Value = serde_json::from_str(include_str!(
        "../../protocol/fixtures/recording-lifecycle-v1.json"
    ))
    .unwrap();
    for example in vectors["admission"].as_array().unwrap() {
        let mut f = Fixture::new().await;
        let mut admitted = take(&f.room);
        let own = f.room.credentials.participant_id;
        admitted.phase = example["phase"].as_str().unwrap().into();
        admitted.start_at = Some(f.clock.now_ms());
        if example["ready"] == true {
            admitted.ready.push(own);
        }
        let mut room = state(&f.room, Some(admitted.clone()));
        room.peers[0].recording = example["previous"]
            .as_str()
            .map(|status| wire_recording(admitted.id, status));
        f.session.reconcile(&room, &f.clock, own);
        let messages = f.session.flush(&f.clock);
        if example["unreported"] == true {
            assert_eq!(messages.len(), 1);
            assert_eq!(
                messages[0]["status"]["recordingId"],
                admitted.id.to_string()
            );
            assert_eq!(messages[0]["status"]["state"], "failed");
        } else {
            assert!(
                messages
                    .iter()
                    .all(|message| message["status"]["state"] != "failed")
            );
        }
        assert!(f.io.commands.is_empty());
        f.close().await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn periodic_clock_observation_reaches_running_recorder_after_actual_start() {
    let mut f = Fixture::new().await;
    let (_, start) = f.start().await;
    assert!(f.io.commands.is_empty());
    let at = start.prepared().origin() + Duration::from_secs_f64(start.local_start_ms() / 1000.);
    tokio::time::sleep_until(at.into()).await;
    f.session.flush(&f.clock);
    assert!(
        !f.io.commands.is_empty(),
        "a running recorder needs the current room-clock observation"
    );
    let Input::Clock(sample) = f.io.commands.try_recv().unwrap() else {
        panic!("clock expected")
    };
    assert!(sample.matches_plan(start.prepared()));
    assert!(sample.local_ms() >= start.local_start_ms());
    f.session.flush(&f.clock);
    assert!(
        f.io.commands.is_empty(),
        "status changes must not flood the recorder"
    );
    f.close().await;
}

fn clock_probe_at(clock: &mut SessionClock, now: f64, epoch: &str) {
    let wire = clock.probe(now).unwrap();
    assert!(clock.accept(wire, now + 100., now + 100., now, epoch));
}

#[tokio::test(flavor = "current_thread")]
async fn periodic_clock_rate_and_stalled_receiver_leave_control_capacity_and_never_shutdown() {
    let mut f = Fixture::new().await;
    let (_, start) = f.start().await;
    let at = start.local_start_ms() + 1.;
    f.session.observe_clock(&f.clock, at);
    for step in 1..100 {
        let now = at + f64::from(step) * 10_000.;
        clock_probe_at(&mut f.clock, now, "recording-test-epoch");
        f.session.observe_clock(&f.clock, now);
    }
    assert_eq!(
        f.io.commands.len(),
        1,
        "optional metadata is bounded for a stalled recorder"
    );
    assert!(!*f.io.shutdown.borrow());
    let port = f.session.port.as_ref().unwrap();
    for message in ["stop-one", "stop-two", "stop-three"] {
        assert!(port.send(Input::Interrupt(message.into())));
    }
    let Input::Clock(sample) = f.io.commands.try_recv().unwrap() else {
        panic!("clock expected")
    };
    assert_eq!(sample.local_ms(), at);
    for expected in ["stop-one", "stop-two", "stop-three"] {
        let Input::Interrupt(value) = f.io.commands.try_recv().unwrap() else {
            panic!("control expected")
        };
        assert_eq!(value, expected);
    }
    assert!(!*f.io.shutdown.borrow());
    let later = at + 1_000_000.;
    clock_probe_at(&mut f.clock, later, "recording-test-epoch");
    f.session.observe_clock(&f.clock, later);
    let Input::Clock(sample) = f.io.commands.try_recv().unwrap() else {
        panic!("fresh clock expected")
    };
    assert_eq!(sample.local_ms(), later);
    f.session.observe_clock(&f.clock, later + 9_999.);
    assert!(f.io.commands.is_empty());
    let next = later + 10_000.;
    clock_probe_at(&mut f.clock, next, "recording-test-epoch");
    f.session.observe_clock(&f.clock, next);
    assert!(matches!(f.io.commands.try_recv(), Ok(Input::Clock(_))));
    f.close().await;
}

#[tokio::test(flavor = "current_thread")]
async fn periodic_clock_rejects_stale_socket_epoch_origin_snapshot_and_stopping_take() {
    for case in ["stale", "socket", "epoch", "origin", "snapshot", "stop"] {
        let mut f = Fixture::new().await;
        let (take, start) = f.start().await;
        let mut now = start.local_start_ms() + 1.;
        match case {
            "stale" => now += 20_000.,
            "socket" => f.clock.disconnected(),
            "epoch" => {
                f.clock.welcome("other-epoch");
                for n in 0..3 {
                    clock_probe_at(&mut f.clock, now - 10. + f64::from(n), "other-epoch");
                }
            }
            "origin" => f.clock = clock(),
            "snapshot" => f.io.updates.send_modify(|s| s.token = Some(Uuid::new_v4())),
            "stop" => {
                f.session
                    .stop(take.id, Some(start.server_start_ms() + 2000.), &f.clock);
                assert!(matches!(f.io.commands.try_recv(), Ok(Input::Stop(_))));
            }
            _ => unreachable!(),
        }
        f.session.observe_clock(&f.clock, now);
        assert!(
            f.io.commands.is_empty(),
            "{case}: invalid observations must not reach the writer"
        );
        assert!(
            !*f.io.shutdown.borrow(),
            "{case}: optional metadata must not stop media"
        );
        f.close().await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn rejected_starts_report_the_specific_guard_and_never_start_capture() {
    for (case, reason) in [
        (
            "unacknowledged",
            "Aufnahmebeginn ohne gültige bestätigte Vorbereitung.",
        ),
        (
            "clock",
            "Aufnahmebeginn abgelehnt: Keine verwendbare Messung der aktuellen Raumzeit.",
        ),
        (
            "timing",
            "Aufnahmebeginn abgelehnt: Aufnahmezeitpunkt ist ungültig oder Start zu spät eingetroffen.",
        ),
        (
            "take",
            "Aufnahmebeginn abgelehnt: Aufnahmeauftrag passt nicht zum vorbereiteten Raum und Teilnehmer.",
        ),
    ] {
        let mut f = Fixture::new().await;
        let mut take = take(&f.room);
        let plan = f.prepare(&take).await;
        if case != "unacknowledged" {
            f.io.updates.send_replace(f.prepared(&plan));
            assert_eq!(f.session.flush(&f.clock)[0]["prepared"], true);
        }
        take.phase = "recording".into();
        take.ready = take.participants.clone();
        take.start_at = Some(f.clock.now_ms() + 1100.);
        match case {
            "clock" => f.clock.disconnected(),
            "timing" => take.start_at = Some(f.clock.now_ms() + 10_000.),
            "take" => take.command_id = Uuid::new_v4(),
            _ => {}
        }
        f.session.start(take.clone(), &f.clock);
        let Input::Interrupt(actual) = f.io.commands.try_recv().unwrap() else {
            panic!("{case}: a rejected start must interrupt instead of capturing")
        };
        assert_eq!(actual, reason, "{case}");
        f.session.start(take, &f.clock);
        assert!(f.io.commands.try_recv().is_err(), "{case}: duplicate start");
        assert!(f.session.active.as_ref().unwrap().started.is_none());
        assert!(f.session.active.as_ref().unwrap().retired);
        f.close().await;
    }
}

fn room() -> SavedRoom {
    SavedRoom {
        version: 1,
        endpoint: Endpoint::parse("http://127.0.0.1:43179").unwrap(),
        name: "Synthetic recorder".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    }
}
#[tokio::test]
async fn restored_joined_status_reconciles_old_take_without_capture_and_rejects_late_prepare() {
    let mut f = Fixture::new().await;
    let mut old = take(&f.room);
    old.phase = "recording".into();
    old.start_at = Some(f.clock.now_ms() + 100.0);
    f.session.restore_final_status(TakeStatus {
        recording_id: old.id,
        state: SourceState::Partial,
        sources: vec![],
    });
    f.session.reconcile(
        &state(&f.room, Some(old.clone())),
        &f.clock,
        f.room.credentials.participant_id,
    );
    let messages = f.session.flush(&f.clock);
    assert!(messages.iter().any(|m| m["type"] == "record.status"
        && m["status"]["recordingId"] == old.id.to_string()
        && m["status"]["state"] == "partial"));
    assert!(f.io.commands.try_recv().is_err());
    assert_eq!(f.session.snapshot().phase, Phase::Idle);
    f.session.reconcile(
        &state(&f.room, Some(old.clone())),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(
        !f.session
            .flush(&f.clock)
            .iter()
            .any(|m| m["type"] == "record.status")
    );
    f.session.connected();
    f.session.reconcile(
        &state(&f.room, Some(old.clone())),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(
        f.session
            .flush(&f.clock)
            .iter()
            .any(|m| m["type"] == "record.status")
    );
    let mut other = old.clone();
    other.id = Uuid::new_v4();
    f.session.connected();
    f.session.reconcile(
        &state(&f.room, Some(other)),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(
        !f.session
            .flush(&f.clock)
            .iter()
            .any(|m| m["type"] == "record.status")
    );
    old.phase = "preparing".into();
    old.start_at = None;
    f.session.prepare(
        old,
        &f.clock,
        f.room.credentials.room_id,
        f.room.credentials.participant_id,
        Quality::P1080,
        true,
    );
    assert!(f.io.commands.try_recv().is_err());
    assert!(
        f.session
            .flush(&f.clock)
            .iter()
            .any(|m| m["type"] == "record.ready" && m["ready"] == false)
    );
    f.close().await;
}
fn clock() -> SessionClock {
    let mut clock = SessionClock::new();
    clock.welcome("recording-test-epoch");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms();
        let t1 = clock.probe(now).unwrap();
        assert!(clock.accept(t1, now + 100., now + 100., now, "recording-test-epoch"));
    }
    clock
}

#[tokio::test]
async fn authenticated_interruption_starts_only_after_local_resume_and_preparation() {
    for stop_during_preparation in [false, true] {
        let mut f = Fixture::new().await;
        f.session.port.as_mut().unwrap().supports_resume = true;
        let mut previous = take(&f.room);
        previous.phase = "recording".into();
        previous.ready = previous.participants.clone();
        previous.start_at = Some(1.);
        let mut room = state(&f.room, Some(previous.clone()));
        let own = f.room.credentials.participant_id;
        if stop_during_preparation {
            room.peers[0].recording = Some(wire_recording(previous.id, "recording"));
        }
        let archive = Arc::new(Archive::open(f._root.path().join("resume-fixture")).unwrap());
        let (mut original, track) = crate::original_tests::fixture();
        original.recording_id = previous.id;
        original.participant_id = own;
        original.room_id = Some(room.room_id);
        original.created_at = previous.created_at.clone();
        archive.prepare(&original, &track).unwrap();
        f.session.set_archive(Some(archive));

        f.session.reconcile(&room, &f.clock, own);
        assert_eq!(f.session.resume_id(), Some(previous.id));
        assert!(f.session.flush(&f.clock).is_empty());
        assert!(f.io.commands.is_empty());

        f.session
            .resume(
                previous.clone(),
                &f.clock,
                room.room_id,
                own,
                Quality::P1080,
                true,
            )
            .unwrap();
        let Input::Prepare { plan, .. } = f.io.commands.try_recv().unwrap() else {
            panic!("expected local preparation");
        };
        assert!(plan.resumed());
        assert_eq!(plan.recording_id(), previous.id);
        assert!(f.session.resume_id().is_none());
        assert!(f.io.commands.is_empty());

        if stop_during_preparation {
            let take = room.take.as_mut().unwrap();
            take.phase = "stopping".into();
            take.stop_at = Some(250.);
        }
        f.session.reconcile(&room, &f.clock, own);
        f.io.updates.send_replace(f.prepared(&plan));
        let wire = f.session.flush(&f.clock);
        assert_eq!(wire.len(), 1);
        assert_eq!(wire[0]["type"], "record.status");
        if stop_during_preparation {
            assert!(matches!(f.io.commands.try_recv(), Ok(Input::Interrupt(_))));
            assert_eq!(wire[0]["status"]["state"], "partial");
        } else {
            let Input::Start(start) = f.io.commands.try_recv().unwrap() else {
                panic!("expected local start");
            };
            assert_eq!(start.server_start_ms(), 1.);
            assert!(start.local_start_ms() >= 0. && start.local_start_ms() <= f.clock.now_ms());
            assert_eq!(wire[0]["status"]["state"], "recording");
        }
        assert!(f.io.commands.is_empty());
        f.close().await;
    }
}
#[tokio::test]
async fn stale_own_capture_after_process_restart_becomes_partial_without_capture_and_allows_new_take()
 {
    let mut f = Fixture::new().await;
    let mut interrupted = take(&f.room);
    interrupted.phase = "recording".into();
    interrupted.start_at = Some(f.clock.now_ms() - 1000.);
    let mut resumed = state(&f.room, Some(interrupted.clone()));
    resumed.peers[0].recording = Some(wire_recording(interrupted.id, "recording"));
    let own = f.room.credentials.participant_id;
    f.session.reconcile(&resumed, &f.clock, own);
    let messages = f.session.flush(&f.clock);
    assert_eq!(messages.len(), 1);
    assert_eq!(
        messages[0]["status"]["recordingId"],
        interrupted.id.to_string()
    );
    assert_eq!(messages[0]["status"]["state"], "partial");
    assert_eq!(messages[0]["status"]["sources"], json!([]));
    let snapshot = f.session.snapshot();
    assert_eq!(snapshot.phase, Phase::Finished);
    assert_eq!(snapshot.recording_id, Some(interrupted.id));
    assert!(snapshot.reason.contains("unterbrochen"));
    assert!(snapshot.source_ready);
    assert!(snapshot.token.is_none());
    assert!(f.io.commands.try_recv().is_err());
    assert!(f.session.active.is_none());
    f.session.reconcile(&resumed, &f.clock, own);
    assert!(f.session.flush(&f.clock).is_empty());
    f.session.connected();
    f.session.reconcile(&resumed, &f.clock, own);
    assert_eq!(f.session.flush(&f.clock).len(), 1);
    f.session.prepare(
        interrupted,
        &f.clock,
        f.room.credentials.room_id,
        own,
        Quality::P1080,
        true,
    );
    assert_eq!(f.session.flush(&f.clock)[0]["ready"], false);
    assert!(f.io.commands.try_recv().is_err());
    let next = take(&f.room);
    let plan = f.prepare(&next).await;
    assert!(f.session.missed_take.is_none());
    assert!(f.session.snapshot().reason.is_empty());
    f.io.updates.send_replace(f.prepared(&plan));
    assert_eq!(f.session.flush(&f.clock)[0]["prepared"], true);
    f.close().await;
}
#[tokio::test]
async fn stale_capture_reconciliation_is_bound_to_own_connected_member_and_exact_current_take() {
    for invalid in 0..9 {
        let mut f = Fixture::new().await;
        let mut interrupted = take(&f.room);
        interrupted.phase = "recording".into();
        interrupted.start_at = Some(f.clock.now_ms() - 1000.);
        let mut resumed = state(&f.room, Some(interrupted.clone()));
        let mut own = f.room.credentials.participant_id;
        resumed.peers[0].recording = Some(wire_recording(interrupted.id, "recording"));
        match invalid {
            0 => own = Uuid::new_v4(),
            1 => resumed.take.as_mut().unwrap().participants.clear(),
            2 => resumed.peers[0].connected = false,
            3 => resumed.peers[0].recording.as_mut().unwrap().recording_id = Some(Uuid::new_v4()),
            4 => resumed.peers[0].recording.as_mut().unwrap().state = "saved".into(),
            5 => resumed.take.as_mut().unwrap().phase = "preparing".into(),
            6 => resumed.peers.clear(),
            7 => resumed.peers[0].recording = None,
            _ => resumed.peers[0].recording.as_mut().unwrap().recording_id = None,
        }
        f.session.reconcile(&resumed, &f.clock, own);
        assert!(f.session.flush(&f.clock).is_empty(), "case{invalid}");
        assert_eq!(f.session.snapshot().phase, Phase::Idle);
        assert!(f.io.commands.try_recv().is_err());
        f.close().await;
    }
}
#[tokio::test]
async fn saved_completion_wins_over_stale_server_capture_after_restart() {
    let mut f = Fixture::new().await;
    let mut interrupted = take(&f.room);
    interrupted.phase = "stopping".into();
    interrupted.start_at = Some(1.);
    interrupted.stop_at = Some(2.);
    let mut resumed = state(&f.room, Some(interrupted.clone()));
    resumed.peers[0].recording = Some(wire_recording(interrupted.id, "finalizing"));
    f.session.restore_final_status(TakeStatus {
        recording_id: interrupted.id,
        state: SourceState::Saved,
        sources: vec![],
    });
    f.session
        .reconcile(&resumed, &f.clock, f.room.credentials.participant_id);
    let messages = f.session.flush(&f.clock);
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["status"]["state"], "saved");
    assert!(f.session.missed_take.is_none());
    assert_eq!(f.session.snapshot().phase, Phase::Idle);
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}
#[tokio::test]
async fn normal_owned_completion_is_not_replaced_before_its_server_status_arrives() {
    let mut f = Fixture::new().await;
    let (active, started) = f.start().await;
    let mut finished = f.prepared(started.prepared());
    finished.phase = Phase::Finished;
    finished.status = Some(TakeStatus {
        recording_id: active.id,
        state: SourceState::Saved,
        sources: vec![],
    });
    f.io.updates.send_replace(finished);
    assert_eq!(f.session.flush(&f.clock)[0]["status"]["state"], "saved");
    assert!(f.session.active.is_none());
    let mut delayed = state(&f.room, Some(active.clone()));
    delayed.peers[0].recording = Some(wire_recording(active.id, "recording"));
    f.session
        .reconcile(&delayed, &f.clock, f.room.credentials.participant_id);
    assert!(f.session.missed_take.is_none());
    assert_eq!(
        f.session.snapshot().status.unwrap().state,
        SourceState::Saved
    );
    assert!(
        f.session
            .flush(&f.clock)
            .iter()
            .all(|m| m["status"]["state"] != "partial")
    );
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}
#[tokio::test]
async fn live_owned_capture_is_not_retired_by_reconciliation_and_stale_terminal_phases_are_partial()
{
    let mut f = Fixture::new().await;
    let (active, _) = f.start().await;
    let mut live = state(&f.room, Some(active.clone()));
    live.peers[0].recording = Some(wire_recording(active.id, "recording"));
    f.session
        .reconcile(&live, &f.clock, f.room.credentials.participant_id);
    assert_eq!(f.session.snapshot().phase, Phase::Recording);
    assert!(f.session.missed_take.is_none());
    assert!(
        f.session
            .flush(&f.clock)
            .iter()
            .all(|m| m["status"]["state"] != "partial")
    );
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
    for phase in ["stopping", "done"] {
        let mut f = Fixture::new().await;
        let mut interrupted = take(&f.room);
        interrupted.phase = phase.into();
        interrupted.start_at = Some(1.);
        interrupted.stop_at = Some(2.);
        let mut resumed = state(&f.room, Some(interrupted.clone()));
        resumed.peers[0].recording = Some(wire_recording(interrupted.id, "finalizing"));
        f.session
            .reconcile(&resumed, &f.clock, f.room.credentials.participant_id);
        assert_eq!(f.session.flush(&f.clock)[0]["status"]["state"], "partial");
        assert!(f.io.commands.try_recv().is_err());
        f.close().await;
    }
}
fn wire_recording(id: Uuid, state: &str) -> crate::RecordingState {
    serde_json::from_value(json!({"recordingId":id,"state":state})).unwrap()
}
fn take(room: &SavedRoom) -> RecorderTake {
    RecorderTake {
        id: Uuid::new_v4(),
        command_id: Uuid::new_v4(),
        created_at: "2026-11-03T12:00:00Z".into(),
        phase: "preparing".into(),
        participants: vec![room.credentials.participant_id],
        ready: vec![],
        excluded: Default::default(),
        start_at: None,
        stop_at: None,
        markers: Vec::new(),
    }
}
fn state(room: &SavedRoom, take: Option<RecorderTake>) -> RoomState {
    RoomState {
        room_id: room.credentials.room_id,
        name: None,
        quality: Some(Quality::P1080),
        archive_destination_id: Some(room.credentials.participant_id),
        take,
        peers: vec![Peer {
            id: room.credentials.participant_id,
            name: room.name.clone(),
            role: "host".into(),
            connected: true,
            connection_id: Some(Uuid::new_v4()),
            reconnecting: None,
            ready: true,
            archive_ready: true,
            recording: None,
        }],
    }
}
async fn port(scope: Scope) -> (Recorder, Io, watch::Sender<bool>) {
    let (sent, received) = oneshot::channel();
    let (release, mut released) = watch::channel(false);
    let recorder = Recorder::spawn(scope, move |scope, io| async move {
        drop(scope); // The wrapper must independently retain its leases.
        assert!(sent.send(io).is_ok());
        let _ = released.wait_for(|s| *s).await;
    });
    (recorder, received.await.unwrap(), release)
}
struct Fixture {
    _store: Arc<Store>,
    room: SavedRoom,
    clock: SessionClock,
    io: Io,
    session: Session,
    release: watch::Sender<bool>,
    _root: tempfile::TempDir,
}
impl Fixture {
    async fn new() -> Self {
        Self::with_archive(true).await
    }
    async fn with_archive(available: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let room = room();
        let clock = clock();
        let store =
            Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
        store.save(&room).unwrap();
        let archive =
            available.then(|| Arc::new(Archive::open(root.path().join("archive")).unwrap()));
        let lease = Arc::new(store.lease(&room).unwrap());
        let (port, io, release) = port(Scope::new(
            &room,
            clock.origin(),
            archive,
            lease,
            store.clone(),
        ))
        .await;
        io.updates.send_replace(RecorderSnapshot {
            phase: Phase::Idle,
            source_ready: true,
            ..Default::default()
        });
        let mut session = Session::new(Some(port));
        session.connected();
        session.reconcile(&state(&room, None), &clock, room.credentials.participant_id);
        Self {
            _store: store,
            room,
            clock,
            io,
            session,
            release,
            _root: root,
        }
    }
    async fn prepare(&mut self, take: &RecorderTake) -> PreparedTake {
        self.session.prepare(
            take.clone(),
            &self.clock,
            self.room.credentials.room_id,
            self.room.credentials.participant_id,
            Quality::P1080,
            true,
        );
        let Input::Prepare { plan, .. } = self.io.commands.recv().await.unwrap() else {
            panic!("prepare expected")
        };
        plan
    }
    fn prepared(&self, plan: &PreparedTake) -> RecorderSnapshot {
        RecorderSnapshot {
            phase: Phase::Prepared,
            source_ready: true,
            recording_id: Some(plan.recording_id()),
            token: Some(plan.token()),
            ..Default::default()
        }
    }
    async fn start(&mut self) -> (RecorderTake, StartedTake) {
        let mut take = take(&self.room);
        let plan = self.prepare(&take).await;
        self.io.updates.send_replace(self.prepared(&plan));
        assert_eq!(self.session.flush(&self.clock)[0]["prepared"], true);
        take.phase = "recording".into();
        take.ready = take.participants.clone();
        take.start_at = Some(self.clock.now_ms() + 1100.);
        self.session.start(take.clone(), &self.clock);
        let Input::Start(start) = self.io.commands.recv().await.unwrap() else {
            panic!("start expected")
        };
        let mut snapshot = self.prepared(&plan);
        snapshot.phase = Phase::Recording;
        snapshot.status = Some(TakeStatus {
            recording_id: take.id,
            state: SourceState::Recording,
            sources: vec![],
        });
        self.io.updates.send_replace(snapshot);
        self.session.flush(&self.clock);
        (take, start)
    }
    async fn close(&mut self) {
        self.release.send_replace(true);
        self.session.close(&self.clock).await;
    }
}
#[tokio::test(flavor = "current_thread")]
async fn positive_prepare_waits_for_the_matching_worker_and_duplicate_messages_do_not_spawn_work() {
    let mut f = Fixture::new().await;
    let take = take(&f.room);
    let plan = f.prepare(&take).await;
    assert!(f.session.flush(&f.clock).is_empty());
    let mut wrong = f.prepared(&plan);
    wrong.token = Some(Uuid::new_v4());
    wrong.status = Some(TakeStatus {
        recording_id: Uuid::new_v4(),
        state: SourceState::Recording,
        sources: vec![],
    });
    f.io.updates.send_replace(wrong);
    assert!(f.session.flush(&f.clock).is_empty());
    f.io.updates.send_replace(f.prepared(&plan));
    let ack = f.session.flush(&f.clock);
    assert_eq!(ack.len(), 1);
    assert_eq!(ack[0]["ready"], true);
    assert_eq!(ack[0]["prepared"], true);
    f.session.prepare(
        take.clone(),
        &f.clock,
        f.room.credentials.room_id,
        f.room.credentials.participant_id,
        Quality::P1080,
        true,
    );
    assert!(f.io.commands.try_recv().is_err());
    assert_eq!(f.session.flush(&f.clock)[0]["ready"], true);
    let mut contradictory = take;
    contradictory.command_id = Uuid::new_v4();
    f.session.prepare(
        contradictory,
        &f.clock,
        f.room.credentials.room_id,
        f.room.credentials.participant_id,
        Quality::P1080,
        true,
    );
    assert_eq!(f.session.flush(&f.clock)[0]["ready"], false);
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}
#[tokio::test(flavor = "current_thread")]
async fn terminal_failure_before_start_retracts_an_acknowledged_preparation() {
    let mut f = Fixture::new().await;
    let mut take = take(&f.room);
    let plan = f.prepare(&take).await;
    f.io.updates.send_replace(f.prepared(&plan));
    assert_eq!(f.session.flush(&f.clock)[0]["ready"], true);

    let mut failed = f.prepared(&plan);
    failed.source_ready = false;
    failed.phase = Phase::Finished;
    failed.reason = "Kamera vor Aufnahmestart getrennt.".into();
    failed.status = Some(TakeStatus {
        recording_id: take.id,
        state: SourceState::Failed,
        sources: vec![],
    });
    f.io.updates.send_replace(failed);
    let messages = f.session.flush(&f.clock);
    assert_eq!(
        messages[0],
        json!({
            "type": "record.ready",
            "recordingId": take.id,
            "ready": false,
            "reason": "Kamera vor Aufnahmestart getrennt."
        })
    );
    assert!(messages.iter().any(|message| {
        message["type"] == "record.status" && message["status"]["state"] == "failed"
    }));

    take.phase = "recording".into();
    take.ready = take.participants.clone();
    take.start_at = Some(f.clock.now_ms() + 1000.);
    f.session.start(take, &f.clock);
    assert!(f.session.flush(&f.clock).is_empty());
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}

#[tokio::test(flavor = "current_thread")]
async fn same_epoch_socket_retry_preserves_the_started_take_and_reconciles_stop_once() {
    let mut f = Fixture::new().await;
    let (take, start) = f.start().await;
    f.session.disconnected();
    f.clock.disconnected();
    f.clock.welcome("recording-test-epoch");
    assert!(f.clock.mapping(f.clock.now_ms()).is_none());
    f.session.connected();
    f.session.reconcile(
        &state(&f.room, Some(take.clone())),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(f.io.commands.try_recv().is_err());
    let mut stopped = take.clone();
    stopped.phase = "stopping".into();
    stopped.stop_at = Some(start.server_start_ms() + 1000.);
    f.session.reconcile(
        &state(&f.room, Some(stopped.clone())),
        &f.clock,
        f.room.credentials.participant_id,
    );
    let Input::Stop(stop) = f.io.commands.try_recv().unwrap() else {
        panic!("stop expected")
    };
    assert_eq!(stop.started().prepared().token(), start.prepared().token());
    f.session.reconcile(
        &state(&f.room, Some(stopped)),
        &f.clock,
        f.room.credentials.participant_id,
    );
    f.session.start(take, &f.clock);
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}
#[tokio::test(flavor = "current_thread")]
async fn epoch_change_interrupts_once_and_never_publishes_old_terminal_status_into_new_epoch() {
    let mut f = Fixture::new().await;
    let (take, start) = f.start().await;
    f.clock.welcome("replacement-epoch");
    f.session.connected();
    f.session.reconcile(
        &state(&f.room, None),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(matches!(f.io.commands.try_recv(), Ok(Input::Interrupt(_))));
    f.session.reconcile(
        &state(&f.room, None),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(f.io.commands.try_recv().is_err());
    let mut snapshot = f.prepared(start.prepared());
    snapshot.phase = Phase::Finished;
    snapshot.status = Some(TakeStatus {
        recording_id: take.id,
        state: SourceState::Partial,
        sources: vec![],
    });
    f.io.updates.send_replace(snapshot);
    assert!(f.session.flush(&f.clock).is_empty());
    assert!(f.session.active.is_none());
    assert!(!f.session.readiness(&f.clock, true).0);
    f.close().await;
}
#[tokio::test(flavor = "current_thread")]
async fn interrupted_preparation_cannot_ack_late_or_become_a_resumed_capture() {
    let mut f = Fixture::new().await;
    let take = take(&f.room);
    let plan = f.prepare(&take).await;
    f.session.disconnected();
    assert!(matches!(f.io.commands.try_recv(), Ok(Input::Interrupt(_))));
    f.io.updates.send_replace(f.prepared(&plan));
    assert!(f.session.flush(&f.clock).is_empty());
    let mut started = take;
    started.phase = "recording".into();
    started.ready = started.participants.clone();
    started.start_at = Some(f.clock.now_ms() + 1100.);
    f.session.start(started.clone(), &f.clock);
    f.session.reconcile(
        &state(&f.room, Some(started)),
        &f.clock,
        f.room.credentials.participant_id,
    );
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}
#[tokio::test(flavor = "current_thread")]
async fn live_only_port_declines_original_prepare_without_closing_media_or_creating_archive() {
    let mut f = Fixture::with_archive(false).await;
    assert_eq!(
        f.session.readiness(&f.clock, false),
        (false, "Originalablage nicht verfügbar.".into())
    );
    let take = take(&f.room);
    f.session.prepare(
        take.clone(),
        &f.clock,
        f.room.credentials.room_id,
        f.room.credentials.participant_id,
        Quality::P1080,
        false,
    );
    let messages = f.session.flush(&f.clock);
    assert!(messages.iter().any(|m| m["type"] == "record.ready"
        && m["recordingId"] == take.id.to_string()
        && m["ready"] == false
        && m["reason"] == "Originalablage nicht verfügbar."));
    assert!(f.io.commands.try_recv().is_err());
    assert!(!*f.io.shutdown.borrow());
    assert_eq!(f.session.snapshot().phase, Phase::Idle);
    assert!(f.session.port.as_ref().unwrap().alive());
    assert!(!f._root.path().join("archive").exists());
    f.close().await;
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_close_retains_real_join_profile_identity_and_optional_archive_until_handler_exit()
 {
    for available in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("profile");
        let locks = root.path().join("locks");
        let store = Arc::new(Store::open(&profile, &locks).unwrap());
        let room = room();
        store.save(&room).unwrap();
        let archive =
            available.then(|| Arc::new(Archive::open(root.path().join("archive")).unwrap()));
        let lease = Arc::new(store.lease(&room).unwrap());
        let (mut port, io, release) =
            port(Scope::new(&room, Instant::now(), archive, lease, store)).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(5), port.close())
                .await
                .is_err()
        );
        assert!(*io.shutdown.borrow());
        assert!(port.task.is_some());
        assert_eq!(
            Store::open(&profile, &locks).err(),
            Some(crate::Error::ProfileInUse)
        );
        let other = Store::open(root.path().join("other"), &locks).unwrap();
        assert_eq!(other.lease(&room).err(), Some(crate::Error::IdentityInUse));
        if available {
            assert!(matches!(
                Archive::open(root.path().join("archive")),
                Err(crate::originals::OriginalError::Busy)
            ));
        } else {
            assert!(!root.path().join("archive").exists());
        }
        release.send_replace(true);
        port.close().await;
        assert!(Store::open(&profile, &locks).is_ok());
        assert!(other.lease(&room).is_ok());
        if available {
            assert!(Archive::open(root.path().join("archive")).is_ok());
        } else {
            assert!(!root.path().join("archive").exists());
        }
    }
}
#[tokio::test(flavor = "current_thread")]
async fn full_control_queue_requests_owned_shutdown_instead_of_losing_a_stop() {
    let mut f = Fixture::new().await;
    let port = f.session.port.as_ref().unwrap();
    for _ in 0..4 {
        assert!(port.send(Input::Interrupt("synthetic".into())));
    }
    assert!(!port.send(Input::Interrupt("overflow".into())));
    assert!(*f.io.shutdown.borrow());
    assert!(!f.session.readiness(&f.clock, true).0);
    f.close().await;
}
#[tokio::test(flavor = "current_thread")]
async fn failed_preparation_is_explicitly_declined_and_cannot_be_reopened_as_a_new_worker() {
    let mut f = Fixture::new().await;
    let take = take(&f.room);
    let plan = f.prepare(&take).await;
    let mut snapshot = f.prepared(&plan);
    snapshot.phase = Phase::Finished;
    snapshot.status = Some(TakeStatus {
        recording_id: take.id,
        state: SourceState::Failed,
        sources: vec![],
    });
    f.io.updates.send_replace(snapshot);
    let messages = f.session.flush(&f.clock);
    assert!(
        messages
            .iter()
            .any(|m| m["type"] == "record.ready" && m["ready"] == false)
    );
    assert!(
        messages
            .iter()
            .any(|m| m["type"] == "record.status" && m["status"]["state"] == "failed")
    );
    assert!(f.session.active.is_none());
    f.session.prepare(
        take,
        &f.clock,
        f.room.credentials.room_id,
        f.room.credentials.participant_id,
        Quality::P1080,
        true,
    );
    assert_eq!(f.session.flush(&f.clock)[0]["ready"], false);
    assert!(f.io.commands.try_recv().is_err());
    f.close().await;
}
