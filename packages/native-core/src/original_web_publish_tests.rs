use super::*;
use crate::original_tests::{audio, fixture, video_fixture};
use std::sync::atomic::Ordering;

#[test]
fn web_publication_ui_path_uses_shared_start_in_utc_and_full_recording_prefix() {
    let (mut r, _) = fixture();
    r.session_started_at = None;
    r.created_at = "2026-11-04T23:59:59.123Z".into();
    let expected = format!(
        "Aufnahme-2026-11-04_23-59-59-{}",
        &r.recording_id.to_string()[..12]
    );
    assert_eq!(
        web_archive_path(&r).unwrap(),
        ["Native-Archiv".to_owned(), expected]
    );
    r.session_started_at = Some("2026-03-29T01:30:45.999Z".into());
    assert_eq!(
        web_archive_path(&r).unwrap()[1],
        format!(
            "Aufnahme-2026-03-29_01-30-45-{}",
            &r.recording_id.to_string()[..12]
        )
    );
    r.session_name = Some("Anderer Raumname ÄΩ 😀".into());
    assert_eq!(web_archive_path(&r).unwrap()[0], "Native-Archiv");
}
#[test]
fn web_publication_ui_path_rejects_invalid_time_and_identity_without_writes() {
    let (mut r, _) = fixture();
    r.created_at = "bad time".into();
    assert_eq!(web_archive_path(&r).err(), Some(OriginalError::Invalid));
    r.created_at = "2026-11-04T00:00:00Z".into();
    r.session_started_at = Some("bad time".into());
    assert_eq!(web_archive_path(&r).err(), Some(OriginalError::Invalid));
    r.session_started_at = None;
    r.recording_id = uuid::Uuid::nil();
    assert_eq!(web_archive_path(&r).err(), Some(OriginalError::Invalid));
    r.recording_id = uuid::Uuid::new_v4();
    r.participant_id = uuid::Uuid::nil();
    assert_eq!(web_archive_path(&r).err(), Some(OriginalError::Invalid));
}

fn path(r: &Recording) -> [String; 2] {
    [
        "Native-Archiv".into(),
        format!(
            "Aufnahme-2026-11-04_14-00-00-{}",
            &r.recording_id.to_string()[..12]
        ),
    ]
}
fn run(a: &Archive, r: &Recording, destination: &Path) -> Result<WebArchivePublication> {
    a.export_web_archive(
        r.recording_id,
        r.participant_id,
        destination,
        &path(r),
        &AtomicBool::new(false),
        |_| {},
    )
}
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    fn walk(root: &Path, path: &Path, out: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with(".lock")
            {
                out.push((
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(&path).unwrap(),
                    fs::metadata(&path).unwrap().modified().unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}
fn marker(d: &Path, r: &Recording) -> PathBuf {
    d.join(&path(r)[0])
        .join(&path(r)[1])
        .join("metadata")
        .join(format!("{}.archive.json", r.participant_id))
}
fn check(result: &WebArchivePublication) {
    let c = &result.check;
    assert!(c.listed_file_hashes_verified && c.inventory_fingerprint_verified);
    assert_eq!(c.fingerprint_profile.as_deref(), Some(CANONICAL_PROFILE));
    assert!(
        !c.coverage_verified
            && !c.originals_verified
            && !c.delivery_verified
            && !c.retirement_allowed
            && !result.retirement_allowed
    );
}
fn mixed(a: &Archive) -> Recording {
    let (mut r, t) = fixture();
    let (_, v, config) = video_fixture();
    r.track_ids.push(v.track_id);
    audio(a, &r, &t, 0, 0, &[0.125, -0.0].repeat(480)).unwrap();
    let mut writer = a.avc(&r, &v, 0, 250_000, &config).unwrap();
    writer
        .packet(250_000, 33_333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
        .unwrap();
    writer.finish(|_| {}).unwrap();
    r
}
#[test]
fn web_publish_mixed_partial_and_complete_audio_keep_source_and_repeat_bytes_times() {
    for complete in [false, true] {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = if complete {
            let (r, _, _, c) = crate::original_completion_tests::one_second(&a);
            a.finish(&r, &c).unwrap();
            r
        } else {
            mixed(&a)
        };
        let before = snapshot(source.path());
        let first = run(&a, &r, destination.path()).unwrap();
        check(&first);
        assert_eq!(first.source_complete, complete);
        assert_eq!(first.check.declared_complete, complete);
        assert_eq!(first.check.media_files, if complete { 1 } else { 2 });
        let raw = fs::read(marker(destination.path(), &r)).unwrap();
        let c: Catalog = serde_json::from_slice(&raw).unwrap();
        assert_eq!(
            c.originals.len(),
            c.inventory.segments.len() + if complete { 6 } else { 9 }
        );
        for original in &c.originals {
            let bytes = fs::read(
                a.participant(r.recording_id, r.participant_id, false)
                    .unwrap()
                    .join(&original.path),
            )
            .unwrap();
            assert_eq!(bytes.len() as u64, original.bytes);
            assert_eq!(format!("{:x}", sha2::Sha256::digest(bytes)), original.hash);
        }
        let web: serde_json::Value = serde_json::from_slice(
            &fs::read(
                first
                    .directory
                    .join("metadata")
                    .join(format!("{}.timeline.json", r.participant_id)),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(web["formatVersion"], 1);
        assert_eq!(
            web["outputs"].as_array().unwrap().len(),
            first.check.media_files
        );
        for f in web["outputs"].as_array().unwrap() {
            assert!(first.directory.join(f["file"].as_str().unwrap()).is_file());
        }
        let after = snapshot(destination.path());
        let repeat = run(&a, &r, destination.path()).unwrap();
        check(&repeat);
        assert_eq!(repeat.directory, first.directory);
        assert_eq!(snapshot(destination.path()), after);
        assert_eq!(snapshot(source.path()), before);
        let reopened = Archive::open(destination.path()).unwrap();
        let entries = reopened.web_archives();
        assert_eq!(entries.entries.len(), 1);
        assert!(
            entries.entries[0].issue.is_none()
                && !entries.integrity_verified
                && !entries.fingerprints_verified
        );
        assert!(reopened.catalog().unwrap().is_empty());
    }
}
#[test]
fn web_publish_cancellation_and_retained_partial_files_resume_without_duplicate_or_early_catalog() {
    for stage in [
        WebArchivePublishStage::NativeExported,
        WebArchivePublishStage::MediaPublished,
        WebArchivePublishStage::MetadataPublished,
        WebArchivePublishStage::CatalogSynced,
        WebArchivePublishStage::CatalogPublished,
    ] {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = mixed(&a);
        let before = snapshot(source.path());
        let cancel = AtomicBool::new(false);
        let result = a.export_web_archive(
            r.recording_id,
            r.participant_id,
            destination.path(),
            &path(&r),
            &cancel,
            |actual| {
                if actual == stage {
                    cancel.store(true, Ordering::Release);
                }
            },
        );
        let committed = stage == WebArchivePublishStage::CatalogPublished;
        assert_eq!(
            result.err(),
            (!committed).then_some(OriginalError::Cancelled)
        );
        assert_eq!(marker(destination.path(), &r).exists(), committed);
        let retained = snapshot(destination.path());
        let result = run(&a, &r, destination.path()).unwrap();
        check(&result);
        for (p, b, t) in retained {
            assert_eq!(fs::read(destination.path().join(&p)).unwrap(), b);
            assert_eq!(
                fs::metadata(destination.path().join(p))
                    .unwrap()
                    .modified()
                    .unwrap(),
                t
            );
        }
        assert_eq!(snapshot(source.path()), before);
    }
}
#[test]
fn web_publish_conflicts_preserve_changed_media_metadata_timeline_and_catalog() {
    for role in 0..4 {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = mixed(&a);
        let published = run(&a, &r, destination.path()).unwrap();
        let raw = fs::read(marker(destination.path(), &r)).unwrap();
        let c: Catalog = serde_json::from_slice(&raw).unwrap();
        let target = match role {
            0 => published.directory.join(&c.files[0].name),
            1 => published
                .directory
                .join("metadata")
                .join(&c.metadata_files[1].file),
            2 => published
                .directory
                .join("metadata")
                .join(&c.metadata_files[0].file),
            _ => marker(destination.path(), &r),
        };
        let mut bytes = fs::read(&target).unwrap();
        bytes[0] ^= 1;
        fs::write(&target, &bytes).unwrap();
        let source_before = snapshot(source.path());
        let destination_before = snapshot(destination.path());
        assert_eq!(
            run(&a, &r, destination.path()).err(),
            Some(OriginalError::Conflict)
        );
        assert_eq!(snapshot(destination.path()), destination_before);
        assert_eq!(snapshot(source.path()), source_before);
    }
}
#[test]
fn web_publish_final_recheck_rejects_source_package_or_prior_output_mutations_before_commit() {
    for role in 0..3 {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = mixed(&a);
        let error = a
            .export_web_archive(
                r.recording_id,
                r.participant_id,
                destination.path(),
                &path(&r),
                &AtomicBool::new(false),
                |stage| {
                    if stage != WebArchivePublishStage::CatalogSynced {
                        return;
                    }
                    let target = match role {
                        0 => a
                            .participant(r.recording_id, r.participant_id, false)
                            .unwrap()
                            .join("recording.json"),
                        1 => snapshot(&destination.path().join("localtake"))
                            .into_iter()
                            .find(|(p, _, _)| p.extension().is_some_and(|e| e == "wav"))
                            .map(|(p, _, _)| destination.path().join("localtake").join(p))
                            .unwrap(),
                        _ => snapshot(&destination.path().join(&path(&r)[0]))
                            .into_iter()
                            .find(|(p, _, _)| p.extension().is_some_and(|e| e == "wav"))
                            .map(|(p, _, _)| destination.path().join(&path(&r)[0]).join(p))
                            .unwrap(),
                    };
                    let mut bytes = fs::read(&target).unwrap();
                    bytes[0] ^= 1;
                    fs::write(target, bytes).unwrap();
                },
            )
            .err()
            .unwrap();
        assert!(matches!(
            error,
            OriginalError::Invalid | OriginalError::Checksum | OriginalError::Conflict
        ));
        assert!(!marker(destination.path(), &r).exists());
    }
}
#[test]
fn web_publish_rejects_unsafe_selectors_nested_roots_empty_sources_and_invalid_auxiliary() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    for room in [
        "..",
        "../escape",
        "local",
        "LoCaLtAkE",
        "CON.txt",
        "room.",
        "room ",
        "bad:room",
        "bad?room",
    ] {
        let p = [room.into(), path(&r)[1].clone()];
        assert_eq!(
            a.export_web_archive(
                r.recording_id,
                r.participant_id,
                destination.path(),
                &p,
                &AtomicBool::new(false),
                |_| {}
            )
            .err(),
            Some(OriginalError::Invalid)
        );
        assert!(snapshot(destination.path()).is_empty());
    }
    let p = [
        path(&r)[0].clone(),
        "Aufnahme-2026-11-04_14-00-00-11111111-111".into(),
    ];
    assert_eq!(
        a.export_web_archive(
            r.recording_id,
            r.participant_id,
            destination.path(),
            &p,
            &AtomicBool::new(false),
            |_| {}
        )
        .err(),
        Some(OriginalError::Invalid)
    );
    assert_eq!(
        run(&a, &r, source.path()).err(),
        Some(OriginalError::Invalid)
    );
    let base = a
        .participant(r.recording_id, r.participant_id, false)
        .unwrap();
    fs::create_dir(base.join("events")).unwrap();
    fs::write(
        base.join("events")
            .join(format!("{}.json", uuid::Uuid::new_v4())),
        b"{broken",
    )
    .unwrap();
    assert_eq!(
        run(&a, &r, destination.path()).err(),
        Some(OriginalError::Unsupported)
    );
    assert!(!marker(destination.path(), &r).exists());
    let source2 = tempfile::tempdir().unwrap();
    let a2 = Archive::open(source2.path()).unwrap();
    let (r2, t2) = fixture();
    a2.prepare(&r2, &t2).unwrap();
    assert_eq!(
        run(&a2, &r2, destination.path()).err(),
        Some(OriginalError::Empty)
    );
    assert!(!marker(destination.path(), &r2).exists());
}

#[test]
fn web_publish_stream_uses_exact_ordered_16mib_chunks_including_exact_and_partial_last_chunk() {
    for extra in [0, 73] {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let mut bytes = vec![0x31; CHUNK as usize + extra];
        if extra > 0 {
            bytes[CHUNK as usize..].fill(0x62);
        }
        let source_file = source.path().join("derived.wav");
        fs::write(&source_file, &bytes).unwrap();
        let copy = Copy {
            source: source_file,
            name: "derived.wav".into(),
            metadata: false,
            expected: ExportFile {
                file: "derived.wav".into(),
                bytes: bytes.len() as u64,
                sha256: format!("{:x}", sha2::Sha256::digest(&bytes)),
            },
        };
        let descriptor = stream(&copy, destination.path(), &AtomicBool::new(false)).unwrap();
        assert_eq!(
            descriptor.chunks,
            bytes
                .chunks(CHUNK as usize)
                .map(|b| format!("{:x}", sha2::Sha256::digest(b)))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            fs::read(destination.path().join("derived.wav")).unwrap(),
            bytes
        );
    }
}

#[test]
fn web_publish_holds_both_archive_owners_and_source_lease_until_actual_return() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let capture = a.capture_lease(&r).unwrap();
    assert_eq!(
        run(&a, &r, destination.path()).err(),
        Some(OriginalError::Busy)
    );
    drop(capture);
    let other = Archive::open(destination.path()).unwrap();
    assert_eq!(
        run(&a, &r, destination.path()).err(),
        Some(OriginalError::Busy)
    );
    drop(other);
    a.export_web_archive(
        r.recording_id,
        r.participant_id,
        destination.path(),
        &path(&r),
        &AtomicBool::new(false),
        |_| {
            assert_eq!(
                Archive::open(source.path()).err().unwrap(),
                OriginalError::Busy
            );
            assert_eq!(
                Archive::open(destination.path()).err().unwrap(),
                OriginalError::Busy
            );
            assert_eq!(a.capture_lease(&r).err().unwrap(), OriginalError::Busy);
        },
    )
    .unwrap();
    drop(a);
    Archive::open(source.path()).unwrap();
    Archive::open(destination.path()).unwrap();
}

#[test]
fn web_publish_evolved_partial_snapshot_keeps_earlier_catalog_and_all_referenced_files() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let (r, _, _, c) = crate::original_completion_tests::one_second(&a);
    let first = run(&a, &r, destination.path()).unwrap();
    assert!(!first.source_complete);
    let before = snapshot(&first.directory);
    a.finish(&r, &c).unwrap();
    assert_eq!(
        run(&a, &r, destination.path()).err(),
        Some(OriginalError::Conflict)
    );
    assert_eq!(snapshot(&first.directory), before);
    assert!(a.scan(r.recording_id, r.participant_id).unwrap().complete);
}
