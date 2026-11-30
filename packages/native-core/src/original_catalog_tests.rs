use crate::{original_completion_tests::one_second, originals::*};
use std::{fs, path::PathBuf};

fn base(root: &std::path::Path, recording: &Recording) -> PathBuf {
    root.join("local")
        .join(recording.recording_id.to_string())
        .join(recording.participant_id.to_string())
}
fn status(archive: &Archive, recording: &Recording) -> CompletionMetadata {
    archive
        .catalog()
        .unwrap()
        .into_iter()
        .find(|entry| entry.recording_id == recording.recording_id)
        .unwrap()
        .completion
}

#[test]
fn catalog_distinguishes_stop_reports_without_upgrading_them_to_media_verification() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, segment, completion) = one_second(&archive);
    let path = base(dir.path(), &recording);
    assert_eq!(status(&archive, &recording), CompletionMetadata::Missing);
    assert!(archive.finish(&recording, &completion).unwrap().complete);
    assert_eq!(
        status(&archive, &recording),
        CompletionMetadata::SourcesSaved
    );
    let media = path
        .join("tracks")
        .join(segment.track_id.to_string())
        .join(segment.epoch_id.to_string())
        .join(&segment.file_name);
    fs::write(&media, b"synthetic damaged media").unwrap();
    let before = fs::read(path.join("completion.json")).unwrap();
    // The cheap catalog reads neither media nor commit receipts. A separate
    // actual scan must still reject the changed media.
    assert_eq!(
        status(&archive, &recording),
        CompletionMetadata::SourcesSaved
    );
    assert!(
        !archive
            .scan(recording.recording_id, recording.participant_id)
            .unwrap()
            .complete
    );
    assert_eq!(fs::read(&media).unwrap(), b"synthetic damaged media");
    assert_eq!(fs::read(path.join("completion.json")).unwrap(), before);
}

#[test]
fn catalog_reports_open_source_states_errors_issues_and_missing_window_as_partial() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, completion) = one_second(&archive);
    let path = base(dir.path(), &recording).join("completion.json");
    let mut cases = Vec::new();
    for state in [
        SourceState::Recording,
        SourceState::Finalizing,
        SourceState::Failed,
        SourceState::Partial,
    ] {
        let mut changed = completion.clone();
        changed.sources[0].state = state;
        cases.push(changed);
    }
    let mut changed = completion.clone();
    changed.sources[0].error = Some("interrupted".into());
    cases.push(changed);
    let mut changed = completion.clone();
    changed.issues.push("unconfirmed stop".into());
    cases.push(changed);
    let mut changed = completion.clone();
    changed.timing = None;
    cases.push(changed);
    let mut changed = completion.clone();
    changed.sources.clear();
    cases.push(changed);
    for changed in cases {
        let bytes = serde_json::to_vec(&changed).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(status(&archive, &recording), CompletionMetadata::Partial);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    let mut recording = recording;
    recording.track_ids.push(uuid::Uuid::new_v4());
    fs::write(
        base(dir.path(), &recording).join("recording.json"),
        serde_json::to_vec(&recording).unwrap(),
    )
    .unwrap();
    fs::write(&path, serde_json::to_vec(&completion).unwrap()).unwrap();
    assert_eq!(status(&archive, &recording), CompletionMetadata::Partial);
}

#[test]
fn catalog_rejects_foreign_duplicate_unknown_and_malformed_stop_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, completion) = one_second(&archive);
    let path = base(dir.path(), &recording).join("completion.json");
    let mut cases = vec![b"{broken".to_vec()];
    let mut changed = completion.clone();
    changed.recording_id = uuid::Uuid::new_v4();
    cases.push(serde_json::to_vec(&changed).unwrap());
    let mut changed = completion.clone();
    changed.participant_id = uuid::Uuid::new_v4();
    cases.push(serde_json::to_vec(&changed).unwrap());
    let mut changed = completion.clone();
    changed.sources.push(changed.sources[0].clone());
    cases.push(serde_json::to_vec(&changed).unwrap());
    let mut changed = completion.clone();
    changed.sources[0].track_id = uuid::Uuid::new_v4();
    cases.push(serde_json::to_vec(&changed).unwrap());
    let mut changed = completion.clone();
    changed.finished_at = "invalid timestamp".into();
    cases.push(serde_json::to_vec(&changed).unwrap());
    let mut changed = completion.clone();
    changed.format_version = 2;
    cases.push(serde_json::to_vec(&changed).unwrap());
    let mut changed = serde_json::to_value(&completion).unwrap();
    changed["complete"] = true.into();
    cases.push(serde_json::to_vec(&changed).unwrap());
    for bytes in cases {
        fs::write(&path, &bytes).unwrap();
        assert_eq!(status(&archive, &recording), CompletionMetadata::Unreadable);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn catalog_bounds_stop_metadata_and_retains_healthy_neighbors() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, _) = one_second(&archive);
    let (healthy, _, _, completion) = one_second(&archive);
    archive.finish(&healthy, &completion).unwrap();
    let path = base(dir.path(), &recording).join("completion.json");
    let oversized = vec![b' '; 64 * 1024 + 1];
    fs::write(&path, &oversized).unwrap();
    assert_eq!(status(&archive, &recording), CompletionMetadata::Unreadable);
    assert_eq!(status(&archive, &healthy), CompletionMetadata::SourcesSaved);
    assert_eq!(fs::read(path).unwrap(), oversized);
}

#[test]
fn catalog_keeps_absent_and_non_file_stop_evidence_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, _) = one_second(&archive);
    assert_eq!(status(&archive, &recording), CompletionMetadata::Missing);
    let path = base(dir.path(), &recording).join("completion.json");
    fs::create_dir(&path).unwrap();
    assert_eq!(status(&archive, &recording), CompletionMetadata::Unreadable);
    assert!(path.is_dir());
}

#[test]
fn catalog_does_not_associate_completion_without_valid_recording_identity() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, completion) = one_second(&archive);
    archive.finish(&recording, &completion).unwrap();
    let path = base(dir.path(), &recording).join("recording.json");
    fs::write(&path, b"{broken").unwrap();
    assert_eq!(status(&archive, &recording), CompletionMetadata::Unchecked);
    assert!(archive.catalog().unwrap()[0].issue.is_some());
    assert_eq!(fs::read(path).unwrap(), b"{broken");
}

#[test]
fn older_serialized_catalog_entries_default_to_unchecked_stop_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, _) = one_second(&archive);
    let mut value = serde_json::to_value(&archive.catalog().unwrap()[0]).unwrap();
    value.as_object_mut().unwrap().remove("completion");
    let entry: OriginalEntry = serde_json::from_value(value).unwrap();
    assert_eq!(entry.recording_id, recording.recording_id);
    assert_eq!(entry.completion, CompletionMetadata::Unchecked);
}

#[cfg(unix)]
#[test]
fn catalog_rejects_dangling_completion_links_instead_of_calling_them_absent() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (recording, _, _, _) = one_second(&archive);
    std::os::unix::fs::symlink(
        dir.path().join("not-present"),
        base(dir.path(), &recording).join("completion.json"),
    )
    .unwrap();
    assert_eq!(status(&archive, &recording), CompletionMetadata::Unreadable);
}
