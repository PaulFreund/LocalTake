use super::*;
use crate::{
    Credentials,
    originals::{Kind, SourceStatus},
};
use std::{
    sync::{Condvar, Mutex},
    time::Duration,
};

fn room() -> SavedRoom {
    SavedRoom {
        version: 1,
        endpoint: Endpoint::parse("http://127.0.0.1:43179").unwrap(),
        name: "Synthetic completion".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    }
}
fn status() -> TakeStatus {
    TakeStatus {
        recording_id: Uuid::new_v4(),
        state: SourceState::Partial,
        sources: vec![SourceStatus {
            track_id: Uuid::new_v4(),
            label: "Synthetic".into(),
            kind: Kind::Audio,
            state: SourceState::Partial,
            saved_seconds: 1.25,
            captured_seconds: 1.5,
            bytes: 128,
            segments: 1,
            error: Some("Synthetic interruption".into()),
            warning: None,
        }],
    }
}
#[test]
fn completion_reopens_exact_identity_and_only_replaces_a_distinct_final_take() {
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile");
    let locks = root.path().join("locks");
    let room = room();
    let first = status();
    let store = Store::open(&profile, &locks).unwrap();
    store.save(&room).unwrap();
    assert_eq!(store.recording_completion(&room).unwrap(), None);
    store.save_recording_completion(&room, &first).unwrap();
    let path = store.completion_path(&room).unwrap();
    let before = fs::read(&path).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    store.save_recording_completion(&room, &first).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
    let mut conflict = first.clone();
    conflict.sources[0].bytes += 1;
    assert!(store.save_recording_completion(&room, &conflict).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(store);
    let store = Store::open(&profile, &locks).unwrap();
    assert_eq!(store.recording_completion(&room).unwrap(), Some(first));
    let mut other = room.clone();
    other.endpoint = Endpoint::parse("http://127.0.0.1:43180").unwrap();
    store.save(&other).unwrap();
    assert_eq!(store.recording_completion(&other).unwrap(), None);
    fs::copy(&path, store.completion_path(&other).unwrap()).unwrap();
    assert!(store.recording_completion(&other).is_err());
    other = room.clone();
    other.credentials.participant_id = Uuid::new_v4();
    assert!(store.recording_completion(&other).is_err());
    let next = status();
    store.save_recording_completion(&room, &next).unwrap();
    assert_eq!(store.recording_completion(&room).unwrap(), Some(next));
}
#[test]
fn completion_rejects_malformed_oversized_nonfinal_and_unbound_metadata_without_replacement() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path().join("profile"), root.path().join("locks")).unwrap();
    let room = room();
    store.save(&room).unwrap();
    let valid = status();
    store.save_recording_completion(&room, &valid).unwrap();
    let path = store.completion_path(&room).unwrap();
    let before = fs::read(&path).unwrap();
    let mut bad = vec![];
    let mut s = valid.clone();
    s.recording_id = Uuid::nil();
    bad.push(s);
    let mut s = valid.clone();
    s.state = SourceState::Recording;
    bad.push(s);
    let mut s = valid.clone();
    s.sources[0].state = SourceState::Finalizing;
    bad.push(s);
    let mut s = valid.clone();
    s.sources[0].saved_seconds = f64::NAN;
    bad.push(s);
    let mut s = valid.clone();
    s.sources[0].captured_seconds = -1.0;
    bad.push(s);
    let mut s = valid.clone();
    s.sources[0].track_id = Uuid::nil();
    bad.push(s);
    let mut s = valid.clone();
    s.sources.push(s.sources[0].clone());
    bad.push(s);
    let mut s = valid.clone();
    s.sources[0].warning = Some("x".repeat(301));
    bad.push(s);
    let mut s = valid.clone();
    s.sources[0].bytes = 9_007_199_254_740_992;
    bad.push(s);
    for s in bad {
        assert!(store.save_recording_completion(&room, &s).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    for (field, value) in [
        ("version", serde_json::json!(2)),
        ("participantId", serde_json::json!(Uuid::new_v4())),
        ("unexpected", serde_json::json!(true)),
    ] {
        let mut encoded: serde_json::Value = serde_json::from_slice(&before).unwrap();
        encoded[field] = value;
        let corrupt = serde_json::to_vec(&encoded).unwrap();
        fs::write(&path, &corrupt).unwrap();
        assert!(store.recording_completion(&room).is_err());
        assert!(store.save_recording_completion(&room, &status()).is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
    }
    fs::write(&path, vec![b' '; MAX_COMPLETION_BYTES as usize + 1]).unwrap();
    assert!(store.recording_completion(&room).is_err());
}
#[tokio::test]
async fn completion_io_reports_unreadable_history_without_replacing_it_or_holding_finished_leases()
{
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile");
    let locks = root.path().join("locks");
    let store = Arc::new(Store::open(&profile, &locks).unwrap());
    let room = room();
    store.save(&room).unwrap();
    store.save_recording_completion(&room, &status()).unwrap();
    let path = store.completion_path(&room).unwrap();
    fs::write(&path, b"{unreadable").unwrap();
    let before = fs::read(&path).unwrap();
    let identity = Arc::new(store.lease(&room).unwrap());
    let result = store
        .recording_completion_io(room.clone(), identity, None, None)
        .await;
    assert_eq!(result, Err(Error::RecordingCompletion));
    assert_eq!(fs::read(path).unwrap(), before);
    let other = Store::open(root.path().join("other"), &locks).unwrap();
    assert!(other.lease(&room).is_ok());
}
#[tokio::test]
async fn completion_file_owner_keeps_profile_identity_and_archive_through_cancelled_wait_and_real_join()
 {
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile");
    let locks = root.path().join("locks");
    let store = Arc::new(Store::open(&profile, &locks).unwrap());
    let room = room();
    store.save(&room).unwrap();
    let identity = Arc::new(store.lease(&room).unwrap());
    let archive_path = root.path().join("archive");
    let archive = Arc::new(Archive::open(&archive_path).unwrap());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let waiting = gate.clone();
    let (entered, started) = tokio::sync::oneshot::channel();
    let mut job = Owned::spawn_profile(store, (identity, archive), move |_, _| {
        let _ = entered.send(());
        let (lock, wake) = &*waiting;
        let mut released = lock.lock().unwrap();
        while !*released {
            released = wake.wait(released).unwrap();
        }
        Ok(())
    })
    .unwrap();
    // Release on any assertion panic before dropping the blocking owner.
    struct Release(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            let (lock, wake) = &*self.0;
            *lock.lock().unwrap() = true;
            wake.notify_all();
        }
    }
    let release = Release(gate);
    started.await.unwrap();
    job.cancel();
    assert!(
        tokio::time::timeout(Duration::from_millis(5), job.wait())
            .await
            .is_err()
    );
    assert_eq!(
        Store::open(&profile, &locks).err(),
        Some(Error::ProfileInUse)
    );
    let other = Store::open(root.path().join("other"), &locks).unwrap();
    assert_eq!(other.lease(&room).err(), Some(Error::IdentityInUse));
    assert!(matches!(
        Archive::open(&archive_path),
        Err(OriginalError::Busy)
    ));
    drop(release);
    job.wait().await.unwrap();
    job.wait().await.unwrap();
    assert!(Store::open(&profile, &locks).is_ok());
    assert!(other.lease(&room).is_ok());
    assert!(Archive::open(&archive_path).is_ok());
}
