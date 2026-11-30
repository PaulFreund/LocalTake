use super::*;
use crate::original_web_archive_check_tests::fixture;
use std::time::Duration;
use tokio::{sync::oneshot, time::timeout};
fn setup() -> (
    tempfile::TempDir,
    Arc<Archive>,
    Arc<Store>,
    [String; 2],
    String,
    Uuid,
    Uuid,
) {
    let d = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(d.path().join("source")).unwrap());
    let profile = Arc::new(Store::open(d.path().join("profile"), d.path().join("locks")).unwrap());
    let (c, _, path, name) = fixture(&d.path().join("source"), b"abc");
    let r = Uuid::parse_str(c["inventory"]["recording"]["recordingId"].as_str().unwrap()).unwrap();
    let p = Uuid::parse_str(
        c["inventory"]["recording"]["participantId"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    (d, archive, profile, path, name, r, p)
}
fn held(d: &tempfile::TempDir) {
    assert!(matches!(
        Archive::open(d.path().join("source")),
        Err(OriginalError::Busy)
    ));
    assert!(matches!(
        Store::open(d.path().join("profile"), d.path().join("locks")),
        Err(crate::Error::ProfileInUse)
    ));
}
fn released(d: &tempfile::TempDir) {
    assert!(Archive::open(d.path().join("source")).is_ok());
    assert!(Store::open(d.path().join("profile"), d.path().join("locks")).is_ok());
}
fn pause() -> (
    impl FnMut(WebArchiveCheckStage) + Send + 'static,
    oneshot::Receiver<()>,
    std::sync::mpsc::SyncSender<()>,
) {
    let (entered, ready) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::sync_channel(1);
    let mut entered = Some(entered);
    (
        move |stage| {
            if stage == WebArchiveCheckStage::CatalogRead {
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
async fn web_check_owner_cancelled_wait_and_cancel_keep_profile_archive_until_actual_join() {
    let (d, a, p, path, name, r, id) = setup();
    let (progress, ready, release) = pause();
    let mut job = Job::start_web_check(a, p, path, name, r, id, progress).unwrap();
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
    job.cancel();
    assert!(
        timeout(Duration::from_millis(20), job.wait())
            .await
            .is_err()
    );
    held(&d);
    release.send(()).unwrap();
    assert!(matches!(job.wait().await, Err(OriginalError::Cancelled)));
    assert!(matches!(job.wait().await, Err(OriginalError::Cancelled)));
    released(&d);
}
#[tokio::test]
async fn web_check_owner_drop_and_panic_release_only_after_real_thread_exit() {
    let (d, a, p, path, name, r, id) = setup();
    let (progress, ready, release) = pause();
    let job = Job::start_web_check(a, p, path, name, r, id, progress).unwrap();
    ready.await.unwrap();
    let (done, mut finished) = oneshot::channel();
    let dropping = tokio::task::spawn_blocking(move || {
        drop(job);
        let _ = done.send(());
    });
    assert!(
        timeout(Duration::from_millis(20), &mut finished)
            .await
            .is_err()
    );
    held(&d);
    release.send(()).unwrap();
    finished.await.unwrap();
    dropping.await.unwrap();
    released(&d);
    let (d, a, p, path, name, r, id) = setup();
    let mut job = Job::start_web_check(a, p, path, name, r, id, |stage| {
        if stage == WebArchiveCheckStage::CatalogRead {
            panic!("synthetic web check worker panic");
        }
    })
    .unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(5), job.wait()).await.unwrap(),
        Err(OriginalError::Storage)
    ));
    released(&d);
}
#[tokio::test]
async fn web_check_owner_matches_expected_full_identity_and_rejects_nil_before_spawn() {
    let (d, a, p, path, name, r, id) = setup();
    assert!(matches!(
        Job::start_web_check(
            a.clone(),
            p.clone(),
            path.clone(),
            name.clone(),
            Uuid::nil(),
            id,
            |_| panic!("invalid ID must not spawn")
        ),
        Err(OriginalError::Invalid)
    ));
    let mut wrong = Job::start_web_check(
        a.clone(),
        p.clone(),
        path.clone(),
        name.clone(),
        Uuid::new_v4(),
        id,
        |_| {},
    )
    .unwrap();
    assert!(matches!(wrong.wait().await, Err(OriginalError::Conflict)));
    let mut right = Job::start_web_check(a, p, path, name, r, id, |_| {}).unwrap();
    let result = right.wait().await.unwrap();
    right.cancel();
    assert_eq!(
        right.wait().await.unwrap().catalog_sha256,
        result.catalog_sha256
    );
    released(&d);
}
#[test]
fn web_check_state_never_reports_progress_as_success_and_clears_previous_result_on_error_cancel() {
    let (_d, a, _p, path, name, r, id) = setup();
    let result = a
        .check_web_archive_files(
            &path,
            &name,
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!((result.recording_id, result.participant_id), (r, id));
    let mut state = WebArchiveCheckState::begin(path.clone(), name.clone());
    state.progress(WebArchiveCheckStage::CatalogRechecked);
    assert!(state.running && state.result.is_none());
    state.finish(Ok(result.clone()));
    assert!(
        state.result.is_some() && !state.running && state.status.contains("Letzte Dateiprüfung")
    );
    for error in [
        OriginalError::Fingerprint,
        OriginalError::Checksum,
        OriginalError::Conflict,
        OriginalError::Cancelled,
    ] {
        state.result = Some(result.clone());
        state.finish(Err(error));
        assert!(state.result.is_none() && !state.running && !state.cancelling);
    }
    state = WebArchiveCheckState::begin(path, name);
    state.cancel();
    let status = state.status.clone();
    state.progress(WebArchiveCheckStage::MediaFileVerified);
    assert_eq!(state.status, status);
    assert!(state.running && state.result.is_none());
}
