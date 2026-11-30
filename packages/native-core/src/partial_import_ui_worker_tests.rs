use super::tests::{held, pause, released, setup};
use super::*;
use std::time::Duration;
use tokio::time::timeout;

fn target_held(d: &tempfile::TempDir) {
    assert_eq!(
        Archive::open(d.path().join("destination")).err(),
        Some(OriginalError::Busy)
    );
}
fn imported(d: &tempfile::TempDir, r: &crate::originals::Recording) -> PathBuf {
    d.path()
        .join("destination/local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
}

#[tokio::test]
async fn partial_ui_cancelled_await_keeps_both_roots_profile_and_same_job_until_actual_join() {
    let (d, a, p, r) = setup(ExportKind::PartialOriginalsImport);
    let (progress, ready, release) = pause(Progress::OriginalFileSynced);
    let mut job = Job::start(
        ExportKind::PartialOriginalsImport,
        a,
        p,
        r.recording_id,
        Some(r.participant_id),
        d.path().join("destination"),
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
    held(&d);
    target_held(&d);
    assert!(!imported(&d, &r).join("metadata/partial-imports").exists());
    release.send(()).unwrap();
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    released(&d);
    assert!(Archive::open(d.path().join("destination")).is_ok());
}

#[tokio::test]
async fn partial_ui_late_cancel_reports_incomplete_scope_and_notes_only_after_actual_join() {
    let (d, a, p, r) = setup(ExportKind::PartialOriginalsImport);
    let (progress, ready, release) = pause(Progress::ImportReceiptPublished);
    let mut job = Job::start(
        ExportKind::PartialOriginalsImport,
        a,
        p,
        r.recording_id,
        Some(r.participant_id),
        d.path().join("destination"),
        progress,
    )
    .unwrap();
    timeout(Duration::from_secs(10), ready)
        .await
        .unwrap()
        .unwrap();
    job.cancel();
    held(&d);
    target_held(&d);
    assert_eq!(
        std::fs::read_dir(imported(&d, &r).join("metadata/partial-imports"))
            .unwrap()
            .count(),
        1
    );
    assert!(!imported(&d, &r).join("completion.json").exists());
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    let result = job.wait().await.unwrap();
    assert_eq!(result.kind, ExportKind::PartialOriginalsImport);
    assert_eq!(result.outputs, 6);
    assert_eq!(result.metadata_files, 5);
    assert!(!result.complete);
    let mut state = ExportState::begin(
        ExportKind::PartialOriginalsImport,
        r.recording_id,
        Some(r.participant_id),
        &d.path().join("destination"),
    );
    for stage in [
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
            .contains("Teilübernahme bestätigt: 6 bestätigte Rohdatei(en)")
    );
    for text in [
        "Bestätigter Ausschnitt",
        "Quelle und Ziel bleiben Teilbestände",
        "Kein Aufnahmeabschluss übernommen",
        "Quellhinweise:",
        "Zielhinweise:",
        "Die Quelle bleibt erhalten",
        "Keine Netzwerkquittung",
        &r.recording_id.to_string(),
        &r.participant_id.to_string(),
    ] {
        assert!(state.detail.contains(text), "{}", state.detail);
    }
    assert!(!state.detail.contains("vollständig bestätigt"));
    assert_eq!(
        PathBuf::from(state.output_directory),
        std::fs::canonicalize(imported(&d, &r)).unwrap()
    );
    released(&d);
    let a = Archive::open(d.path().join("destination")).unwrap();
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    assert!(!report.complete && !report.coverage_verified);
}

#[tokio::test]
async fn partial_ui_drop_waits_for_the_actual_file_thread_before_releasing_both_roots_and_profile()
{
    let (d, a, p, r) = setup(ExportKind::PartialOriginalsImport);
    let (progress, ready, release) = pause(Progress::SourceVerified);
    let job = Job::start(
        ExportKind::PartialOriginalsImport,
        a,
        p,
        r.recording_id,
        Some(r.participant_id),
        d.path().join("destination"),
        progress,
    )
    .unwrap();
    timeout(Duration::from_secs(10), ready)
        .await
        .unwrap()
        .unwrap();
    let mut dropping = tokio::task::spawn_blocking(move || drop(job));
    assert!(
        timeout(Duration::from_millis(20), &mut dropping)
            .await
            .is_err()
    );
    held(&d);
    target_held(&d);
    release.send(()).unwrap();
    dropping.await.unwrap();
    released(&d);
    assert!(Archive::open(d.path().join("destination")).is_ok());
    assert!(!imported(&d, &r).join("metadata/partial-imports").exists());
}

#[tokio::test]
async fn partial_ui_rejects_bad_targets_and_full_sources_and_clears_older_success_details() {
    let (d, a, p, r) = setup(ExportKind::PartialOriginalsImport);
    for destination in [
        PathBuf::from("relative"),
        d.path().join("source"),
        d.path().join("source/nested"),
    ] {
        if destination.is_absolute() && destination.ends_with("nested") {
            std::fs::create_dir(&destination).unwrap();
        }
        let mut job = Job::start(
            ExportKind::PartialOriginalsImport,
            a.clone(),
            p.clone(),
            r.recording_id,
            Some(r.participant_id),
            destination,
            |_| {},
        )
        .unwrap();
        assert_eq!(job.wait().await.err(), Some(OriginalError::Invalid));
    }
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    let c = crate::original_completion_tests::completion(
        &r,
        &report.tracks[0],
        &report.segments,
        1000.,
    );
    assert!(a.finish(&r, &c).unwrap().complete);
    let mut job = Job::start(
        ExportKind::PartialOriginalsImport,
        a,
        p,
        r.recording_id,
        Some(r.participant_id),
        d.path().join("destination"),
        |_| {},
    )
    .unwrap();
    let result = job.wait().await;
    assert_eq!(result.as_ref().err(), Some(&OriginalError::Invalid));
    let mut state = ExportState::begin(
        ExportKind::PartialOriginalsImport,
        r.recording_id,
        Some(r.participant_id),
        d.path(),
    );
    state.output_directory = "old target".into();
    state.detail = "old full success".into();
    state.finish(result);
    assert!(
        state.output_directory.is_empty()
            && state.detail.is_empty()
            && state.error.contains("Teilübernahme braucht")
    );
    assert!(!d.path().join("destination/local").exists());
}
