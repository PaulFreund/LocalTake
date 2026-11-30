use super::tests::{held, pause, released, setup};
use super::*;
use std::time::Duration;
use tokio::time::timeout;

fn destination_held(dir: &tempfile::TempDir) {
    assert_eq!(
        Archive::open(dir.path().join("destination")).err(),
        Some(OriginalError::Busy)
    );
}
fn imported(dir: &tempfile::TempDir, r: &crate::originals::Recording) -> PathBuf {
    dir.path()
        .join("destination/local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
}

#[tokio::test]
async fn import_ui_cancelled_wait_keeps_both_archives_profile_and_participant_leases_until_same_join()
 {
    let (dir, archive, profile, r) = setup(ExportKind::OriginalsImport);
    let (progress, ready, release) = pause(Progress::OriginalFileSynced);
    let mut job = Job::start(
        ExportKind::OriginalsImport,
        archive,
        profile,
        r.recording_id,
        Some(r.participant_id),
        dir.path().join("destination"),
        progress,
    )
    .unwrap();
    timeout(Duration::from_secs(10), ready)
        .await
        .unwrap()
        .unwrap();
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    job.cancel();
    held(&dir);
    destination_held(&dir);
    assert!(!imported(&dir, &r).join("metadata/imports").exists());
    release.send(()).unwrap();
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    released(&dir);
    assert!(Archive::open(dir.path().join("destination")).is_ok());
    assert!(!imported(&dir, &r).join("metadata/imports").exists());
}

#[tokio::test]
async fn import_ui_late_cancel_keeps_receipt_and_reports_exact_scope_only_after_actual_join() {
    let (dir, archive, profile, r) = setup(ExportKind::OriginalsImport);
    let (progress, ready, release) = pause(Progress::ImportReceiptPublished);
    let mut job = Job::start(
        ExportKind::OriginalsImport,
        archive,
        profile,
        r.recording_id,
        Some(r.participant_id),
        dir.path().join("destination"),
        progress,
    )
    .unwrap();
    timeout(Duration::from_secs(10), ready)
        .await
        .unwrap()
        .unwrap();
    job.cancel();
    held(&dir);
    destination_held(&dir);
    assert_eq!(
        std::fs::read_dir(imported(&dir, &r).join("metadata/imports"))
            .unwrap()
            .count(),
        1
    );
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    let result = job.wait().await.unwrap();
    assert_eq!(result.kind, ExportKind::OriginalsImport);
    assert_eq!(result.outputs, 7);
    assert_eq!(result.metadata_files, 6);
    assert!(result.complete);
    let mut state = ExportState::begin(
        ExportKind::OriginalsImport,
        r.recording_id,
        Some(r.participant_id),
        &dir.path().join("destination"),
    );
    for stage in [
        OriginalImportStage::FileSynced,
        OriginalImportStage::FilePublished,
        OriginalImportStage::ReceiptSynced,
        OriginalImportStage::ReceiptPublished,
    ] {
        state.progress(stage.into());
        assert!(
            state.running
                && state.output_directory.is_empty()
                && !state.status.contains("bestätigt:")
        );
    }
    state.cancel();
    state.finish(Ok(result));
    assert!(!state.running && !state.cancelling && state.error.is_empty());
    assert!(
        state
            .status
            .contains("Originalübernahme bestätigt: 7 Originaldatei(en)")
    );
    for text in [
        "7 Dateien neu kopiert",
        "1 Medien, 6 Metadaten",
        "Keine Netzwerkquittung",
        "Originalfreigabe",
        &r.recording_id.to_string(),
        &r.participant_id.to_string(),
    ] {
        assert!(state.detail.contains(text), "{}", state.detail);
    }
    assert_eq!(
        PathBuf::from(state.output_directory),
        std::fs::canonicalize(imported(&dir, &r)).unwrap()
    );
    released(&dir);
    let a = Archive::open(dir.path().join("destination")).unwrap();
    assert!(a.scan(r.recording_id, r.participant_id).unwrap().complete);
}

#[tokio::test]
async fn import_ui_drop_waits_for_actual_file_thread_and_cancels_before_receipt() {
    let (dir, archive, profile, r) = setup(ExportKind::OriginalsImport);
    let (progress, ready, release) = pause(Progress::SourceVerified);
    let job = Job::start(
        ExportKind::OriginalsImport,
        archive,
        profile,
        r.recording_id,
        Some(r.participant_id),
        dir.path().join("destination"),
        progress,
    )
    .unwrap();
    timeout(Duration::from_secs(10), ready)
        .await
        .unwrap()
        .unwrap();
    let mut dropped = tokio::task::spawn_blocking(move || drop(job));
    assert!(
        timeout(Duration::from_millis(20), &mut dropped)
            .await
            .is_err()
    );
    held(&dir);
    destination_held(&dir);
    release.send(()).unwrap();
    dropped.await.unwrap();
    released(&dir);
    assert!(Archive::open(dir.path().join("destination")).is_ok());
    assert!(!imported(&dir, &r).join("metadata/imports").exists());
}

#[tokio::test]
async fn import_ui_rejects_partial_and_bad_targets_and_clears_previous_result() {
    let (dir, archive, profile, r) = setup(ExportKind::OriginalsImport);
    for destination in [
        PathBuf::from("relative"),
        dir.path().join("source"),
        dir.path().join("source/nested"),
    ] {
        if destination.is_absolute() && destination.ends_with("nested") {
            std::fs::create_dir(&destination).unwrap();
        }
        let mut job = Job::start(
            ExportKind::OriginalsImport,
            archive.clone(),
            profile.clone(),
            r.recording_id,
            Some(r.participant_id),
            destination,
            |_| {},
        )
        .unwrap();
        assert_eq!(job.wait().await.err(), Some(OriginalError::Invalid));
    }
    let complete = dir
        .path()
        .join("source/local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("completion.json");
    let raw = std::fs::read(&complete).unwrap();
    std::fs::remove_file(&complete).unwrap();
    let mut job = Job::start(
        ExportKind::OriginalsImport,
        archive,
        profile,
        r.recording_id,
        Some(r.participant_id),
        dir.path().join("destination"),
        |_| {},
    )
    .unwrap();
    let result = job.wait().await;
    assert_eq!(result.as_ref().err(), Some(&OriginalError::Incomplete));
    let mut state = ExportState::begin(
        ExportKind::OriginalsImport,
        r.recording_id,
        Some(r.participant_id),
        dir.path(),
    );
    state.detail = "old success".into();
    state.output_directory = "old path".into();
    state.finish(result);
    assert!(
        state.detail.is_empty()
            && state.output_directory.is_empty()
            && state.error.contains("Teilbestände bleiben erhalten")
    );
    assert!(!dir.path().join("destination/local").exists());
    std::fs::write(complete, raw).unwrap();
}
