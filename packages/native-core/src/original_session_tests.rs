use crate::{Peer, RoomState, RoomTake, original_worker::Worker, originals::*};
use std::{
    fs,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use uuid::Uuid;

pub(crate) fn room() -> RoomState {
    let host = Uuid::new_v4();
    let peers = [host, Uuid::new_v4(), Uuid::new_v4()]
        .into_iter()
        .enumerate()
        .map(|(i, id)| Peer {
            id,
            name: if i == 0 {
                "Host ÄΩ 😀"
            } else {
                "Gleicher Gastname"
            }
            .into(),
            role: if i == 0 { "host" } else { "guest" }.into(),
            connected: true,
            connection_id: Some(Uuid::new_v4()),
            reconnecting: None,
            ready: false,
            archive_ready: false,
            recording: None,
        })
        .collect::<Vec<_>>();
    RoomState {
        room_id: Uuid::new_v4(),
        name: Some("Synthetische Sitzung".into()),
        quality: None,
        archive_destination_id: Some(host),
        take: Some(RoomTake {
            id: Uuid::new_v4(),
            created_at: "2026-11-04T00:00:00.000Z".into(),
            command_id: Uuid::new_v4(),
            phase: "recording".into(),
            participants: peers.iter().map(|p| p.id).collect(),
            ready: peers.iter().map(|p| p.id).collect(),
            excluded: Default::default(),
            start_at: None,
            stop_at: None,
            markers: Vec::new(),
        }),
        peers,
    }
}
fn own(s: &RoomState) -> Uuid {
    s.archive_destination_id.unwrap()
}
pub(crate) fn remember_recording(a: &Archive, r: &Recording) {
    let mut state = room();
    state.room_id = r.room_id.unwrap_or(state.room_id);
    state.peers[0].id = r.participant_id;
    state.peers[0].name = r.participant_name.clone();
    state.archive_destination_id = Some(r.participant_id);
    let take = state.take.as_mut().unwrap();
    take.id = r.recording_id;
    take.participants = state.peers.iter().map(|p| p.id).collect();
    take.ready.clone_from(&take.participants);
    a.remember_session(&state, r.participant_id, |_| {})
        .unwrap();
}
fn path(root: &std::path::Path, s: &RoomState) -> std::path::PathBuf {
    root.join("local")
        .join(s.take.as_ref().unwrap().id.to_string())
        .join("session.json")
}

#[test]
fn session_roster_persists_expected_members_without_any_media_and_reopens_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let state = room();
    let host = own(&state);
    let archive = Archive::open(dir.path()).unwrap();
    let mut stages = vec![];
    let manifest = archive
        .remember_session(&state, host, |s| stages.push(s))
        .unwrap()
        .unwrap();
    assert_eq!(stages, [SessionStage::FileSynced, SessionStage::Published]);
    assert_eq!(manifest.participants.len(), 3);
    assert_eq!(
        manifest
            .participants
            .iter()
            .filter(|p| p.role == "host")
            .count(),
        1
    );
    assert!(manifest.participants.windows(2).all(|p| p[0].id < p[1].id));
    assert!(
        manifest.duration_ms.is_none()
            && manifest
                .participants
                .iter()
                .all(|p| p.state.is_none() && p.bytes.is_none())
    );
    assert!(archive.catalog().unwrap().is_empty());
    assert_eq!(archive.sessions().unwrap().len(), 1);
    let bytes = fs::read(path(dir.path(), &state)).unwrap();
    let modified = fs::metadata(path(dir.path(), &state))
        .unwrap()
        .modified()
        .unwrap();
    drop(archive);
    let archive = Archive::open(dir.path()).unwrap();
    assert_eq!(
        archive.session(manifest.recording_id).unwrap().unwrap(),
        manifest
    );
    assert_eq!(
        archive
            .remember_session(&state, host, |_| panic!("repeat must not write"))
            .unwrap()
            .unwrap(),
        manifest
    );
    assert_eq!(fs::read(path(dir.path(), &state)).unwrap(), bytes);
    assert_eq!(
        fs::metadata(path(dir.path(), &state))
            .unwrap()
            .modified()
            .unwrap(),
        modified
    );
}

#[test]
fn session_roster_keeps_initial_names_and_members_across_progress_disconnect_and_reorder() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = room();
    let host = own(&state);
    let archive = Archive::open(dir.path()).unwrap();
    let initial = archive
        .remember_session(&state, host, |_| {})
        .unwrap()
        .unwrap();
    state.peers[1].name = "Umbenannt".into();
    state.peers.reverse();
    state.peers.retain(|p| {
        p.id != initial
            .participants
            .iter()
            .find(|p| p.role == "guest")
            .unwrap()
            .id
    });
    state.take.as_mut().unwrap().participants.reverse();
    state.take.as_mut().unwrap().phase = "done".into();
    state.take.as_mut().unwrap().start_at = Some(100.);
    state.take.as_mut().unwrap().stop_at = Some(200.);
    assert_eq!(
        archive
            .remember_session(&state, host, |_| panic!("unchanged membership"))
            .unwrap()
            .unwrap(),
        initial
    );
    assert!(archive.catalog().unwrap().is_empty());
}

#[test]
fn session_roster_conflicts_never_replace_members_room_time_or_existing_invalid_evidence() {
    for variant in 0..7 {
        let dir = tempfile::tempdir().unwrap();
        let mut state = room();
        let host = own(&state);
        let archive = Archive::open(dir.path()).unwrap();
        archive.remember_session(&state, host, |_| {}).unwrap();
        let target = path(dir.path(), &state);
        match variant {
            0 => {
                state.take.as_mut().unwrap().participants.pop();
                state.take.as_mut().unwrap().ready.pop();
            }
            1 => state.room_id = Uuid::new_v4(),
            2 => state.take.as_mut().unwrap().created_at = "2026-11-04T01:00:00Z".into(),
            3 => fs::write(&target, b"{broken").unwrap(),
            4 => fs::write(&target, b"").unwrap(),
            5 => fs::write(&target, vec![b' '; 65537]).unwrap(),
            _ => {
                let mut m: SessionManifest =
                    serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
                m.recording_id = Uuid::new_v4();
                fs::write(&target, serde_json::to_vec(&m).unwrap()).unwrap();
            }
        }
        let before = fs::read(&target).unwrap();
        assert!(archive.remember_session(&state, host, |_| {}).is_err());
        assert_eq!(fs::read(&target).unwrap(), before);
        if variant >= 3 {
            let entries = archive.sessions().unwrap();
            assert_eq!(entries.len(), 1);
            assert!(entries[0].manifest.is_none() && entries[0].issue.is_some());
        }
    }
}

#[test]
fn archive_only_host_freezes_the_final_writer_list() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let mut state = room();
    let host = own(&state);
    let guest = state.peers[1].id;
    let take = state.take.as_mut().unwrap();
    take.phase = "preparing".into();
    take.ready = vec![guest];
    assert!(
        archive
            .remember_session(&state, host, |_| {})
            .unwrap()
            .is_none()
    );

    let take = state.take.as_mut().unwrap();
    take.phase = "recording".into();
    take.participants = vec![guest];
    let manifest = archive
        .remember_session(&state, host, |_| {})
        .unwrap()
        .unwrap();
    assert_eq!(manifest.participants.len(), 1);
    assert_eq!(manifest.participants[0].id, guest);
    assert_eq!(manifest.participants[0].role, "guest");
    assert_eq!(
        archive
            .remember_session(&state, host, |_| panic!("already saved"))
            .unwrap(),
        Some(manifest)
    );
}

#[test]
fn session_roster_authority_and_shape_are_checked_without_creating_media_or_guest_rosters() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let state = room();
    let guest = state.peers[1].id;
    assert!(
        archive
            .remember_session(&state, guest, |_| {})
            .unwrap()
            .is_none()
    );
    let mut no_take = state.clone();
    no_take.take = None;
    assert!(
        archive
            .remember_session(&no_take, own(&state), |_| {})
            .unwrap()
            .is_none()
    );
    let mut no_host = state.clone();
    no_host.peers[0].connected = false;
    assert!(
        archive
            .remember_session(&no_host, own(&state), |_| {})
            .unwrap()
            .is_none()
    );
    for variant in 0..6 {
        let mut bad = state.clone();
        match variant {
            0 => bad.take.as_mut().unwrap().participants.push(guest),
            1 => bad.take.as_mut().unwrap().created_at = "not a UTC time".into(),
            2 => bad.take.as_mut().unwrap().participants.push(Uuid::nil()),
            3 => bad.peers[1].name = "😀".repeat(31),
            4 => bad.peers[1].role = "host".into(),
            _ => bad.room_id = Uuid::nil(),
        };
        assert!(archive.remember_session(&bad, own(&state), |_| {}).is_err());
    }
    assert!(!dir.path().join("local").exists());
    let id = Uuid::new_v4();
    assert!(archive.session(id).unwrap().is_none());
    assert!(!dir.path().join("local").exists());
}

#[test]
fn session_roster_lock_and_noclobber_commit_preserve_a_competing_file() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let state = room();
    let host = own(&state);
    let target = path(dir.path(), &state);
    let result = archive.remember_session(&state, host, |stage| {
        if stage == SessionStage::FileSynced {
            assert_eq!(
                archive.remember_session(&state, host, |_| {}),
                Err(OriginalError::Busy)
            );
            fs::write(&target, b"private competing evidence").unwrap();
        }
    });
    assert_eq!(result, Err(OriginalError::Conflict));
    assert_eq!(fs::read(&target).unwrap(), b"private competing evidence");
}

#[test]
fn session_roster_read_limits_and_optional_web_fields_fail_closed_without_losing_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let state = room();
    let mut m = archive
        .remember_session(&state, own(&state), |_| {})
        .unwrap()
        .unwrap();
    let target = path(dir.path(), &state);
    m.duration_ms = Some(1500.);
    m.participants[0].state = Some("partial".into());
    m.participants[0].bytes = Some(123);
    fs::write(&target, serde_json::to_vec(&m).unwrap()).unwrap();
    assert_eq!(archive.session(m.recording_id).unwrap().unwrap(), m);
    for variant in 0..4 {
        let mut invalid = m.clone();
        match variant {
            0 => invalid.participants.push(invalid.participants[0].clone()),
            1 => invalid.participants[0].bytes = Some(9_007_199_254_740_992),
            2 => invalid.duration_ms = Some(-1.),
            _ => invalid.participants[0].state = Some("idle".into()),
        };
        fs::write(&target, serde_json::to_vec(&invalid).unwrap()).unwrap();
        let before = fs::read(&target).unwrap();
        assert!(archive.session(m.recording_id).is_err());
        assert!(
            archive
                .remember_session(&state, own(&state), |_| {})
                .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), before);
    }
}

#[test]
fn session_roster_does_not_upgrade_a_participant_export_to_session_or_retirement_proof() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path().join("source")).unwrap();
    let mut state = room();
    let (r, t) = crate::original_tests::fixture();
    state.take.as_mut().unwrap().id = r.recording_id;
    archive
        .remember_session(&state, own(&state), |_| {})
        .unwrap();
    crate::original_tests::audio(&archive, &r, &t, 0, 0, &[0.125; 960]).unwrap();
    let target = dir.path().join("destination");
    fs::create_dir(&target).unwrap();
    let exported = archive
        .export_recording(
            r.recording_id,
            r.participant_id,
            &target,
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(
        !exported.manifest.session_membership_verified && !exported.manifest.retirement_allowed
    );
    assert!(
        exported
            .manifest
            .metadata
            .iter()
            .all(|m| m.path != "session.json")
    );
    assert_eq!(
        archive.sessions().unwrap()[0]
            .manifest
            .as_ref()
            .unwrap()
            .participants
            .len(),
        3
    );
}

#[test]
fn session_roster_sidecars_do_not_reduce_the_catalogs_32_participant_budget() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let mut state = room();
    while state.peers.len() < 32 {
        let mut peer = state.peers[1].clone();
        peer.id = Uuid::new_v4();
        state.peers.push(peer);
    }
    state.take.as_mut().unwrap().participants = state.peers.iter().map(|p| p.id).collect();
    archive
        .remember_session(&state, own(&state), |_| {})
        .unwrap();
    let base = path(dir.path(), &state).parent().unwrap().to_path_buf();
    let (mut r, _) = crate::original_tests::fixture();
    r.recording_id = state.take.as_ref().unwrap().id;
    for peer in &state.peers {
        r.participant_id = peer.id;
        let target = base.join(peer.id.to_string());
        fs::create_dir(&target).unwrap();
        fs::write(
            target.join("recording.json"),
            serde_json::to_vec(&r).unwrap(),
        )
        .unwrap();
    }
    fs::write(
        base.join(".pending-session-roster-private"),
        b"private crash evidence",
    )
    .unwrap();
    assert_eq!(archive.catalog().unwrap().len(), 32);
    assert_eq!(
        archive.sessions().unwrap()[0]
            .manifest
            .as_ref()
            .unwrap()
            .participants
            .len(),
        32
    );
    let extra = base.join(Uuid::new_v4().to_string());
    fs::create_dir(&extra).unwrap();
    assert!(matches!(archive.catalog(), Err(OriginalError::Limit)));
    assert_eq!(
        fs::read(base.join(".pending-session-roster-private")).unwrap(),
        b"private crash evidence"
    );
}

#[tokio::test]
async fn session_roster_worker_cancelled_wait_and_close_keep_archive_until_actual_io_end() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let state = room();
    let host = own(&state);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let reached = Arc::new(tokio::sync::Notify::new());
    struct Unblock(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Unblock {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap() = true;
            self.0.1.notify_all();
        }
    }
    let _unblock = Unblock(gate.clone());
    let held = gate.clone();
    let ready = reached.clone();
    let mut worker = Worker::start_sessions_with_progress(archive, move |stage| {
        if stage == SessionStage::FileSynced {
            ready.notify_one();
            let (lock, condition) = &*held;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condition
                    .wait_timeout(released, Duration::from_secs(10))
                    .unwrap()
                    .0;
            }
        }
    })
    .unwrap();
    let handle = worker.handle();
    let request = tokio::spawn(async move { handle.remember_session(state, host).await });
    tokio::time::timeout(Duration::from_secs(5), reached.notified())
        .await
        .unwrap();
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    for _ in 0..2 {
        assert!(
            tokio::time::timeout(Duration::from_millis(20), worker.close())
                .await
                .is_err()
        );
        assert!(matches!(
            Archive::open(dir.path()),
            Err(OriginalError::Busy)
        ));
    }
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    worker.close().await.unwrap();
    worker.close().await.unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    assert_eq!(archive.sessions().unwrap().len(), 1);
}

#[cfg(feature = "rtc")]
#[tokio::test]
async fn session_roster_room_worker_holds_profile_and_identity_through_cancelled_close() {
    let dir = tempfile::tempdir().unwrap();
    let state = room();
    let host = own(&state);
    let profile =
        Arc::new(crate::Store::open(dir.path().join("profile"), dir.path().join("locks")).unwrap());
    let saved = crate::SavedRoom {
        version: 1,
        endpoint: crate::Endpoint::parse("http://127.0.0.1:43179").unwrap(),
        name: "Synthetic host".into(),
        credentials: crate::Credentials {
            room_id: state.room_id,
            participant_id: host,
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    let identity = Arc::new(profile.lease(&saved).unwrap());
    let archive = Arc::new(Archive::open(dir.path().join("originals")).unwrap());
    let (entered, ready) = tokio::sync::oneshot::channel();
    let entered = Mutex::new(Some(entered));
    let (release, resume) = std::sync::mpsc::sync_channel(1);
    let mut worker =
        Worker::start_room_sessions_with_progress(archive, profile, identity, move |stage| {
            if stage == SessionStage::FileSynced {
                entered.lock().unwrap().take().unwrap().send(()).unwrap();
                resume.recv_timeout(Duration::from_secs(10)).unwrap();
            }
        })
        .unwrap();
    let handle = worker.handle();
    let writing = tokio::spawn(async move { handle.remember_session(state, host).await });
    ready.await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(20), worker.close())
            .await
            .is_err()
    );
    assert!(matches!(
        crate::Store::open(dir.path().join("profile"), dir.path().join("locks")),
        Err(crate::Error::ProfileInUse)
    ));
    let other =
        crate::Store::open(dir.path().join("other-profile"), dir.path().join("locks")).unwrap();
    assert!(matches!(
        other.lease(&saved),
        Err(crate::Error::IdentityInUse)
    ));
    release.send(()).unwrap();
    worker.close().await.unwrap();
    assert!(writing.await.unwrap().is_err());
    assert!(crate::Store::open(dir.path().join("profile"), dir.path().join("locks")).is_ok());
    assert!(other.lease(&saved).is_ok());
    assert!(Archive::open(dir.path().join("originals")).is_ok());
}
