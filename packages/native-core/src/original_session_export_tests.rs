use super::*;
use crate::{
    RoomState,
    original_tests::{audio, fixture, video_fixture},
};
use std::sync::atomic::Ordering;

fn setup(a: &Archive) -> RoomState {
    let state = crate::original_session_tests::room();
    a.remember_session(&state, state.archive_destination_id.unwrap(), |_| {})
        .unwrap();
    state
}
fn put(a: &Archive, state: &RoomState, id: Uuid, mode: u8) -> (Recording, Track) {
    let (mut r, mut t) = fixture();
    r.recording_id = state.take.as_ref().unwrap().id;
    r.participant_id = id;
    r.participant_name = "Gleicher Gastname".into();
    r.room_id = Some(state.room_id);
    t.sample_rate = Some(1000);
    if mode == 3 {
        let (_, v, config) = video_fixture();
        r.track_ids.push(v.track_id);
        let mut video = a.avc(&r, &v, 0, 0, &config).unwrap();
        video
            .packet(0, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
            .unwrap();
        video.finish(|_| {}).unwrap();
    }
    a.prepare(&r, &t).unwrap();
    if mode != 0 {
        let segment = audio(a, &r, &t, 0, 0, &[0.25, -0.0].repeat(1000)).unwrap();
        if mode == 2 {
            let completion =
                crate::original_completion_tests::completion(&r, &t, &[segment], 1000.0);
            assert!(a.finish(&r, &completion).unwrap().complete);
        }
    }
    (r, t)
}
fn run(a: &Archive, state: &RoomState, destination: &Path) -> Result<SessionExport> {
    a.export_session(
        state.take.as_ref().unwrap().id,
        destination,
        &AtomicBool::new(false),
        |_| {},
    )
}
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    fn walk(root: &Path, out: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>) {
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_none_or(|s| s != "lock") {
                out.push((
                    path.clone(),
                    fs::read(&path).unwrap(),
                    fs::metadata(path).unwrap().modified().unwrap(),
                ));
            }
        }
    }
    let mut out = vec![];
    walk(root, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
fn marker(root: &Path) -> bool {
    fs::read_dir(root)
        .unwrap()
        .any(|e| e.unwrap().path().join("session-export.json").is_file())
}
fn populated(a: &Archive, state: &RoomState) {
    for p in &state.peers {
        put(a, state, p.id, 3);
    }
}

#[test]
fn session_export_maps_missing_empty_partial_and_extra_ids_without_invented_completeness() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let state = setup(&a);
    put(&a, &state, state.peers[0].id, 3);
    put(&a, &state, state.peers[1].id, 0);
    let extra = Uuid::new_v4();
    put(&a, &state, extra, 1);
    let before = snapshot(src.path());
    let out = run(&a, &state, dst.path()).unwrap();
    let m = &out.manifest;
    assert_eq!(m.scope, "session");
    assert!(m.roster_verified);
    assert!(
        !m.source_complete && !m.timeline_aligned && !m.retirement_allowed && !m.uncommitted_copied
    );
    assert_eq!(m.additional_participants, [extra]);
    for (i, status) in [
        SessionExportStatus::Partial,
        SessionExportStatus::Empty,
        SessionExportStatus::Missing,
    ]
    .into_iter()
    .enumerate()
    {
        let p = m
            .participants
            .iter()
            .find(|p| p.id == state.peers[i].id)
            .unwrap();
        assert_eq!(p.status, status);
        assert_eq!(p.name, state.peers[i].name);
        assert_eq!(p.package.is_some(), i != 2);
        if i == 0 {
            assert_eq!(p.media_files, 2);
        }
        if i == 1 {
            assert_eq!(p.media_files, 0);
            assert!(p.metadata_files > 0);
        }
    }
    assert_eq!(snapshot(src.path()), before);
    let base = src.path().join("local").join(m.recording_id.to_string());
    assert!(!base.join(state.peers[2].id.to_string()).exists());
    assert_eq!(
        fs::read(base.join("session.json")).unwrap(),
        fs::read(out.directory.join("session.json")).unwrap()
    );
    let parsed: SessionExportManifest =
        serde_json::from_slice(&fs::read(out.directory.join("session-export.json")).unwrap())
            .unwrap();
    assert_eq!(parsed, *m);
}
#[test]
fn session_export_requires_every_expected_complete_source_and_no_extra_id_for_complete() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let state = setup(&a);
    for p in &state.peers {
        put(&a, &state, p.id, 2);
    }
    let first = run(&a, &state, dst.path()).unwrap();
    assert!(first.manifest.source_complete);
    assert!(
        first
            .manifest
            .participants
            .iter()
            .all(|p| p.status == SessionExportStatus::Complete)
    );
    assert!(!first.manifest.retirement_allowed);
    put(&a, &state, Uuid::new_v4(), 1);
    let next = run(&a, &state, dst.path()).unwrap();
    assert_ne!(first.directory, next.directory);
    assert!(!next.manifest.source_complete);
    assert_eq!(next.manifest.additional_participants.len(), 1);
}
#[test]
fn session_export_roster_only_reopens_without_creating_missing_participants() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let state = setup(&a);
    let before = snapshot(src.path());
    let first = run(&a, &state, dst.path()).unwrap();
    assert!(
        first
            .manifest
            .participants
            .iter()
            .all(|p| p.status == SessionExportStatus::Missing && p.package.is_none())
    );
    assert!(!first.manifest.source_complete);
    assert_eq!(snapshot(src.path()), before);
    drop(a);
    let a = Archive::open(src.path()).unwrap();
    assert_eq!(
        run(&a, &state, dst.path()).unwrap().manifest,
        first.manifest
    );
}
#[test]
fn session_export_repeat_preserves_all_bytes_times_and_any_changed_target_conflicts() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let state = setup(&a);
    populated(&a, &state);
    let before = snapshot(src.path());
    for role in 0..5 {
        let dst = tempfile::tempdir().unwrap();
        let first = run(&a, &state, dst.path()).unwrap();
        let files = snapshot(&first.directory);
        assert_eq!(
            run(&a, &state, dst.path()).unwrap().manifest,
            first.manifest
        );
        assert_eq!(snapshot(&first.directory), files);
        let child = first.directory.join(
            &first.manifest.participants[0]
                .package
                .as_ref()
                .unwrap()
                .file,
        );
        let child_manifest: RecordingExportManifest =
            serde_json::from_slice(&fs::read(&child).unwrap()).unwrap();
        let path = match role {
            0 => first.directory.join("session.json"),
            1 => first.directory.join("session-export.json"),
            2 => child.clone(),
            3 => child.parent().unwrap().join(&child_manifest.media[0].file),
            _ => child
                .parent()
                .unwrap()
                .join(&child_manifest.metadata[0].output.file),
        };
        let mut changed = fs::read(&path).unwrap();
        changed[0] ^= 1;
        fs::write(&path, &changed).unwrap();
        assert_eq!(run(&a, &state, dst.path()).err(), Some(Error::Conflict));
        assert_eq!(fs::read(path).unwrap(), changed);
        assert_eq!(snapshot(src.path()), before);
    }
}
#[test]
fn session_export_cancellation_at_each_stage_retries_and_late_commit_remains_success() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let state = setup(&a);
    populated(&a, &state);
    let before = snapshot(src.path());
    for boundary in [
        SessionExportStage::SourceVerified,
        SessionExportStage::RosterSynced,
        SessionExportStage::RosterPublished,
        SessionExportStage::MediaSynced,
        SessionExportStage::MediaPublished,
        SessionExportStage::MetadataSynced,
        SessionExportStage::MetadataPublished,
        SessionExportStage::ParticipantPublished,
        SessionExportStage::ManifestSynced,
        SessionExportStage::ManifestPublished,
    ] {
        let dst = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let mut reached = false;
        let result = a.export_session(state.take.as_ref().unwrap().id, dst.path(), &cancel, |s| {
            if s == boundary {
                reached = true;
                cancel.store(true, Ordering::Release);
            }
        });
        assert!(reached);
        let late = boundary == SessionExportStage::ManifestPublished;
        assert_eq!(result.is_ok(), late);
        if !late {
            assert_eq!(result.err(), Some(Error::Cancelled));
        }
        assert_eq!(marker(dst.path()), late);
        let done = run(&a, &state, dst.path()).unwrap();
        assert!(done.directory.join("session-export.json").is_file());
        assert_eq!(
            done.manifest
                .participants
                .iter()
                .map(|p| p.media_files)
                .sum::<usize>(),
            6
        );
        assert_eq!(snapshot(src.path()), before);
    }
}
#[test]
fn session_export_rechecks_roster_and_inventory_after_child_commit() {
    for role in 0..3 {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let state = setup(&a);
        populated(&a, &state);
        let id = state.take.as_ref().unwrap().id;
        let base = src.path().join("local").join(id.to_string());
        let mut changed = false;
        let result = a.export_session(id, dst.path(), &AtomicBool::new(false), |s| {
            if s == SessionExportStage::ParticipantPublished && !changed {
                changed = true;
                if role == 0 {
                    let path = base.join("session.json");
                    let mut raw = fs::read(&path).unwrap();
                    raw.push(b' ');
                    fs::write(path, raw).unwrap();
                } else if role == 1 {
                    fs::create_dir(base.join(Uuid::new_v4().to_string())).unwrap();
                } else {
                    fs::remove_file(base.join("session.json")).unwrap();
                }
            }
        });
        assert!(changed);
        assert!(result.is_err());
        assert!(!marker(dst.path()));
    }
}
#[test]
fn session_export_rechecks_earlier_child_sources_outputs_and_marker_after_last_child() {
    for role in 0..3 {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let state = setup(&a);
        populated(&a, &state);
        let id = state.take.as_ref().unwrap().id;
        let first_id = state.peers.iter().map(|p| p.id).min().unwrap();
        let mut count = 0;
        let mut changed_path = None;
        let result = a.export_session(id, dst.path(), &AtomicBool::new(false), |s| {
            if s != SessionExportStage::ParticipantPublished {
                return;
            }
            count += 1;
            if count != 3 {
                return;
            }
            let session = fs::read_dir(dst.path())
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            let path = if role == 0 {
                let dir = a.participant(id, first_id, false).unwrap().join("events");
                fs::create_dir_all(&dir).unwrap();
                let path = dir.join(format!("{}.json", Uuid::new_v4()));
                fs::write(&path, br#"{"type":"mute","localMs":12}"#).unwrap();
                path
            } else {
                let child = fs::read_dir(&session)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .find(|p| {
                        let path = p.join("recording-export.json");
                        path.is_file()
                            && serde_json::from_slice::<RecordingExportManifest>(
                                &fs::read(path).unwrap(),
                            )
                            .unwrap()
                            .report
                            .recording
                            .participant_id
                                == first_id
                    })
                    .unwrap();
                let path = if role == 1 {
                    child.join("recording-export.json")
                } else {
                    let m: RecordingExportManifest = serde_json::from_slice(
                        &fs::read(child.join("recording-export.json")).unwrap(),
                    )
                    .unwrap();
                    child.join(&m.media[0].file)
                };
                let mut raw = fs::read(&path).unwrap();
                raw[0] ^= 1;
                fs::write(&path, raw).unwrap();
                path
            };
            changed_path = Some(path);
        });
        assert_eq!(count, 3);
        assert!(changed_path.unwrap().is_file());
        assert_eq!(result.err(), Some(Error::Conflict));
        assert!(!marker(dst.path()));
    }
}
#[test]
fn session_export_all_source_leases_and_roster_lease_cover_every_participant() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let state = setup(&a);
    let recordings: Vec<_> = state
        .peers
        .iter()
        .map(|p| put(&a, &state, p.id, 1).0)
        .collect();
    let id = state.take.as_ref().unwrap().id;
    a.export_session(id, dst.path(), &AtomicBool::new(false), |s| {
        if s == SessionExportStage::SourceVerified || s == SessionExportStage::ManifestPublished {
            for r in &recordings {
                assert_eq!(a.capture_lease(r).err(), Some(Error::Busy));
            }
            assert_eq!(
                a.remember_session(&state, state.archive_destination_id.unwrap(), |_| {})
                    .err(),
                Some(Error::Busy)
            );
        }
    })
    .unwrap();
    for r in &recordings {
        assert!(a.capture_lease(r).is_ok());
    }
    let capture = a.capture_lease(&recordings[2]).unwrap();
    let empty_dst = tempfile::tempdir().unwrap();
    assert_eq!(run(&a, &state, empty_dst.path()).err(), Some(Error::Busy));
    assert!(fs::read_dir(empty_dst.path()).unwrap().next().is_none());
    drop(capture);
    assert!(run(&a, &state, empty_dst.path()).is_ok());
}
#[test]
fn session_export_invalid_identity_room_roster_and_limits_fail_before_target_writes() {
    for role in 0..6 {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let state = setup(&a);
        let (r, _) = put(&a, &state, state.peers[0].id, 1);
        let base = a
            .participant(r.recording_id, r.participant_id, false)
            .unwrap();
        let path = if role < 2 {
            base.join("recording.json")
        } else if role < 4 {
            base.parent().unwrap().join("session.json")
        } else {
            let dir = base.join("events");
            fs::create_dir(&dir).unwrap();
            dir.join(format!("{}.json", Uuid::new_v4()))
        };
        match role {
            0 => fs::write(&path, b"{broken").unwrap(),
            1 => {
                let mut r = r.clone();
                r.room_id = Some(Uuid::new_v4());
                fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
            }
            2 => fs::write(&path, b"").unwrap(),
            3 => fs::write(&path, vec![b' '; MAX_JSON + 1]).unwrap(),
            4 => fs::write(&path, vec![b' '; 1_000_001]).unwrap(),
            _ => {
                fs::create_dir(base.parent().unwrap().join(Uuid::new_v4().to_string())).unwrap();
                fs::write(&path, b"").unwrap();
                for _ in 0..31 {
                    fs::create_dir(base.parent().unwrap().join(Uuid::new_v4().to_string()))
                        .unwrap();
                }
            }
        }
        let bytes = fs::read(&path).unwrap();
        assert!(run(&a, &state, dst.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert!(fs::read_dir(dst.path()).unwrap().next().is_none());
    }
}
#[test]
fn session_export_aggregate_plan_budget_rejects_individually_valid_participants_before_writing() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let mut state = crate::original_session_tests::room();
    while state.peers.len() < 10 {
        let mut peer = state.peers[1].clone();
        peer.id = Uuid::new_v4();
        state.peers.push(peer);
    }
    state.take.as_mut().unwrap().participants = state.peers.iter().map(|p| p.id).collect();
    a.remember_session(&state, state.archive_destination_id.unwrap(), |_| {})
        .unwrap();
    for peer in &state.peers {
        let (mut r, _) = fixture();
        r.recording_id = state.take.as_ref().unwrap().id;
        r.participant_id = peer.id;
        r.room_id = Some(state.room_id);
        let tracks: Vec<_> = (0..16)
            .map(|_| {
                let (_, mut t) = fixture();
                for i in 0..28 {
                    t.settings.insert(
                        format!("synthetic{i}"),
                        serde_json::Value::String("x".repeat(2000)),
                    );
                }
                t
            })
            .collect();
        r.track_ids = tracks.iter().map(|t| t.track_id).collect();
        for t in tracks {
            a.prepare(&r, &t).unwrap();
        }
        let report = a.scan(r.recording_id, r.participant_id).unwrap();
        assert_eq!(report.tracks.len(), 16);
        assert!(recording_export::plan(&a, report, &AtomicBool::new(false)).is_ok());
    }
    let before = snapshot(src.path());
    assert_eq!(run(&a, &state, dst.path()).err(), Some(Error::Limit));
    assert!(fs::read_dir(dst.path()).unwrap().next().is_none());
    assert_eq!(snapshot(src.path()), before);
}

#[test]
fn session_export_missing_namespace_and_source_destinations_do_not_create_or_replace_sources() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    assert_eq!(
        a.export_session(Uuid::new_v4(), dst.path(), &AtomicBool::new(false), |_| {})
            .err(),
        Some(Error::Empty)
    );
    assert!(!src.path().join("local").exists());
    let state = setup(&a);
    let before = snapshot(src.path());
    assert_eq!(run(&a, &state, src.path()).err(), Some(Error::Invalid));
    assert_eq!(snapshot(src.path()), before);
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        a.export_session(
            state.take.as_ref().unwrap().id,
            dst.path(),
            &cancelled,
            |_| {}
        )
        .err(),
        Some(Error::Cancelled)
    );
    assert!(fs::read_dir(dst.path()).unwrap().next().is_none());
}
