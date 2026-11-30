use super::*;
use crate::{
    RoomState,
    original_tests::{audio, fixture},
};

fn setup(a: &Archive) -> RoomState {
    let room = crate::original_session_tests::room();
    a.remember_session(&room, room.archive_destination_id.unwrap(), |_| {})
        .unwrap();
    room
}
fn put(
    a: &Archive,
    room: &RoomState,
    id: Uuid,
    start: u64,
    change: impl FnOnce(&mut Track),
) -> (Recording, Track, Segment) {
    let (mut r, mut t) = fixture();
    r.recording_id = room.take.as_ref().unwrap().id;
    r.participant_id = id;
    r.room_id = Some(room.room_id);
    t.sample_rate = Some(1000);
    change(&mut t);
    let s = audio(a, &r, &t, 0, start, &[0.25, -0.0].repeat(1000)).unwrap();
    (r, t, s)
}
fn run(a: &Archive, room: &RoomState, destination: &Path) -> Result<SessionExport> {
    a.export_session(
        room.take.as_ref().unwrap().id,
        destination,
        &AtomicBool::new(false),
        |_| {},
    )
}
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = vec![];
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            out.extend(files(&p));
        } else if p.extension().is_none_or(|s| s != "lock") {
            out.push((
                p.clone(),
                fs::read(&p).unwrap(),
                fs::metadata(p).unwrap().modified().unwrap(),
            ));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
fn copies(report: &Report) -> Vec<MetadataCopy> {
    report
        .tracks
        .iter()
        .map(|t| MetadataCopy {
            path: format!("clocks/{}.json", t.clock.id),
            output: ExportFile {
                file: "unused-in-pure-plan.json".into(),
                bytes: 1,
                sha256: "0".repeat(64),
            },
            valid: true,
            issue: None,
            parsed: Some(StructuredMetadata::Clock(t.clock.clone())),
        })
        .collect()
}

#[test]
fn session_clock_evidence_uses_bound_periodic_measurement_without_relabelling_original() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, t, s) = put(&a, &room, room.peers[0].id, 20000, |_| {});
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    let mut clock = t.clock.clone();
    clock.id = Uuid::new_v4();
    clock.local_ms = 20500.;
    let mut metadata = copies(&report);
    metadata.push(MetadataCopy {
        path: format!("clocks/{}.json", clock.id),
        output: metadata[0].output.clone(),
        valid: true,
        issue: None,
        parsed: Some(StructuredMetadata::Clock(clock.clone())),
    });
    let unbound =
        clock_evidence::plan([(&report, metadata.as_slice())], &AtomicBool::new(false)).unwrap();
    assert_eq!((unbound.mapped_segments, unbound.unmapped_segments), (0, 1));
    metadata.push(MetadataCopy {
        path: format!("events/{}.json", Uuid::new_v4()),
        output: metadata[0].output.clone(),
        valid: true,
        issue: None,
        parsed: Some(StructuredMetadata::Event(serde_json::json!({
            "type":"clock-observation", "formatVersion":1, "localMs":21000.,
            "recordingId":r.recording_id, "participantId":r.participant_id,
            "trackId":t.track_id, "epochId":t.epoch_id,
            "anchorClockId":t.clock.id, "mappingId":clock.id
        }))),
    });
    let e =
        clock_evidence::plan([(&report, metadata.as_slice())], &AtomicBool::new(false)).unwrap();
    assert_eq!((e.mapped_segments, e.unmapped_segments), (1, 0));
    assert_eq!(e.segments[0].clock_mapping_id, s.clock_mapping_id);
    assert_eq!(
        e.segments[0].estimate.as_ref().unwrap().reference_local_ms,
        20500.
    );
    assert_eq!(e.format_version, 2);
    assert_eq!(
        e.segments[0].observation.as_ref().unwrap().clock_mapping_id,
        clock.id
    );
    assert_eq!(
        e.segments[0].observation.as_ref().unwrap().metadata_path,
        metadata[2].path
    );
    assert_eq!(report.segments[0], s);
    assert!(!e.policy.sample_freshness_verified && !e.policy.drift_correction_applied);
}

fn periodic(report: &Report, local: f64) -> (Clock, Vec<MetadataCopy>) {
    let t = &report.tracks[0];
    let mut c = t.clock.clone();
    c.id = Uuid::new_v4();
    c.local_ms = local;
    let mut m = copies(report);
    m.push(MetadataCopy {
        path: format!("clocks/{}.json", c.id),
        output: m[0].output.clone(),
        valid: true,
        issue: None,
        parsed: Some(StructuredMetadata::Clock(c.clone())),
    });
    m.push(MetadataCopy { path:format!("events/{}.json",Uuid::new_v4()),output:m[0].output.clone(),valid:true,issue:None,
        parsed:Some(StructuredMetadata::Event(serde_json::json!({"type":"clock-observation","formatVersion":1,"localMs":local+100.,
            "recordingId":report.recording.recording_id,"participantId":report.recording.participant_id,
            "trackId":t.track_id,"epochId":t.epoch_id,"anchorClockId":t.clock.id,"mappingId":c.id}))) });
    (c, m)
}
#[test]
fn session_clock_evidence_periodic_binding_rejects_wrong_origins_epochs_stale_quality_and_missing_proofs()
 {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, _, _) = put(&a, &room, room.peers[0].id, 20000, |_| {});
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    let (_, original) = periodic(&report, 20500.);
    for field in [
        "recordingId",
        "participantId",
        "trackId",
        "epochId",
        "anchorClockId",
        "mappingId",
        "extra",
        "stale",
        "future",
        "missing",
        "invalid",
        "clock-path",
        "clock-conflict",
        "epoch",
        "samples",
        "uncertainty",
        "drift",
        "range",
    ] {
        let mut m = original.clone();
        if let Some(StructuredMetadata::Event(v)) = &mut m[2].parsed {
            match field {
                "recordingId" | "participantId" | "trackId" | "epochId" | "anchorClockId"
                | "mappingId" => v[field] = serde_json::json!(Uuid::new_v4()),
                "extra" => v["unexpected"] = true.into(),
                "stale" => v["localMs"] = 36000.into(),
                "future" => v["localMs"] = 20499.into(),
                _ => {}
            }
        }
        match field {
            "missing" => {
                m.pop();
            }
            "invalid" => m[2].valid = false,
            "clock-path" => m[1].path = format!("clocks/{}.json", Uuid::new_v4()),
            "clock-conflict" => {
                if let Some(StructuredMetadata::Clock(c)) = &mut m[0].parsed {
                    c.offset_ms += 1.;
                }
            }
            "epoch" | "samples" | "uncertainty" | "drift" | "range" => {
                if let Some(StructuredMetadata::Clock(c)) = &mut m[1].parsed {
                    match field {
                        "epoch" => c.epoch = "different-coordinator".into(),
                        "samples" => c.samples = 2,
                        "uncertainty" => c.uncertainty_ms = 50.001,
                        "drift" => c.drift = 1.001001,
                        "range" => c.local_ms = 50000.,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        let e = clock_evidence::plan([(&report, m.as_slice())], &AtomicBool::new(false)).unwrap();
        assert_eq!((e.mapped_segments, e.unmapped_segments), (0, 1), "{field}");
        assert!(e.segments[0].observation.is_none(), "{field}");
    }
}
#[test]
fn session_clock_evidence_periodic_nearest_is_deterministic_and_retains_exact_radius() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, _, _) = put(&a, &room, room.peers[0].id, 30000, |_| {});
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    let (_, boundary) = periodic(&report, 16000.);
    assert_eq!(
        clock_evidence::plan([(&report, boundary.as_slice())], &AtomicBool::new(false))
            .unwrap()
            .mapped_segments,
        1
    );
    let (_, outside) = periodic(&report, 15999.999);
    assert_eq!(
        clock_evidence::plan([(&report, outside.as_slice())], &AtomicBool::new(false))
            .unwrap()
            .mapped_segments,
        0
    );
    let mut m = copies(&report);
    let mut best = None;
    for local in [28000., 30500., 32000.] {
        let (c, more) = periodic(&report, local);
        if local == 30500. {
            best = Some(c.id);
        }
        m.extend_from_slice(&more[1..]);
    }
    let e = clock_evidence::plan([(&report, m.as_slice())], &AtomicBool::new(false)).unwrap();
    m.reverse();
    let reversed =
        clock_evidence::plan([(&report, m.as_slice())], &AtomicBool::new(false)).unwrap();
    assert_eq!(e, reversed);
    assert_eq!(
        e.segments[0]
            .observation
            .as_ref()
            .map(|o| o.clock_mapping_id),
        best
    );
}
#[test]
fn session_clock_evidence_periodic_archive_export_retains_all_sources_and_copies_the_exact_witness()
{
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, t, s) = put(&a, &room, room.peers[0].id, 20000, |_| {});
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    let (c, m) = periodic(&report, 20500.);
    let Some(StructuredMetadata::Event(v)) = &m[2].parsed else {
        panic!()
    };
    let observation: ClockObservation = serde_json::from_value(v.clone()).unwrap();
    a.observe_clock(&r, &t, &c, &observation).unwrap();
    let before = files(src.path());
    let out = run(&a, &room, dest.path()).unwrap();
    let e = out.manifest.clock_evidence.as_ref().unwrap();
    assert_eq!(e.mapped_segments, 1);
    assert_eq!(e.segments[0].clock_mapping_id, s.clock_mapping_id);
    assert_eq!(
        e.segments[0].estimate.as_ref().unwrap().reference_local_ms,
        20500.
    );
    assert!(
        !out.manifest.timeline_aligned
            && !out.manifest.retirement_allowed
            && !e.policy.input_latency_calibrated
    );
    let package = out
        .manifest
        .participants
        .iter()
        .find_map(|p| p.package.as_ref())
        .unwrap();
    let child: RecordingExportManifest =
        serde_json::from_slice(&fs::read(out.directory.join(&package.file)).unwrap()).unwrap();
    let witness = child
        .metadata
        .iter()
        .find(|m| m.path == e.segments[0].observation.as_ref().unwrap().metadata_path)
        .unwrap();
    assert!(witness.valid);
    assert_eq!(
        witness.parsed,
        Some(StructuredMetadata::Event(
            serde_json::to_value(observation).unwrap()
        ))
    );
    assert_eq!(files(src.path()), before);
    assert_eq!(
        a.scan(r.recording_id, r.participant_id).unwrap().segments[0],
        s
    );
}

#[test]
fn session_clock_evidence_maps_two_local_origins_and_drift_to_one_epoch_without_completeness_upgrade()
 {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    put(&a, &room, room.peers[0].id, 1000, |t| {
        t.local_start_ms = 500.;
        t.clock.local_ms = 1000.;
        t.clock.offset_ms = 200.;
        t.clock.drift = 1.0001;
    });
    put(&a, &room, room.peers[1].id, 2000, |t| {
        t.clock.local_ms = 2000.;
        t.clock.offset_ms = -299.95;
        t.clock.drift = 0.9999;
    });
    let before = files(src.path());
    let out = run(&a, &room, dest.path()).unwrap();
    let m = &out.manifest;
    let e = m.clock_evidence.as_ref().unwrap();
    assert_eq!(m.format_version, 2);
    assert_eq!(
        (e.mapped_segments, e.unmapped_segments, e.domains.len()),
        (2, 0, 1)
    );
    assert!(e.all_segments_mapped && e.single_domain);
    assert!(!m.source_complete && !m.timeline_aligned && !m.retirement_allowed);
    let first = e
        .segments
        .iter()
        .find(|s| s.participant_id == room.peers[0].id)
        .unwrap()
        .estimate
        .as_ref()
        .unwrap();
    let second = e
        .segments
        .iter()
        .find(|s| s.participant_id == room.peers[1].id)
        .unwrap()
        .estimate
        .as_ref()
        .unwrap();
    for (actual, expected) in [
        (first.start_ms, 1700.05),
        (first.end_ms, 2700.15),
        (second.start_ms, 1700.05),
        (second.end_ms, 2699.95),
    ] {
        assert!((actual - expected).abs() < 1e-9);
    }
    assert!(
        !e.policy.sample_freshness_verified
            && !e.policy.input_latency_calibrated
            && !e.policy.drift_correction_applied
    );
    assert_eq!(files(src.path()), before);
}

#[test]
fn session_clock_evidence_keeps_coordinator_epochs_separate_and_offline_explicit() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    for (peer, epoch) in room.peers.iter().zip(["epoch-a", "epoch-b", "offline"]) {
        put(&a, &room, peer.id, 0, |t| t.clock.epoch = epoch.into());
    }
    let out = run(&a, &room, dest.path()).unwrap();
    let e = out.manifest.clock_evidence.unwrap();
    assert_eq!(
        (e.mapped_segments, e.unmapped_segments, e.domains.len()),
        (2, 1, 2)
    );
    assert!(!e.all_segments_mapped && !e.single_domain);
    assert_eq!(
        e.domains
            .iter()
            .map(|d| d.epoch.as_str())
            .collect::<Vec<_>>(),
        ["epoch-a", "epoch-b"]
    );
    assert_eq!(
        e.segments
            .iter()
            .find(|s| s.participant_id == room.peers[2].id)
            .unwrap()
            .issue,
        Some(ClockEvidenceIssue::UnknownEpoch)
    );
}

#[test]
fn session_clock_evidence_rejects_invalid_clock_quality_identity_ranges_and_extrapolation() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, _, _) = put(&a, &room, room.peers[0].id, 0, |_| {});
    let original = a.scan(r.recording_id, r.participant_id).unwrap();
    use ClockEvidenceIssue::*;
    for issue in [
        InvalidLocalRange,
        MissingOrInvalidClock,
        ClockConflict,
        UnknownEpoch,
        InsufficientSamples,
        UncertainClock,
        UnsupportedDrift,
        OutsideProjectionWindow,
        InvalidProjection,
    ] {
        let mut report = original.clone();
        let t = &mut report.tracks[0];
        match issue {
            InvalidLocalRange => t.local_start_ms = -2000.,
            UnknownEpoch => t.clock.epoch = "\n".into(),
            InsufficientSamples => t.clock.samples = 2,
            UncertainClock => t.clock.uncertainty_ms = 50.001,
            UnsupportedDrift => t.clock.drift = 0.,
            OutsideProjectionWindow => t.clock.local_ms = 16000.,
            InvalidProjection => t.clock.offset_ms = -2000.,
            _ => {}
        }
        let mut metadata = copies(&report);
        if issue == MissingOrInvalidClock {
            metadata.clear();
        }
        if issue == ClockConflict {
            if let Some(StructuredMetadata::Clock(c)) = &mut metadata[0].parsed {
                c.offset_ms += 1.;
            }
        }
        let e = clock_evidence::plan([(&report, metadata.as_slice())], &AtomicBool::new(false))
            .unwrap();
        assert_eq!(
            (e.mapped_segments, e.unmapped_segments),
            (0, 1),
            "{issue:?}"
        );
        assert_eq!(e.segments[0].issue, Some(issue));
        assert!(
            e.segments[0].estimate.is_none()
                && e.domains.is_empty()
                && !e.single_domain
                && !e.all_segments_mapped
        );
    }
}

#[test]
fn session_clock_evidence_accepts_exact_policy_bounds_without_asserting_sample_freshness() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, _, _) = put(&a, &room, room.peers[0].id, 0, |_| {});
    let mut report = a.scan(r.recording_id, r.participant_id).unwrap();
    for drift in [0.999, 1.001] {
        let c = &mut report.tracks[0].clock;
        c.samples = 3;
        c.uncertainty_ms = 50.;
        c.local_ms = 15000.;
        c.offset_ms = 2000.;
        c.drift = drift;
        let metadata = copies(&report);
        let e = clock_evidence::plan([(&report, metadata.as_slice())], &AtomicBool::new(false))
            .unwrap();
        assert_eq!(e.mapped_segments, 1);
        assert_eq!(
            e.segments[0]
                .estimate
                .as_ref()
                .unwrap()
                .projection_distance_ms,
            15000.
        );
        assert!(!e.policy.sample_freshness_verified && !e.policy.input_latency_calibrated);
    }
}

#[test]
fn session_clock_evidence_canonical_clock_conflict_retains_raw_bytes_and_unmapped_reason() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, t, _) = put(&a, &room, room.peers[0].id, 0, |_| {});
    let mut changed = t.clock.clone();
    changed.offset_ms = 123.;
    let path = a
        .participant(r.recording_id, r.participant_id, false)
        .unwrap()
        .join("clocks")
        .join(format!("{}.json", t.clock.id));
    let raw = serde_json::to_vec(&changed).unwrap();
    fs::write(&path, &raw).unwrap();
    let before = files(src.path());
    let out = run(&a, &room, dest.path()).unwrap();
    let e = out.manifest.clock_evidence.as_ref().unwrap();
    assert_eq!(e.segments[0].issue, Some(ClockEvidenceIssue::ClockConflict));
    let package = out
        .manifest
        .participants
        .iter()
        .find_map(|p| p.package.as_ref())
        .unwrap();
    let child: RecordingExportManifest =
        serde_json::from_slice(&fs::read(out.directory.join(&package.file)).unwrap()).unwrap();
    assert!(
        child
            .metadata
            .iter()
            .any(|m| m.parsed == Some(StructuredMetadata::Clock(changed.clone())))
    );
    assert_eq!(files(src.path()), before);
}

#[test]
fn session_clock_evidence_source_change_after_plan_cannot_publish_session_marker() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, mut t, _) = put(&a, &room, room.peers[0].id, 0, |_| {});
    let path = a
        .participant(r.recording_id, r.participant_id, false)
        .unwrap()
        .join("clocks")
        .join(format!("{}.json", t.clock.id));
    let result = a.export_session(
        r.recording_id,
        dest.path(),
        &AtomicBool::new(false),
        |stage| {
            if stage == SessionExportStage::SourceVerified {
                t.clock.offset_ms = 123.;
                fs::write(&path, serde_json::to_vec(&t.clock).unwrap()).unwrap();
            }
        },
    );
    assert_eq!(result.err(), Some(Error::Conflict));
    assert!(
        fs::read_dir(dest.path()).unwrap().all(|e| !e
            .unwrap()
            .path()
            .join("session-export.json")
            .exists())
    );
    assert_eq!(
        fs::read(path).unwrap(),
        serde_json::to_vec(&t.clock).unwrap()
    );
}

#[test]
fn session_clock_evidence_valid_json_marker_tampering_is_preserved_as_conflict() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    put(&a, &room, room.peers[0].id, 0, |_| {});
    let before = files(src.path());
    let out = run(&a, &room, dest.path()).unwrap();
    let path = out.directory.join("session-export.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["clockEvidence"]["segments"][0]["estimate"]["startMs"] = 123.into();
    let raw = serde_json::to_vec(&value).unwrap();
    assert!(serde_json::from_slice::<SessionExportManifest>(&raw).is_ok());
    fs::write(&path, &raw).unwrap();
    assert_eq!(run(&a, &room, dest.path()).err(), Some(Error::Conflict));
    assert_eq!(fs::read(path).unwrap(), raw);
    assert_eq!(files(src.path()), before);
}

#[test]
fn session_clock_evidence_v1_reader_and_old_package_coexist_with_deterministic_v2_retry() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    put(&a, &room, room.peers[0].id, 0, |_| {});
    let before = files(src.path());
    let out = run(&a, &room, dest.path()).unwrap();
    let mut old = out.manifest.clone();
    old.format_version = 1;
    old.clock_evidence = None;
    old.membership_policy="Frozen local host roster; fresh expected-ID mapping only, no cryptographic membership or delivery receipt. Additional IDs are listed, not exported. Child media retain separate timelines; no common alignment or drift correction.".into();
    let fingerprints: Vec<_> = old
        .participants
        .iter()
        .map(|p| {
            (
                p.id,
                p.package.as_ref().map(|f| {
                    let m: RecordingExportManifest =
                        serde_json::from_slice(&fs::read(out.directory.join(&f.file)).unwrap())
                            .unwrap();
                    m.fingerprint
                }),
            )
        })
        .collect();
    old.fingerprint = output::encode(
        &(
            "localtake-session-export-v1",
            &old.roster,
            &fingerprints,
            &old.additional_participants,
        ),
        std::io::sink(),
    )
    .unwrap()
    .1;
    assert_ne!(old.fingerprint, out.manifest.fingerprint);
    let legacy = dest.path().join(format!("session-{}", old.fingerprint));
    fs::create_dir(&legacy).unwrap();
    for (p, bytes, _) in files(&out.directory) {
        let target = legacy.join(p.strip_prefix(&out.directory).unwrap());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let raw = serde_json::to_vec(&old).unwrap();
    fs::write(legacy.join("session-export.json"), &raw).unwrap();
    let read: SessionExportManifest = serde_json::from_slice(&raw).unwrap();
    assert_eq!(read.format_version, 1);
    assert!(read.clock_evidence.is_none());
    assert_eq!(serde_json::to_vec(&read).unwrap(), raw);
    let old_files = files(&legacy);
    let new_files = files(&out.directory);
    assert_eq!(
        run(&a, &room, dest.path()).unwrap().directory,
        out.directory
    );
    assert_eq!(files(&legacy), old_files);
    assert_eq!(files(&out.directory), new_files);
    assert_eq!(files(src.path()), before);
}

#[test]
fn session_clock_evidence_plan_budget_and_cancellation_bound_derived_rows() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let room = setup(&a);
    let (r, _, s) = put(&a, &room, room.peers[0].id, 0, |_| {});
    let mut report = a.scan(r.recording_id, r.participant_id).unwrap();
    let metadata = copies(&report);
    report.segments = (0..30000)
        .map(|n| {
            let mut s = s.clone();
            s.sequence = n;
            s.media_start_us = u64::from(n) * 1_000_000;
            s.sample_start = Some(u64::from(n) * 1000);
            s
        })
        .collect();
    assert_eq!(
        clock_evidence::plan([(&report, metadata.as_slice())], &AtomicBool::new(false)).err(),
        Some(Error::Limit)
    );
    assert_eq!(
        clock_evidence::plan([(&report, metadata.as_slice())], &AtomicBool::new(true)).err(),
        Some(Error::Cancelled)
    );
}
