use super::*;
use crate::original_tests::{audio, fixture, video_fixture};
use std::sync::atomic::Ordering;

fn mixed(a: &Archive) -> Recording {
    let (mut r, t) = fixture();
    let (_, v, c) = video_fixture();
    r.track_ids.push(v.track_id);
    audio(a, &r, &t, 0, 0, &[0.25, -0.0].repeat(480)).unwrap();
    let mut w = a.avc(&r, &v, 0, 250000, &c).unwrap();
    w.packet(250000, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
        .unwrap();
    w.finish(|_| {}).unwrap();
    r
}
fn run(a: &Archive, r: &Recording, d: &Path) -> Result<RecordingExport> {
    a.export_recording(
        r.recording_id,
        r.participant_id,
        d,
        &AtomicBool::new(false),
        |_| {},
    )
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
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(path: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in fs::read_dir(path).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_none_or(|s| s != "lock") {
                out.push((p.clone(), fs::read(&p).unwrap()));
            }
        }
    }
    let mut result = Vec::new();
    walk(root, &mut result);
    result.sort();
    result
}
fn marker(d: &Path) -> bool {
    fs::read_dir(d)
        .unwrap()
        .any(|p| p.unwrap().path().join("recording-export.json").is_file())
}
fn find(root: &Path, suffix: &str) -> PathBuf {
    snapshot(root)
        .into_iter()
        .find(|(p, _)| p.to_string_lossy().ends_with(suffix))
        .unwrap()
        .0
}

#[test]
fn recording_export_combines_media_and_byte_exact_metadata_without_session_or_retirement_claim() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    event(&a, &r, br#"{"type":"mute","localMs":12}"#);
    event(&a, &r, b"{broken");
    event(&a, &r, b"");
    fs::write(base(&a, &r).join("completion.json"), b"").unwrap();
    let before = snapshot(source.path());
    let result = run(&a, &r, dest.path()).unwrap();
    let m = &result.manifest;
    assert_eq!(m.scope, "recording");
    assert!(
        !m.source_complete
            && !m.metadata_verified
            && !m.session_membership_verified
            && !m.retirement_allowed
            && !m.uncommitted_copied
    );
    assert_eq!(m.media.len(), 2);
    assert!(m.audio_timeline.is_some() && m.video_timeline.is_some());
    assert_eq!(m.metadata.iter().filter(|m| !m.valid).count(), 3);
    assert!(m.metadata.iter().any(|m| m.output.bytes == 0 && !m.valid));
    for entry in &m.metadata {
        let raw = fs::read(base(&a, &r).join(&entry.path)).unwrap();
        let copied = fs::read(result.directory.join(&entry.output.file)).unwrap();
        assert_eq!(raw, copied);
        assert_eq!(entry.output.sha256, format!("{:x}", Sha256::digest(&raw)));
        assert_eq!(entry.issue.is_some(), !entry.valid);
    }
    let parsed: RecordingExportManifest =
        serde_json::from_slice(&fs::read(result.directory.join("recording-export.json")).unwrap())
            .unwrap();
    assert_eq!(parsed.fingerprint, m.fingerprint);
    assert_eq!(parsed.metadata, m.metadata);
    assert_eq!(snapshot(source.path()), before);
}

#[test]
fn recording_export_complete_audio_and_video_only_keep_exact_scope_and_source_coverage() {
    for video in [false, true] {
        let source = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = if video {
            let (r, t, c) = video_fixture();
            let mut w = a.avc(&r, &t, 0, 0, &c).unwrap();
            w.packet(0, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
                .unwrap();
            w.finish(|_| {}).unwrap();
            r
        } else {
            let (r, _, _, c) = crate::original_completion_tests::one_second(&a);
            assert!(a.finish(&r, &c).unwrap().complete);
            r
        };
        let m = run(&a, &r, dest.path()).unwrap().manifest;
        assert_eq!(m.media.len(), 1);
        assert_eq!(m.video_timeline.is_some(), video);
        assert_eq!(m.audio_timeline.is_some(), !video);
        assert_eq!(m.source_complete, !video);
        assert!(m.metadata_verified && !m.retirement_allowed && !m.session_membership_verified);
    }
}

#[test]
fn recording_export_repeat_preserves_every_file_and_modified_media_metadata_or_markers_conflict() {
    let source = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let before = snapshot(source.path());
    for role in 0..5 {
        let dest = tempfile::tempdir().unwrap();
        let first = run(&a, &r, dest.path()).unwrap();
        let files = snapshot(&first.directory);
        let times: Vec<_> = files
            .iter()
            .map(|(p, _)| fs::metadata(p).unwrap().modified().unwrap())
            .collect();
        let repeat = run(&a, &r, dest.path()).unwrap();
        assert_eq!(first.directory, repeat.directory);
        assert_eq!(snapshot(&first.directory), files);
        assert_eq!(
            files
                .iter()
                .map(|(p, _)| fs::metadata(p).unwrap().modified().unwrap())
                .collect::<Vec<_>>(),
            times
        );
        let target = match role {
            0 => first.directory.join(&first.manifest.media[0].file),
            1 => first
                .directory
                .join(&first.manifest.metadata[0].output.file),
            2 => first
                .directory
                .join(&first.manifest.audio_timeline.as_ref().unwrap().file),
            3 => first
                .directory
                .join(&first.manifest.video_timeline.as_ref().unwrap().file),
            _ => first.directory.join("recording-export.json"),
        };
        let mut bytes = fs::read(&target).unwrap();
        bytes[0] ^= 1;
        fs::write(&target, &bytes).unwrap();
        assert_eq!(run(&a, &r, dest.path()).err(), Some(Error::Conflict));
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert_eq!(snapshot(source.path()), before);
    }
}

#[test]
fn recording_export_auxiliary_digest_catches_valid_event_changes_after_last_copy() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let path = event(&a, &r, br#"{"type":"mute","localMs":12}"#);
    let original_report = a.scan(r.recording_id, r.participant_id).unwrap();
    let copies = metadata::plan(&a, &original_report, &AtomicBool::new(false)).unwrap();
    let old_fingerprint = fingerprint(&original_report, &copies).unwrap();
    let mut done = 0;
    let result = a.export_recording(
        r.recording_id,
        r.participant_id,
        dest.path(),
        &AtomicBool::new(false),
        |stage| {
            if stage == RecordingExportStage::MetadataPublished {
                done += 1;
                if done == copies.len() {
                    fs::write(&path, br#"{"type":"mute","localMs":24}"#).unwrap();
                }
            }
        },
    );
    assert_eq!(result.err(), Some(Error::Conflict));
    assert!(!marker(dest.path()));
    // The media-only report itself does not include this unused event's bytes.
    assert_eq!(
        output::fingerprint(&a.scan(r.recording_id, r.participant_id).unwrap()).unwrap(),
        output::fingerprint(&original_report).unwrap()
    );
    let next = run(&a, &r, dest.path()).unwrap();
    assert_ne!(next.manifest.fingerprint, old_fingerprint);
    assert!(
        dest.path()
            .join(format!("recording-{old_fingerprint}"))
            .is_dir()
    );
}

#[test]
fn recording_export_rechecks_first_media_after_later_scopes_and_metadata() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let before = snapshot(source.path());
    let mut changed = None;
    assert_eq!(
        a.export_recording(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &AtomicBool::new(false),
            |stage| {
                if stage == RecordingExportStage::MetadataPublished && changed.is_none() {
                    let path = find(dest.path(), ".wav");
                    let mut bytes = fs::read(&path).unwrap();
                    bytes[60] ^= 1;
                    fs::write(&path, &bytes).unwrap();
                    changed = Some((path, bytes));
                }
            }
        )
        .err(),
        Some(Error::Conflict)
    );
    let (path, bytes) = changed.unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert!(!marker(dest.path()));
    assert_eq!(snapshot(source.path()), before);
}

#[test]
fn recording_export_all_cancellation_boundaries_retry_and_final_commit_wins() {
    let source = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let before = snapshot(source.path());
    for stage in [
        RecordingExportStage::SourceVerified,
        RecordingExportStage::MediaSynced,
        RecordingExportStage::MediaPublished,
        RecordingExportStage::MetadataSynced,
        RecordingExportStage::MetadataPublished,
        RecordingExportStage::ManifestSynced,
        RecordingExportStage::ManifestPublished,
    ] {
        let dest = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let mut entered = false;
        let result = a.export_recording(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &cancel,
            |at| {
                if at == stage {
                    entered = true;
                    cancel.store(true, Ordering::Release);
                }
            },
        );
        assert!(entered);
        if stage == RecordingExportStage::ManifestPublished {
            assert!(result.is_ok() && marker(dest.path()));
        } else {
            assert_eq!(result.err(), Some(Error::Cancelled));
            assert!(!marker(dest.path()));
        }
        let resumed = run(&a, &r, dest.path()).unwrap();
        assert_eq!(resumed.manifest.media.len(), 2);
        assert!(resumed.directory.join("recording-export.json").is_file());
        assert_eq!(snapshot(source.path()), before);
    }
}

#[test]
fn recording_export_source_and_destination_leases_and_missing_or_empty_inputs_fail_closed() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let held = a.capture_lease(&r).unwrap();
    assert_eq!(run(&a, &r, dest.path()).err(), Some(Error::Busy));
    drop(held);
    assert_eq!(run(&a, &r, source.path()).err(), Some(Error::Invalid));
    let missing = dest.path().join("missing");
    assert!(run(&a, &r, &missing).is_err());
    assert!(!missing.exists());
    let (empty, t) = fixture();
    a.prepare(&empty, &t).unwrap();
    assert_eq!(run(&a, &empty, dest.path()).err(), Some(Error::Empty));
    let mut nonexistent = r.clone();
    nonexistent.recording_id = Uuid::new_v4();
    assert!(run(&a, &nonexistent, dest.path()).is_err());
    assert!(
        !source
            .path()
            .join("local")
            .join(nonexistent.recording_id.to_string())
            .exists()
    );
    let mut blocked = false;
    let result = a
        .export_recording(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &AtomicBool::new(false),
            |stage| {
                if stage == RecordingExportStage::SourceVerified {
                    blocked = matches!(a.capture_lease(&r), Err(Error::Busy));
                    assert_eq!(
                        a.export_audio(
                            r.recording_id,
                            r.participant_id,
                            dest.path(),
                            &AtomicBool::new(false),
                            |_| {}
                        )
                        .err(),
                        Some(Error::Busy)
                    );
                }
            },
        )
        .unwrap();
    assert!(blocked);
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(result.directory.join("export.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert_eq!(run(&a, &r, dest.path()).err(), Some(Error::Busy));
}

#[test]
fn recording_export_metadata_limit_is_checked_before_target_and_unknown_or_internal_files_stay_source()
 {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let oversized = event(&a, &r, &vec![b'x'; metadata::AUX_LIMIT as usize + 1]);
    assert_eq!(run(&a, &r, dest.path()).err(), Some(Error::Limit));
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
    // Remove only the exact oversized fixture file created by this test.
    fs::remove_file(oversized).unwrap();
    fs::write(
        base(&a, &r).join("events/notes.txt"),
        b"private synthetic canary",
    )
    .unwrap();
    let transfer = base(&a, &r).join("metadata/transfers");
    fs::create_dir_all(&transfer).unwrap();
    fs::write(transfer.join("canary.json"), b"keep transfer proof").unwrap();
    let before = snapshot(source.path());
    let result = run(&a, &r, dest.path()).unwrap();
    assert!(
        !result
            .manifest
            .metadata
            .iter()
            .any(|m| m.path.contains("notes")
                || m.path.contains("transfers")
                || m.path.contains(".sequence"))
    );
    assert_eq!(snapshot(source.path()), before);
}

#[test]
fn recording_export_child_timeline_changes_before_combined_commit_are_not_confirmed() {
    for name in ["audio-timeline.json", "video-timeline.json"] {
        let source = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = mixed(&a);
        let mut changed = false;
        assert_eq!(
            a.export_recording(
                r.recording_id,
                r.participant_id,
                dest.path(),
                &AtomicBool::new(false),
                |stage| {
                    if stage == RecordingExportStage::MetadataPublished && !changed {
                        fs::write(find(dest.path(), name), b"external edit").unwrap();
                        changed = true;
                    }
                }
            )
            .err(),
            Some(Error::Conflict)
        );
        assert!(changed && !marker(dest.path()));
    }
}

#[test]
fn recording_export_stream_copy_rejects_source_metadata_changed_after_planning() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let r = mixed(&a);
    let path = event(&a, &r, br#"{"type":"mute","localMs":12}"#);
    assert_eq!(
        a.export_recording(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &AtomicBool::new(false),
            |stage| {
                if stage == RecordingExportStage::SourceVerified {
                    fs::write(&path, br#"{"type":"mute","localMs":24}"#).unwrap();
                }
            }
        )
        .err(),
        Some(Error::Conflict)
    );
    assert!(!marker(dest.path()));
    assert_eq!(fs::read(path).unwrap(), br#"{"type":"mute","localMs":24}"#);
}
