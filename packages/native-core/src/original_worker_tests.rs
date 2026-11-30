use crate::{
    original_transfer::{Entry, ReceiveStage, Reply},
    original_transfer_tests::{context, source},
    original_worker::{Input, Worker},
    originals::*,
};
use std::{
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use uuid::Uuid;
struct Unblock(Arc<(Mutex<bool>, Condvar)>);
impl Drop for Unblock {
    fn drop(&mut self) {
        let (lock, cond) = &*self.0;
        if let Ok(mut released) = lock.lock() {
            *released = true;
            cond.notify_all();
        }
    }
}
async fn prepare(worker: &Worker, r: &Recording, files: &[(Entry, Vec<u8>)]) -> Uuid {
    let id = Uuid::new_v4();
    worker.request(Input::Control(serde_json::json!({"type":"offer","id":id,"recording":r,"count":files.len(),"total":files.iter().map(|f|f.0.bytes).sum::<u64>(),"complete":true}).to_string())).await.unwrap();
    worker.request(Input::Control(serde_json::json!({"type":"page","id":id,"files":files.iter().map(|f|&f.0).collect::<Vec<_>>()} ).to_string())).await.unwrap();
    worker
        .request(Input::Control(
            serde_json::json!({"type":"offer-end","id":id}).to_string(),
        ))
        .await
        .unwrap();
    assert!(matches!(
        worker.request(Input::Advance).await.unwrap(),
        Some(Reply::Get { .. })
    ));
    worker
        .request(Input::Marker(
            serde_json::json!({"type":"begin","id":id,"index":0}).to_string(),
        ))
        .await
        .unwrap();
    worker
        .request(Input::Bytes(files[0].1.clone()))
        .await
        .unwrap();
    id
}
#[tokio::test]
async fn cancelled_io_and_close_deadline_hold_the_lease_until_the_real_worker_ends() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let reached = Arc::new(tokio::sync::Notify::new());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let _unblock = Unblock(gate.clone());
    let (signal, held) = (reached.clone(), gate.clone());
    let mut worker = Worker::start_with_progress(archive.clone(), context(&r), move |stage| {
        if stage == ReceiveStage::FileSynced {
            signal.notify_one();
            let (lock, cond) = &*held;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = cond.wait(released).unwrap();
            }
        }
    })
    .unwrap();
    let id = prepare(&worker, &r, &files).await;
    let port = worker.handle();
    let finish = tokio::spawn(async move {
        port.request(Input::Marker(
            serde_json::json!({"type":"end","id":id,"index":0}).to_string(),
        ))
        .await
    });
    tokio::time::timeout(Duration::from_secs(3), reached.notified())
        .await
        .unwrap();
    assert_eq!(
        archive
            .recording_lease(r.recording_id, r.participant_id, true)
            .err()
            .map(|e| e),
        Some(OriginalError::Busy)
    );
    finish.abort();
    assert!(finish.await.unwrap_err().is_cancelled());
    assert!(
        tokio::time::timeout(Duration::from_millis(25), worker.close())
            .await
            .is_err()
    );
    assert_eq!(
        archive
            .recording_lease(r.recording_id, r.participant_id, true)
            .err()
            .map(|e| e),
        Some(OriginalError::Busy)
    );
    let (lock, cond) = &*gate;
    *lock.lock().unwrap() = true;
    cond.notify_all();
    tokio::time::timeout(Duration::from_secs(3), worker.close())
        .await
        .unwrap()
        .unwrap();
    worker.close().await.unwrap();
    assert!(
        archive
            .recording_lease(r.recording_id, r.participant_id, true)
            .is_ok()
    );
    assert_eq!(
        worker.request(Input::Advance).await.err(),
        Some(OriginalError::Cancelled)
    );
    let base = dir
        .path()
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string());
    assert_eq!(
        std::fs::read(base.join("recording.json")).unwrap(),
        files[0].1
    );
    assert!(!base.join("metadata/received").exists());
}
#[tokio::test]
async fn a_full_input_queue_stops_without_releasing_an_active_file_operation() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let reached = Arc::new(tokio::sync::Notify::new());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let _unblock = Unblock(gate.clone());
    let (signal, held) = (reached.clone(), gate.clone());
    let mut worker = Worker::start_with_progress(archive.clone(), context(&r), move |stage| {
        if stage == ReceiveStage::FileSynced {
            signal.notify_one();
            let (lock, cond) = &*held;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = cond.wait(released).unwrap();
            }
        }
    })
    .unwrap();
    let id = prepare(&worker, &r, &files).await;
    let port = worker.handle();
    let finish = tokio::spawn(async move {
        port.request(Input::Marker(
            serde_json::json!({"type":"end","id":id,"index":0}).to_string(),
        ))
        .await
    });
    tokio::time::timeout(Duration::from_secs(3), reached.notified())
        .await
        .unwrap();
    let overflowed = Arc::new(tokio::sync::Notify::new());
    let mut requests = Vec::new();
    for _ in 0..9 {
        let port = worker.handle();
        let overflowed = overflowed.clone();
        requests.push(tokio::spawn(async move {
            let result = port.request(Input::Advance).await;
            if result.as_ref().err() == Some(&OriginalError::Limit) {
                overflowed.notify_one();
            }
            result
        }));
    }
    tokio::time::timeout(Duration::from_secs(5), overflowed.notified())
        .await
        .unwrap();
    assert_eq!(
        archive
            .recording_lease(r.recording_id, r.participant_id, true)
            .err()
            .map(|e| e),
        Some(OriginalError::Busy)
    );
    let (lock, cond) = &*gate;
    *lock.lock().unwrap() = true;
    cond.notify_all();
    worker.close().await.unwrap();
    assert_eq!(finish.await.unwrap().err(), Some(OriginalError::Cancelled));
    let mut overflow = false;
    for request in requests {
        match request.await.unwrap() {
            Err(OriginalError::Limit) => overflow = true,
            Err(OriginalError::Cancelled) => (),
            other => panic!("unexpected queued result: {other:?}"),
        }
    }
    assert!(overflow);
}
#[tokio::test]
async fn oversize_input_is_rejected_before_entering_the_worker_queue() {
    let (r, _) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let mut worker = Worker::start(archive, context(&r)).unwrap();
    assert_eq!(
        worker.request(Input::Bytes(vec![0; 16385])).await.err(),
        Some(OriginalError::Limit)
    );
    worker.close().await.unwrap();
}
