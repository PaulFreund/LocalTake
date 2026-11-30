use super::tests::{held, pause, released, setup};
use super::*;
use std::time::Duration;
use tokio::time::timeout;

fn marker(dir: &tempfile::TempDir, r: &crate::originals::Recording) -> PathBuf {
    let p = web_archive_path(r).unwrap();
    dir.path()
        .join("destination")
        .join(&p[0])
        .join(&p[1])
        .join("metadata")
        .join(format!("{}.archive.json", r.participant_id))
}
fn destination_held(dir: &tempfile::TempDir) {
    assert_eq!(
        Archive::open(dir.path().join("destination")).err().unwrap(),
        OriginalError::Busy
    );
}
#[tokio::test]
async fn web_publication_ui_worker_cancelled_wait_keeps_all_owners_until_same_actual_join() {
    let (dir, archive, profile, r) = setup(ExportKind::WebArchive);
    let (progress, ready, release) = pause(Progress::SourceVerified);
    let mut job = Job::start(
        ExportKind::WebArchive,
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
    assert!(!marker(&dir, &r).exists());
    release.send(()).unwrap();
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    released(&dir);
    assert!(Archive::open(dir.path().join("destination")).is_ok());
    assert!(!marker(&dir, &r).exists());
    assert!(
        dir.path()
            .join("destination/localtake/native-exports")
            .is_dir()
    );
}
#[tokio::test]
async fn web_publication_ui_worker_late_cancel_waits_for_final_file_check_then_reports_scope() {
    let (dir, archive, profile, r) = setup(ExportKind::WebArchive);
    let (progress, ready, release) = pause(Progress::WebCatalogPublished);
    let mut job = Job::start(
        ExportKind::WebArchive,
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
    assert!(marker(&dir, &r).is_file());
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    let result = job.wait().await.unwrap();
    assert_eq!(result.kind, ExportKind::WebArchive);
    assert_eq!(result.outputs, 1);
    assert!(!result.complete);
    let mut state = ExportState::begin(
        ExportKind::WebArchive,
        r.recording_id,
        Some(r.participant_id),
        &dir.path().join("destination"),
    );
    state.cancel();
    state.finish(Ok(result));
    assert!(
        state.status.contains("Webarchivexport bestätigt") && !state.running && !state.cancelling
    );
    for text in [
        "Teilbestand",
        "Sitzungszugehörigkeit nicht bestätigt",
        "Inventarfingerprint und gelistete Ausgabedateien geprüft",
        "Keine bestätigte Medienabdeckung, Zustellung oder Originalfreigabe",
        "Native Zwischenkopie:",
        &r.recording_id.to_string(),
        &r.participant_id.to_string(),
    ] {
        assert!(state.detail.contains(text), "{}", state.detail);
    }
    let destination = Archive::open(dir.path().join("destination")).unwrap();
    let check = destination
        .check_web_archive_files(
            &web_archive_path(&r).unwrap(),
            &format!("{}.archive.json", r.participant_id),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(
        state.detail.contains(&check.catalog_sha256)
            && state.detail.contains(&check.declared_inventory_fingerprint)
    );
    assert!(!check.coverage_verified && !check.originals_verified && !check.retirement_allowed);
    assert_eq!(
        job.wait().await.unwrap().directory.to_string_lossy(),
        state.output_directory
    );
    released(&dir);
}
#[tokio::test]
async fn web_publication_ui_worker_drop_cancels_and_joins_both_archives() {
    let (dir, archive, profile, r) = setup(ExportKind::WebArchive);
    let (progress, ready, release) = pause(Progress::SourceVerified);
    let job = Job::start(
        ExportKind::WebArchive,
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
    assert!(!marker(&dir, &r).exists());
}
#[test]
fn web_publication_ui_progress_counts_media_only_and_errors_clear_previous_success() {
    let mut state = ExportState::begin(
        ExportKind::WebArchive,
        Uuid::new_v4(),
        Some(Uuid::new_v4()),
        &std::env::temp_dir(),
    );
    for stage in [
        WebArchivePublishStage::NativeExported,
        WebArchivePublishStage::MediaPublished,
        WebArchivePublishStage::MetadataPublished,
        WebArchivePublishStage::CatalogSynced,
        WebArchivePublishStage::CatalogPublished,
    ] {
        state.progress(stage.into());
        assert!(
            state.running
                && state.output_directory.is_empty()
                && !state.status.contains("bestätigt:")
        );
    }
    assert_eq!(state.outputs_published, 1);
    assert!(state.status.contains("Dateiprüfung wird abgewartet"));
    state.detail = "old success".into();
    state.output_directory = "old path".into();
    state.finish(Err(OriginalError::Conflict));
    assert!(state.detail.is_empty() && state.output_directory.is_empty() && !state.running);
    assert!(state.error.contains("Exportkonflikt"));
    state.finish(Err(OriginalError::Unsupported));
    assert!(
        state.error.contains("Zusatzmetadaten")
            && state.error.contains("Originale bleiben erhalten")
    );
}
