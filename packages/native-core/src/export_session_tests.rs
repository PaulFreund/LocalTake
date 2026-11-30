use super::*;
use crate::original_tests::{audio, fixture, video_fixture};
use std::time::Duration;
use tokio::time::timeout;

pub(super) fn setup(
    kind: ExportKind,
) -> (
    tempfile::TempDir,
    Arc<Archive>,
    Arc<Store>,
    crate::originals::Recording,
) {
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path().join("source")).unwrap());
    let profile =
        Arc::new(Store::open(dir.path().join("profile"), dir.path().join("locks")).unwrap());
    let r = match kind {
        ExportKind::PartialOriginalsImport => {
            crate::original_completion_tests::one_second(&archive).0
        }
        ExportKind::OriginalsImport => {
            let (r, _, _, c) = crate::original_completion_tests::one_second(&archive);
            archive.finish(&r, &c).unwrap();
            r
        }
        ExportKind::Audio
        | ExportKind::Recording
        | ExportKind::Session
        | ExportKind::WebArchive => {
            let (r, t) = fixture();
            audio(&archive, &r, &t, 0, 0, &[0.125; 960]).unwrap();
            if matches!(kind, ExportKind::Recording | ExportKind::Session) {
                let events = dir
                    .path()
                    .join("source/local")
                    .join(r.recording_id.to_string())
                    .join(r.participant_id.to_string())
                    .join("events");
                std::fs::create_dir(&events).unwrap();
                std::fs::write(events.join(format!("{}.json", Uuid::new_v4())), b"{broken")
                    .unwrap();
            }
            r
        }
        ExportKind::Video => {
            let (r, t, c) = video_fixture();
            let mut w = archive.avc(&r, &t, 0, 0, &c).unwrap();
            w.packet(0, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
                .unwrap();
            w.finish(|_| {}).unwrap();
            r
        }
    };
    if kind == ExportKind::Session {
        crate::original_session_tests::remember_recording(&archive, &r);
    }
    std::fs::create_dir(dir.path().join("destination")).unwrap();
    (dir, archive, profile, r)
}
pub(super) fn held(dir: &tempfile::TempDir) {
    assert!(matches!(
        Archive::open(dir.path().join("source")),
        Err(OriginalError::Busy)
    ));
    assert!(matches!(
        Store::open(dir.path().join("profile"), dir.path().join("locks")),
        Err(crate::Error::ProfileInUse)
    ));
}
pub(super) fn released(dir: &tempfile::TempDir) {
    assert!(Archive::open(dir.path().join("source")).is_ok());
    assert!(Store::open(dir.path().join("profile"), dir.path().join("locks")).is_ok());
}
pub(super) fn pause(
    stage: Progress,
) -> (
    impl FnMut(Progress) + Send + 'static,
    oneshot::Receiver<()>,
    std::sync::mpsc::SyncSender<()>,
) {
    let (entered, ready) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::sync_channel(1);
    let mut entered = Some(entered);
    (
        move |at| {
            if at == stage {
                if let Some(tx) = entered.take() {
                    let _ = tx.send(());
                    resume.recv_timeout(Duration::from_secs(10)).unwrap();
                }
            }
        },
        ready,
        release,
    )
}

#[tokio::test]
async fn export_owner_cancelled_wait_keeps_profile_archive_and_same_job_until_join() {
    for kind in [
        ExportKind::Audio,
        ExportKind::Video,
        ExportKind::Recording,
        ExportKind::Session,
    ] {
        let (dir, archive, profile, r) = setup(kind);
        let competing_archive = archive.clone();
        let competing_profile = profile.clone();
        let (progress, ready, release) = pause(Progress::SourceVerified);
        let mut job = Job::start(
            kind,
            archive,
            profile,
            r.recording_id,
            (kind != ExportKind::Session).then_some(r.participant_id),
            dir.path().join("destination"),
            progress,
        )
        .unwrap();
        timeout(Duration::from_secs(5), ready)
            .await
            .unwrap()
            .unwrap();
        // Even a caller bypassing the actor cannot export another scope from
        // the same recording while the first file worker holds its lease.
        let mut competing = Job::start(
            if kind == ExportKind::Audio {
                ExportKind::Video
            } else {
                ExportKind::Audio
            },
            competing_archive,
            competing_profile,
            r.recording_id,
            Some(r.participant_id),
            dir.path().join("destination"),
            |_| {},
        )
        .unwrap();
        assert!(matches!(
            timeout(Duration::from_secs(5), competing.wait())
                .await
                .unwrap(),
            Err(OriginalError::Busy)
        ));
        drop(competing);
        held(&dir);
        assert!(
            timeout(Duration::from_millis(20), job.wait())
                .await
                .is_err()
        );
        job.cancel();
        assert!(
            timeout(Duration::from_millis(20), job.wait())
                .await
                .is_err()
        );
        held(&dir);
        assert_eq!(
            std::fs::read_dir(dir.path().join("destination"))
                .unwrap()
                .count(),
            0
        );
        release.send(()).unwrap();
        assert!(matches!(job.wait().await, Err(OriginalError::Cancelled)));
        assert!(matches!(job.wait().await, Err(OriginalError::Cancelled)));
        released(&dir);
    }
}

#[tokio::test]
async fn export_owner_late_cancel_reports_committed_result_only_after_actual_join() {
    for kind in [
        ExportKind::Audio,
        ExportKind::Video,
        ExportKind::Recording,
        ExportKind::Session,
    ] {
        let (dir, archive, profile, r) = setup(kind);
        let (progress, ready, release) = pause(Progress::ManifestPublished);
        let mut job = Job::start(
            kind,
            archive,
            profile,
            r.recording_id,
            (kind != ExportKind::Session).then_some(r.participant_id),
            dir.path().join("destination"),
            progress,
        )
        .unwrap();
        timeout(Duration::from_secs(5), ready)
            .await
            .unwrap()
            .unwrap();
        job.cancel();
        held(&dir);
        assert!(
            timeout(Duration::from_millis(20), job.wait())
                .await
                .is_err()
        );
        release.send(()).unwrap();
        let result = job.wait().await.unwrap();
        assert_eq!(result.outputs, 1);
        assert_eq!(result.kind, kind);
        assert!(!result.complete);
        assert!(
            result
                .directory
                .join(match kind {
                    ExportKind::Audio => "audio-timeline.json",
                    ExportKind::Video => "video-timeline.json",
                    ExportKind::Recording => "recording-export.json",
                    ExportKind::Session => "session-export.json",
                    ExportKind::WebArchive => unreachable!("Web marker is tested separately"),
                    ExportKind::OriginalsImport | ExportKind::PartialOriginalsImport =>
                        unreachable!("Import marker is tested separately"),
                })
                .is_file()
        );
        assert_eq!(job.wait().await.unwrap().directory, result.directory);
        let mut state = ExportState::begin(
            kind,
            r.recording_id,
            (kind != ExportKind::Session).then_some(r.participant_id),
            dir.path(),
        );
        state.cancel();
        state.finish(Ok(result));
        assert!(!state.running && !state.cancelling && state.error.is_empty());
        assert!(state.status.contains("bestätigt") && state.detail.contains("Teilbestand"));
        assert_eq!(state.kind, kind);
        assert!(state.status.contains(kind.label()) && state.status.contains(kind.files()));
        if let Some(omitted) = kind.omitted() {
            assert!(state.detail.contains(omitted));
        } else if kind == ExportKind::Session {
            assert!(state.participant_id.is_none());
            for text in [
                "3 erwartet: 2 fehlend",
                "1 partiell",
                "davon 1 ungültig",
                "Keine gemeinsame Schnitt-Timeline oder Originalfreigabe",
                &r.participant_id.to_string(),
            ] {
                assert!(state.detail.contains(text), "{}", state.detail);
            }
        } else {
            assert!(
                state.detail.contains("Ein Teilnehmerbestand")
                    && state.detail.contains("davon 1 ungültig")
            );
            assert!(
                state
                    .detail
                    .contains("Sitzungszugehörigkeit nicht bestätigt")
                    && state.detail.contains("Keine Originalfreigabe")
            );
        }
        released(&dir);
    }
}

#[tokio::test]
async fn export_owner_drop_fallback_cancels_and_joins_instead_of_abandoning_io() {
    for kind in [
        ExportKind::Audio,
        ExportKind::Video,
        ExportKind::Recording,
        ExportKind::Session,
    ] {
        let (dir, archive, profile, r) = setup(kind);
        let (progress, ready, release) = pause(Progress::SourceVerified);
        let job = Job::start(
            kind,
            archive,
            profile,
            r.recording_id,
            (kind != ExportKind::Session).then_some(r.participant_id),
            dir.path().join("destination"),
            progress,
        )
        .unwrap();
        timeout(Duration::from_secs(5), ready)
            .await
            .unwrap()
            .unwrap();
        let mut dropping = tokio::task::spawn_blocking(move || drop(job));
        assert!(
            timeout(Duration::from_millis(20), &mut dropping)
                .await
                .is_err()
        );
        held(&dir);
        release.send(()).unwrap();
        dropping.await.unwrap();
        released(&dir);
        assert_eq!(
            std::fs::read_dir(dir.path().join("destination"))
                .unwrap()
                .count(),
            0
        );
    }
}

#[tokio::test]
async fn export_owner_panic_is_storage_failure_and_releases_both_owners() {
    for kind in [
        ExportKind::Audio,
        ExportKind::Video,
        ExportKind::Recording,
        ExportKind::Session,
    ] {
        let (dir, archive, profile, r) = setup(kind);
        let mut job = Job::start(
            kind,
            archive,
            profile,
            r.recording_id,
            (kind != ExportKind::Session).then_some(r.participant_id),
            dir.path().join("destination"),
            |_| panic!("synthetic progress observer failure"),
        )
        .unwrap();
        assert!(matches!(
            timeout(Duration::from_secs(5), job.wait()).await.unwrap(),
            Err(OriginalError::Storage)
        ));
        released(&dir);
    }
}

#[test]
fn export_progress_and_failure_keep_scope_and_clear_previous_success() {
    for kind in [
        ExportKind::Audio,
        ExportKind::Video,
        ExportKind::Recording,
        ExportKind::Session,
    ] {
        let mut state = ExportState::begin(
            kind,
            Uuid::new_v4(),
            (kind != ExportKind::Session).then(Uuid::new_v4),
            std::env::temp_dir().as_path(),
        );
        state.progress(Progress::SourceVerified);
        assert!(state.status.contains(kind.label()));
        state.cancel();
        let cancelling = state.status.clone();
        state.progress(Progress::OutputPublished);
        assert_eq!(state.status, cancelling);
        assert_eq!(state.outputs_published, 1);
        state.output_directory = "stale successful path".into();
        state.detail = "stale successful detail".into();
        state.finish(Err(OriginalError::Empty));
        assert!(!state.running && !state.cancelling);
        assert!(state.output_directory.is_empty() && state.detail.is_empty());
        assert!(
            state.status.contains(kind.label())
                && state.error.contains(match kind {
                    ExportKind::Audio => "Audiosegmente",
                    ExportKind::Video => "Video-/Bildschirmsegmente",
                    ExportKind::Recording => "Mediensegmente",
                    ExportKind::WebArchive => "Mediensegmente",
                    ExportKind::OriginalsImport => "Mediensegmente",
                    ExportKind::PartialOriginalsImport => "Mediensegmente",
                    ExportKind::Session => "Sitzungsroster",
                })
        );
    }
    let mut state = ExportState::begin(
        ExportKind::Video,
        Uuid::new_v4(),
        Some(Uuid::new_v4()),
        std::env::temp_dir().as_path(),
    );
    state.finish(Err(OriginalError::Unsupported));
    assert!(state.error.contains("noch nicht unterstützt") && state.status.contains("Videoexport"));
}

#[test]
fn recording_progress_counts_only_media_and_never_confirms_a_metadata_copy() {
    let mut state = ExportState::begin(
        ExportKind::Recording,
        Uuid::new_v4(),
        Some(Uuid::new_v4()),
        std::env::temp_dir().as_path(),
    );
    state.progress(RecordingExportStage::MediaPublished.into());
    assert_eq!(state.outputs_published, 1);
    for stage in [
        RecordingExportStage::MetadataSynced,
        RecordingExportStage::MetadataPublished,
        RecordingExportStage::ManifestSynced,
        RecordingExportStage::ManifestPublished,
    ] {
        state.progress(stage.into());
        assert_eq!(state.outputs_published, 1);
        assert!(state.running && state.output_directory.is_empty());
        assert!(!state.status.contains("bestätigt:"));
    }
    assert!(state.status.contains("Dateiauftrag wird beendet"));
    state.cancel();
    let cancelling = state.status.clone();
    state.progress(RecordingExportStage::MetadataPublished.into());
    assert_eq!(state.status, cancelling);
    state.finish(Err(OriginalError::Cancelled));
    state.progress(RecordingExportStage::ManifestPublished.into());
    assert!(state.status.contains("abgebrochen") && state.output_directory.is_empty());
}

#[test]
fn session_progress_counts_media_only_and_preserves_cancel_until_actual_finish() {
    let mut state = ExportState::begin(
        ExportKind::Session,
        Uuid::new_v4(),
        None,
        std::env::temp_dir().as_path(),
    );
    state.progress(SessionExportStage::MediaPublished.into());
    for stage in [
        SessionExportStage::RosterSynced,
        SessionExportStage::RosterPublished,
        SessionExportStage::MetadataSynced,
        SessionExportStage::MetadataPublished,
        SessionExportStage::ParticipantPublished,
        SessionExportStage::ManifestSynced,
        SessionExportStage::ManifestPublished,
    ] {
        state.progress(stage.into());
        assert_eq!(state.outputs_published, 1);
        assert!(
            state.running && state.output_directory.is_empty() && state.participant_id.is_none()
        );
        assert!(!state.status.contains("bestätigt:"));
    }
    state.cancel();
    let status = state.status.clone();
    state.progress(SessionExportStage::ParticipantPublished.into());
    assert_eq!(state.status, status);
    state.output_directory = "old success".into();
    state.detail = "old detail".into();
    state.finish(Err(OriginalError::Cancelled));
    assert!(state.output_directory.is_empty() && !state.running && !state.cancelling);
    assert!(!state.detail.contains("old detail"));
}

#[test]
fn session_clock_evidence_summary_reports_estimates_without_forwarding_rows_to_ui() {
    let (dir, archive, _profile, r) = setup(ExportKind::Session);
    let exported = archive
        .export_session(
            r.recording_id,
            &dir.path().join("destination"),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    let e = exported.manifest.clock_evidence.as_ref().unwrap();
    let expected = format!(
        "Clock-Schätzungen: {} zugeordnete / {} nicht zugeordnete Segmente, {} getrennte Zeitbasen.",
        e.mapped_segments,
        e.unmapped_segments,
        e.domains.len()
    );
    let summary = Summary::from(exported);
    let detail = summary.scope_detail.unwrap();
    assert!(detail.contains(&expected));
    assert!(detail.contains("Messfrische und Eingangslatenz ungeprüft"));
    assert!(!detail.contains("projectionDistanceMs") && !detail.contains("mediaStartUs"));
}

#[test]
fn export_owner_rejects_mismatched_session_and_participant_targets_before_spawning() {
    let (dir, archive, profile, r) = setup(ExportKind::Audio);
    for (kind, participant) in [
        (ExportKind::Session, Some(r.participant_id)),
        (ExportKind::Audio, None),
        (ExportKind::WebArchive, None),
    ] {
        assert_eq!(
            Job::start(
                kind,
                archive.clone(),
                profile.clone(),
                r.recording_id,
                participant,
                dir.path().join("destination"),
                |_| panic!("invalid target must not start I/O")
            )
            .err(),
            Some(OriginalError::Invalid)
        );
    }
    assert_eq!(
        std::fs::read_dir(dir.path().join("destination"))
            .unwrap()
            .count(),
        0
    );
}
