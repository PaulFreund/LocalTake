use super::*;
use crate::original_tests::{audio, epoch, fixture};
use crate::originals::{CommitStage, Recording, Track};
use std::{fs, sync::atomic::AtomicBool, time::Duration};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::timeout,
};

fn setup() -> (
    tempfile::TempDir,
    Arc<Archive>,
    Arc<Store>,
    Recording,
    Track,
) {
    let d = tempfile::tempdir().unwrap();
    let a = Arc::new(Archive::open(d.path().join("source")).unwrap());
    let p = Arc::new(Store::open(d.path().join("profile"), d.path().join("locks")).unwrap());
    let (r, t) = fixture();
    audio(&a, &r, &t, 0, 0, &[0.25, -0.0].repeat(4800)).unwrap();
    let mut writer = a.audio(&r, &t, 1, 4800).unwrap();
    writer.samples(&[0.5, -0.25].repeat(4800)).unwrap();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| writer.finish(|s| {
            if s == CommitStage::MediaSynced {
                panic!("synthetic finalized candidate");
            }
        })))
        .is_err()
    );
    (d, a, p, r, t)
}
fn pause(
    stage: RecoveryStage,
) -> (
    impl FnMut(RecoveryStage) + Send + 'static,
    oneshot::Receiver<()>,
    std::sync::mpsc::SyncSender<()>,
) {
    let (tx, ready) = oneshot::channel();
    let (release, receive) = std::sync::mpsc::sync_channel(1);
    let mut tx = Some(tx);
    (
        move |s| {
            if s == stage {
                if let Some(tx) = tx.take() {
                    let _ = tx.send(());
                    receive.recv_timeout(Duration::from_secs(10)).unwrap();
                }
            }
        },
        ready,
        release,
    )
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

#[tokio::test]
async fn original_repair_cancelled_wait_keeps_owners_and_exclusive_recording_until_real_join() {
    for stage in [
        RecoveryStage::InventoryScanned,
        RecoveryStage::ReceiptRecovered,
        RecoveryStage::SourceRechecked,
    ] {
        let (d, a, p, r, t) = setup();
        let baseline =
            fs::read(epoch(&d.path().join("source"), &r, &t).join("000000_0000000000us.wav"))
                .unwrap();
        let (progress, ready, release) = pause(stage);
        let mut job =
            Job::start_original_repair(a.clone(), p, r.recording_id, r.participant_id, progress)
                .unwrap();
        timeout(Duration::from_secs(5), ready)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            a.recording_lease(r.recording_id, r.participant_id, false),
            Err(OriginalError::Busy)
        ));
        drop(a);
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
        let a = Archive::open(d.path().join("source")).unwrap();
        let report = a.scan(r.recording_id, r.participant_id).unwrap();
        assert!(!report.complete);
        assert_eq!(
            report.segments.len(),
            if stage == RecoveryStage::InventoryScanned {
                1
            } else {
                2
            }
        );
        assert_eq!(
            fs::read(epoch(&d.path().join("source"), &r, &t).join("000000_0000000000us.wav"))
                .unwrap(),
            baseline
        );
        let result = a
            .recover_checked(
                r.recording_id,
                r.participant_id,
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
        assert_eq!(
            result.recovery.repaired,
            usize::from(stage == RecoveryStage::InventoryScanned)
        );
        assert_eq!(result.report.segments.len(), 2);
        assert!(!result.report.complete);
    }
}

#[tokio::test]
async fn original_repair_drop_and_worker_panic_release_only_after_thread_end() {
    let (d, a, p, r, _) = setup();
    let (progress, ready, release) = pause(RecoveryStage::InventoryScanned);
    let job = Job::start_original_repair(a, p, r.recording_id, r.participant_id, progress).unwrap();
    ready.await.unwrap();
    let (tx, mut done) = oneshot::channel();
    let task = tokio::task::spawn_blocking(move || {
        drop(job);
        let _ = tx.send(());
    });
    assert!(timeout(Duration::from_millis(20), &mut done).await.is_err());
    held(&d);
    release.send(()).unwrap();
    done.await.unwrap();
    task.await.unwrap();
    released(&d);
    let (d, a, p, r, _) = setup();
    let mut job = Job::start_original_repair(a, p, r.recording_id, r.participant_id, |_| {
        panic!("synthetic worker panic")
    })
    .unwrap();
    assert!(matches!(job.wait().await, Err(OriginalError::Storage)));
    released(&d);
}

#[tokio::test]
async fn original_repair_validates_ids_excludes_live_writer_and_repeats_honest_partial_report() {
    let (d, a, p, r, t) = setup();
    assert!(matches!(
        Job::start_original_repair(
            a.clone(),
            p.clone(),
            Uuid::nil(),
            r.participant_id,
            |_| panic!()
        ),
        Err(OriginalError::Invalid)
    ));
    let mut wrong = Job::start_original_repair(
        a.clone(),
        p.clone(),
        Uuid::new_v4(),
        r.participant_id,
        |_| {},
    )
    .unwrap();
    assert!(wrong.wait().await.is_err());
    let writer = a.audio(&r, &t, 2, 9600).unwrap();
    let mut busy = Job::start_original_repair(
        a.clone(),
        p.clone(),
        r.recording_id,
        r.participant_id,
        |_| {},
    )
    .unwrap();
    assert!(matches!(busy.wait().await, Err(OriginalError::Busy)));
    drop(writer);
    for expected in [1, 0] {
        let mut job = Job::start_original_repair(
            a.clone(),
            p.clone(),
            r.recording_id,
            r.participant_id,
            |_| {},
        )
        .unwrap();
        let result = job.wait().await.unwrap();
        assert_eq!(result.recording_id, r.recording_id);
        assert_eq!(result.participant_id, r.participant_id);
        assert_eq!(result.repaired_segments, expected);
        assert_eq!(result.verified_segments, 2);
        assert!(!result.source_complete && !result.coverage_verified);
        assert!(result.uncommitted_files > 0);
        let mut state = OriginalRepairState::begin(r.recording_id, r.participant_id);
        state.finish(Ok(result));
        assert!(state.status.contains("Teilbestand"));
        assert!(state.detail.contains("Kein neuer Aufnahmeabschluss"));
        state = OriginalRepairState::begin(r.recording_id, r.participant_id);
        assert!(state.result.is_none() && state.detail.is_empty());
        state.cancel();
        state.progress(RecoveryStage::SourceRechecked);
        assert!(state.status.contains("Abbruch"));
        state.finish(Err(OriginalError::Cancelled));
        assert!(state.result.is_none() && state.error.is_empty());
    }
    assert!(
        !d.path()
            .join("source/local")
            .join(r.recording_id.to_string())
            .join(r.participant_id.to_string())
            .join("completion.json")
            .exists()
    );
}

#[tokio::test]
async fn original_repair_actor_uses_saved_archive_rejects_wrong_identity_and_can_export_after_join()
{
    let (d, a, p, r, _) = setup();
    p.save_archive_choice(Some(&d.path().join("source")))
        .unwrap();
    drop(a);
    let (tx, rx) = mpsc::channel(16);
    let (state, mut latest) = watch::channel(crate::Snapshot::default());
    let actor = tokio::spawn(crate::run(p, rx, state));
    timeout(
        Duration::from_secs(5),
        latest.wait_for(|s| s.archive.available && !s.busy),
    )
    .await
    .unwrap()
    .unwrap();
    tx.send(crate::Command::RepairOriginals {
        recording_id: r.recording_id,
        participant_id: Uuid::new_v4(),
    })
    .await
    .unwrap();
    timeout(
        Duration::from_secs(5),
        latest.wait_for(|s| !s.error.is_empty()),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!latest.borrow().original_repair.running);
    tx.send(crate::Command::RepairOriginals {
        recording_id: r.recording_id,
        participant_id: r.participant_id,
    })
    .await
    .unwrap();
    timeout(
        Duration::from_secs(5),
        latest.wait_for(|s| s.original_repair.result.is_some()),
    )
    .await
    .unwrap()
    .unwrap();
    let snapshot = latest.borrow().clone();
    assert!(!snapshot.original_repair.running && snapshot.error.is_empty());
    assert_eq!(
        snapshot.original_repair.result.unwrap().repaired_segments,
        1
    );
    let destination = d.path().join("export");
    fs::create_dir(&destination).unwrap();
    tx.send(crate::Command::Export {
        kind: crate::ExportKind::Recording,
        recording_id: r.recording_id,
        participant_id: r.participant_id,
        destination,
    })
    .await
    .unwrap();
    timeout(
        Duration::from_secs(5),
        latest.wait_for(|s| !s.export.output_directory.is_empty()),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(latest.borrow().original_repair.result.is_none());
    tx.send(crate::Command::Shutdown).await.unwrap();
    actor.await.unwrap();
    released(&d);
}
