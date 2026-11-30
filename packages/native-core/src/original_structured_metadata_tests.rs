use super::*;
use crate::original_tests::{audio, fixture};

fn source(a: &Archive) -> Recording {
    let (r, t) = fixture();
    audio(a, &r, &t, 0, 0, &[0.25, -0.0].repeat(480)).unwrap();
    r
}
fn base(a: &Archive, r: &Recording) -> PathBuf {
    a.participant(r.recording_id, r.participant_id, false)
        .unwrap()
}
fn event(a: &Archive, r: &Recording, bytes: &[u8]) -> PathBuf {
    let parent = base(a, r).join("events");
    fs::create_dir_all(&parent).unwrap();
    let path = parent.join(format!("{}.json", Uuid::new_v4()));
    fs::write(&path, bytes).unwrap();
    path
}
fn run(a: &Archive, r: &Recording, dest: &Path) -> Result<RecordingExport> {
    a.export_recording(
        r.recording_id,
        r.participant_id,
        dest,
        &AtomicBool::new(false),
        |_| {},
    )
}
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = vec![];
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else if path.extension().is_none_or(|s| s != "lock") {
            out.push((path.clone(), fs::read(path).unwrap()));
        }
    }
    out.sort();
    out
}

#[test]
fn structured_metadata_exports_clock_event_extensions_and_complete_stop_bound_to_raw_proofs() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, _, c) = crate::original_completion_tests::one_second(&a);
    let value = serde_json::json!({"type":"slate","localMs":12.5,"label":"ÄΩ 😀","payload":{"flags":[true,false],"x":-12},"kind":"extension"});
    event(&a, &r, &serde_json::to_vec(&value).unwrap());
    assert!(a.finish(&r, &c).unwrap().complete);
    let before = files(src.path());
    let out = run(&a, &r, dest.path()).unwrap();
    let m = &out.manifest;
    assert_eq!(m.format_version, 2);
    assert!(m.source_complete && m.metadata_verified);
    assert!(!m.session_membership_verified && !m.retirement_allowed);
    assert_eq!(m.metadata.iter().filter(|e| e.parsed.is_some()).count(), 3);
    assert!(
        m.metadata
            .iter()
            .any(|e| e.parsed == Some(StructuredMetadata::Clock(t.clock.clone())))
    );
    assert!(
        m.metadata
            .iter()
            .any(|e| e.parsed == Some(StructuredMetadata::Event(value.clone())))
    );
    assert!(
        m.metadata
            .iter()
            .any(|e| e.parsed == Some(StructuredMetadata::Completion(c.clone())))
    );
    for e in &m.metadata {
        let raw = fs::read(base(&a, &r).join(&e.path)).unwrap();
        assert_eq!(raw, fs::read(out.directory.join(&e.output.file)).unwrap());
        assert_eq!(e.output.bytes, raw.len() as u64);
        assert_eq!(e.output.sha256, format!("{:x}", Sha256::digest(raw)));
    }
    assert_eq!(files(src.path()), before);
    let parsed: RecordingExportManifest =
        serde_json::from_slice(&fs::read(out.directory.join("recording-export.json")).unwrap())
            .unwrap();
    assert_eq!(parsed.metadata, m.metadata);
}

#[test]
fn structured_metadata_invalid_single_events_and_wrong_clock_ids_keep_raw_evidence_without_parsed_data()
 {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let r = source(&a);
    let mut invalid = vec![];
    for raw in [
        b"".as_slice(),
        b"{broken",
        br#"[]"#,
        br#"[{"type":"mute","localMs":12}]"#,
        br#"{"type":"","localMs":12}"#,
        br#"{"type":"mute","localMs":"12"}"#,
        br#"{"type":"mute","localMs":1e999}"#,
    ] {
        invalid.push(event(&a, &r, raw));
    }
    let (_, t) = fixture();
    let wrong = base(&a, &r)
        .join("clocks")
        .join(format!("{}.json", Uuid::new_v4()));
    fs::write(&wrong, serde_json::to_vec(&t.clock).unwrap()).unwrap();
    invalid.push(wrong);
    let before = files(src.path());
    let out = run(&a, &r, dest.path()).unwrap();
    assert!(!out.manifest.metadata_verified && !out.manifest.source_complete);
    for path in invalid {
        let relative = path
            .strip_prefix(base(&a, &r))
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let e = out
            .manifest
            .metadata
            .iter()
            .find(|e| e.path == relative)
            .unwrap();
        assert!(!e.valid && e.parsed.is_none() && e.issue.is_some());
        assert_eq!(
            fs::read(path).unwrap(),
            fs::read(out.directory.join(&e.output.file)).unwrap()
        );
    }
    assert_eq!(files(src.path()), before);
}

#[test]
fn structured_metadata_is_schema_evidence_without_source_completion_or_clock_quality_upgrade() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, _, _, mut c) = crate::original_completion_tests::one_second(&a);
    c.sources[0].state = SourceState::Partial;
    assert!(!a.finish(&r, &c).unwrap().complete);
    let (_, mut t) = fixture();
    t.clock.drift = 0.;
    t.clock.samples = 0;
    t.clock.uncertainty_ms = 9999.;
    fs::write(
        base(&a, &r)
            .join("clocks")
            .join(format!("{}.json", t.clock.id)),
        serde_json::to_vec(&t.clock).unwrap(),
    )
    .unwrap();
    let out = run(&a, &r, dest.path()).unwrap();
    assert!(
        out.manifest.metadata_verified
            && !out.manifest.source_complete
            && !out.manifest.retirement_allowed
    );
    assert!(
        out.manifest
            .metadata
            .iter()
            .any(|m| m.parsed == Some(StructuredMetadata::Completion(c.clone())))
    );
    assert!(
        out.manifest
            .metadata
            .iter()
            .any(|m| m.parsed == Some(StructuredMetadata::Clock(t.clock.clone())))
    );
    assert!(
        out.manifest
            .metadata_policy
            .contains("without common clock/latency calibration")
    );
}

#[test]
fn structured_metadata_valid_json_marker_tampering_conflicts_for_each_parsed_kind() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, _, _, c) = crate::original_completion_tests::one_second(&a);
    a.finish(&r, &c).unwrap();
    event(&a, &r, br#"{"type":"mute","localMs":12}"#);
    let before = files(src.path());
    for kind in ["clock", "event", "completion"] {
        let dest = tempfile::tempdir().unwrap();
        let out = run(&a, &r, dest.path()).unwrap();
        let path = out.directory.join("recording-export.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let parsed = &mut value["metadata"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|e| e["parsed"]["kind"] == kind)
            .unwrap()["parsed"]["data"];
        match kind {
            "clock" => parsed["offsetMs"] = 123.into(),
            "event" => parsed["localMs"] = 24.into(),
            _ => parsed["finishedAt"] = "2026-11-04T01:00:00.000Z".into(),
        }
        let changed = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &changed).unwrap();
        assert!(serde_json::from_slice::<RecordingExportManifest>(&changed).is_ok());
        assert_eq!(run(&a, &r, dest.path()).err(), Some(Error::Conflict));
        assert_eq!(fs::read(path).unwrap(), changed);
        assert_eq!(files(src.path()), before);
    }
}

#[test]
fn structured_metadata_v1_reader_and_package_remain_available_while_v2_retries_without_replacing() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let r = source(&a);
    event(&a, &r, br#"{"type":"mute","localMs":12}"#);
    let before = files(src.path());
    let out = run(&a, &r, dest.path()).unwrap();
    let mut old = out.manifest.clone();
    old.format_version = 1;
    for entry in &mut old.metadata {
        entry.parsed = None;
    }
    old.metadata_policy = "recording, track/epoch, committed segment receipts, completion, canonical clock/event JSON; no internal staging, transfer receipts or session roster".into();
    old.fingerprint = output::encode(
        &("localtake-recording-export-v1", &old.report, &old.metadata),
        std::io::sink(),
    )
    .unwrap()
    .1;
    assert_ne!(old.fingerprint, out.manifest.fingerprint);
    let legacy = dest.path().join(format!("recording-{}", old.fingerprint));
    fs::create_dir(&legacy).unwrap();
    for (path, bytes) in files(&out.directory) {
        let target = legacy.join(path.strip_prefix(&out.directory).unwrap());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let bytes = serde_json::to_vec(&old).unwrap();
    fs::write(legacy.join("recording-export.json"), &bytes).unwrap();
    let read: RecordingExportManifest = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(read.format_version, 1);
    assert!(read.metadata.iter().all(|e| e.parsed.is_none()));
    assert_eq!(serde_json::to_vec(&read).unwrap(), bytes);
    let old_files = files(&legacy);
    let new_files = files(&out.directory);
    let times: Vec<_> = new_files
        .iter()
        .map(|(p, _)| fs::metadata(p).unwrap().modified().unwrap())
        .collect();
    let repeated = run(&a, &r, dest.path()).unwrap();
    assert_eq!(repeated.directory, out.directory);
    assert_eq!(files(&legacy), old_files);
    assert_eq!(files(&out.directory), new_files);
    assert_eq!(
        new_files
            .iter()
            .map(|(p, _)| fs::metadata(p).unwrap().modified().unwrap())
            .collect::<Vec<_>>(),
        times
    );
    assert_eq!(files(src.path()), before);
}

#[test]
fn structured_metadata_aggregate_inline_budget_rejects_before_target_write_and_preserves_source() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let r = source(&a);
    let bytes = serde_json::to_vec(
        &serde_json::json!({"type":"note","localMs":12,"payload":"x".repeat(60_000)}),
    )
    .unwrap();
    assert!(bytes.len() < MAX_JSON);
    for _ in 0..80 {
        event(&a, &r, &bytes);
    }
    let before = files(src.path());
    assert_eq!(run(&a, &r, dest.path()).err(), Some(Error::Limit));
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
    assert_eq!(files(src.path()), before);
}

#[test]
fn structured_metadata_decode_requires_the_exact_raw_proof_and_checks_cancellation() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let r = source(&a);
    let path = event(&a, &r, br#"{"type":"mute","localMs":12}"#);
    let relative = path
        .strip_prefix(base(&a, &r))
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let cancel = AtomicBool::new(false);
    let proof = output::hash(
        &mut File::open(&path).unwrap(),
        metadata::AUX_LIMIT,
        &cancel,
    )
    .unwrap();
    assert!(
        metadata::decode(&path, &relative, &r, &proof, &cancel)
            .unwrap()
            .is_some()
    );
    fs::write(&path, br#"{"type":"mute","localMs":24}"#).unwrap();
    assert_eq!(
        metadata::decode(&path, &relative, &r, &proof, &cancel).err(),
        Some(Error::Conflict)
    );
    assert_eq!(
        metadata::decode(&path, &relative, &r, &proof, &AtomicBool::new(true)).err(),
        Some(Error::Cancelled)
    );
}

#[test]
fn structured_metadata_exact_json_and_depth_budgets_keep_oversize_raw_evidence_and_readable_marker()
{
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let r = source(&a);
    let mut bytes = br#"{"type":"note","localMs":12}"#.to_vec();
    bytes.resize(MAX_JSON, b' ');
    let exact = event(&a, &r, &bytes);
    bytes.push(b' ');
    let over = event(&a, &r, &bytes);
    let mut depths = vec![];
    for depth in [63, 70] {
        let mut payload = serde_json::Value::Null;
        for _ in 0..depth {
            payload = serde_json::Value::Array(vec![payload]);
        }
        let path = event(
            &a,
            &r,
            &serde_json::to_vec(&serde_json::json!({"type":"note","localMs":12,"payload":payload}))
                .unwrap(),
        );
        // Existing finalization validity is unchanged; the inline manifest has its own smaller budget.
        let id = Uuid::parse_str(path.file_stem().unwrap().to_str().unwrap()).unwrap();
        assert!(crate::original_finalization::auxiliary(&path, "events", id).is_ok());
        depths.push(path);
    }
    let before = files(src.path());
    let out = run(&a, &r, dest.path()).unwrap();
    for (path, valid) in [
        (exact, true),
        (over, false),
        (depths[0].clone(), true),
        (depths[1].clone(), false),
    ] {
        let relative = path
            .strip_prefix(base(&a, &r))
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let e = out
            .manifest
            .metadata
            .iter()
            .find(|e| e.path == relative)
            .unwrap();
        assert_eq!(e.valid, valid);
        assert_eq!(e.parsed.is_some(), valid);
        assert_eq!(e.issue.is_none(), valid);
        assert_eq!(
            fs::read(path).unwrap(),
            fs::read(out.directory.join(&e.output.file)).unwrap()
        );
    }
    let read: RecordingExportManifest =
        serde_json::from_slice(&fs::read(out.directory.join("recording-export.json")).unwrap())
            .unwrap();
    assert_eq!(read.metadata, out.manifest.metadata);
    assert!(!read.metadata_verified);
    assert_eq!(files(src.path()), before);
}
