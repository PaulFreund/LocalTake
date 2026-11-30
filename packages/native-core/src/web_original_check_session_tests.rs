use super::*;
use crate::originals::*;
use std::{fs, path::Path, time::Duration};
use tokio::{
    sync::{oneshot, watch},
    time::timeout,
};

fn setup() -> (
    tempfile::TempDir,
    Arc<Archive>,
    Arc<Store>,
    Recording,
    PathBuf,
    [String; 2],
) {
    let d = tempfile::tempdir().unwrap();
    let a = Arc::new(Archive::open(d.path().join("source")).unwrap());
    let p = Arc::new(Store::open(d.path().join("profile"), d.path().join("locks")).unwrap());
    let (r, _, _, c) = crate::original_completion_tests::one_second(&a);
    a.finish(&r, &c).unwrap();
    let destination = d.path().join("web");
    fs::create_dir(&destination).unwrap();
    let path = web_archive_path(&r).unwrap();
    a.export_web_archive(
        r.recording_id,
        r.participant_id,
        &destination,
        &path,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    (d, a, p, r, destination, path)
}
fn pause(
    at: WebArchiveOriginalCheckStage,
) -> (
    impl FnMut(WebArchiveOriginalCheckStage) + Send + 'static,
    oneshot::Receiver<()>,
    std::sync::mpsc::SyncSender<()>,
) {
    let (tx, ready) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::sync_channel(1);
    let mut tx = Some(tx);
    (
        move |s| {
            if s == at {
                if let Some(tx) = tx.take() {
                    tx.send(()).unwrap();
                    resume.recv_timeout(Duration::from_secs(10)).unwrap();
                }
            }
        },
        ready,
        release,
    )
}
fn held(d: &tempfile::TempDir) {
    for root in ["source", "web"] {
        assert!(matches!(
            Archive::open(d.path().join(root)),
            Err(OriginalError::Busy)
        ));
    }
    assert!(matches!(
        Store::open(d.path().join("profile"), d.path().join("locks")),
        Err(crate::Error::ProfileInUse)
    ));
}
fn released(d: &tempfile::TempDir) {
    for root in ["source", "web"] {
        assert!(Archive::open(d.path().join(root)).is_ok());
    }
    assert!(Store::open(d.path().join("profile"), d.path().join("locks")).is_ok());
}
#[tokio::test]
async fn web_original_ui_owner_cancelled_wait_and_shared_cancel_keep_both_archives_profile_until_join()
 {
    let (d, a, p, r, destination, path) = setup();
    let (progress, ready, release) = pause(WebArchiveOriginalCheckStage::SourceVerified);
    let j = Job::start_web_original_check(
        a,
        p,
        r.recording_id,
        r.participant_id,
        destination.clone(),
        path,
        progress,
    )
    .unwrap();
    let mut job = crate::file_job::Job::WebOriginalCheck(j);
    let (state, _) = watch::channel(crate::Snapshot::default());
    state.send_modify(|s| s.web_original_check = WebOriginalCheckState::begin(&destination));
    timeout(Duration::from_secs(5), ready)
        .await
        .unwrap()
        .unwrap();
    held(&d);
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    job.cancel(&state);
    assert!(state.borrow().web_original_check.cancelling);
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    held(&d);
    release.send(()).unwrap();
    job.wait().await.publish(&state);
    job.wait().await.publish(&state);
    assert!(
        !state.borrow().web_original_check.running
            && state.borrow().web_original_check.result.is_none()
    );
    released(&d);
}
#[tokio::test]
async fn web_original_ui_owner_drop_waits_for_actual_thread_and_all_three_owners() {
    let (d, a, p, r, destination, path) = setup();
    let (progress, ready, release) = pause(WebArchiveOriginalCheckStage::SourceVerified);
    let job = Job::start_web_original_check(
        a,
        p,
        r.recording_id,
        r.participant_id,
        destination,
        path,
        progress,
    )
    .unwrap();
    ready.await.unwrap();
    let (tx, mut done) = oneshot::channel();
    let dropping = tokio::task::spawn_blocking(move || {
        drop(job);
        let _ = tx.send(());
    });
    assert!(timeout(Duration::from_millis(20), &mut done).await.is_err());
    held(&d);
    release.send(()).unwrap();
    done.await.unwrap();
    dropping.await.unwrap();
    released(&d);
}
#[tokio::test]
async fn web_original_ui_owner_late_cancel_before_return_has_no_success_or_early_release() {
    let (d, a, p, r, destination, path) = setup();
    let (progress, ready, release) = pause(WebArchiveOriginalCheckStage::CatalogBound);
    let mut job = Job::start_web_original_check(
        a,
        p,
        r.recording_id,
        r.participant_id,
        destination,
        path,
        progress,
    )
    .unwrap();
    ready.await.unwrap();
    job.cancel();
    held(&d);
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    assert_eq!(job.wait().await.err(), Some(OriginalError::Cancelled));
    released(&d);
}
fn copy(source: &Path, target: &Path) {
    fs::create_dir(target).unwrap();
    for e in fs::read_dir(source).unwrap() {
        let path = e.unwrap().path();
        let to = target.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &to);
        } else {
            fs::copy(path, to).unwrap();
        }
    }
}
#[tokio::test]
async fn web_original_ui_owner_aliases_same_canonical_archive_and_caches_actual_completed_result() {
    let (d, a, p, r, destination, path) = setup();
    let source = d.path().join("source");
    copy(&destination.join(&path[0]), &source.join(&path[0]));
    let mut job =
        Job::start_web_original_check(a, p, r.recording_id, r.participant_id, source, path, |_| {})
            .unwrap();
    let first = job.wait().await.unwrap();
    job.cancel();
    let again = job.wait().await.unwrap();
    assert_eq!(first.source_fingerprint, again.source_fingerprint);
    assert!(
        again.original_file_hashes_verified && again.source_complete && !again.retirement_allowed
    );
    released(&d);
}
#[test]
fn web_original_ui_state_progress_never_commits_success_and_error_cancel_clear_previous_result() {
    let (_d, a, _p, r, destination, path) = setup();
    let result = a
        .check_web_archive_originals_at(
            r.recording_id,
            r.participant_id,
            &destination,
            &path,
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    let mut state = WebOriginalCheckState::begin(&destination);
    state.progress(WebArchiveOriginalCheckStage::CatalogBound);
    assert!(state.running && state.result.is_none());
    state.finish(Ok(result.clone()));
    assert!(state.result.is_some() && !state.running);
    for error in [
        OriginalError::Conflict,
        OriginalError::Checksum,
        OriginalError::Busy,
        OriginalError::Unsupported,
        OriginalError::Cancelled,
    ] {
        state.finish(Ok(result.clone()));
        state.finish(Err(error));
        assert!(state.result.is_none() && !state.running && !state.cancelling);
    }
    state = WebOriginalCheckState::begin(&destination);
    state.cancel();
    let cancelling = state.status.clone();
    state.progress(WebArchiveOriginalCheckStage::CatalogBound);
    assert_eq!(state.status, cancelling);
    assert!(state.result.is_none());
}
#[test]
fn web_original_ui_owner_rejects_nil_identity_and_relative_target_before_thread_spawn() {
    let (_d, a, p, r, destination, path) = setup();
    for (rid, pid, target) in [
        (Uuid::nil(), r.participant_id, destination.clone()),
        (r.recording_id, Uuid::nil(), destination),
        (r.recording_id, r.participant_id, PathBuf::from("relative")),
    ] {
        assert_eq!(
            Job::start_web_original_check(
                a.clone(),
                p.clone(),
                rid,
                pid,
                target,
                path.clone(),
                |_| panic!("must not spawn")
            )
            .err(),
            Some(OriginalError::Invalid)
        );
    }
}
