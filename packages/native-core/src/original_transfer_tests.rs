use crate::{
    original_completion_tests::one_second, original_tests::epoch, original_transfer::*,
    originals::*,
};
use sha2::{Digest, Sha256};
use std::{fs, sync::Arc};
use uuid::Uuid;
pub(crate) fn source() -> (Recording, Vec<(Entry, Vec<u8>)>) {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, t, s, c) = one_second(&archive);
    archive.finish(&r, &c).unwrap();
    let base = epoch(dir.path(), &r, &t)
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let prefix = format!("tracks/{}/{}/", t.track_id, t.epoch_id);
    let paths = vec![
        "recording.json".into(),
        format!("tracks/{}/track.json", t.track_id),
        format!("{prefix}epoch.json"),
        format!("clocks/{}.json", t.clock.id),
        format!("{prefix}{}", s.file_name),
        format!("{prefix}{}", s.file_name.replace(".wav", ".segment.json")),
        "completion.json".into(),
    ];
    let files = paths
        .into_iter()
        .map(|path: String| {
            let bytes = fs::read(base.join(&path)).unwrap();
            let entry = Entry {
                path,
                bytes: bytes.len() as u64,
                hash: format!("{:x}", Sha256::digest(&bytes)),
            };
            (entry, bytes)
        })
        .collect();
    (r, files)
}
pub(crate) fn context(r: &Recording) -> ReceiveContext {
    ReceiveContext {
        room_id: r.room_id.unwrap(),
        source_id: r.participant_id,
        destination_id: Uuid::new_v4(),
    }
}
fn offer(
    receiver: &mut Receiver,
    r: &Recording,
    files: &[(Entry, Vec<u8>)],
    complete: bool,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    receiver.control(&serde_json::json!({"type":"offer","id":id,"recording":r,"count":files.len(),"total":files.iter().map(|f|f.0.bytes).sum::<u64>(),"complete":complete}).to_string())?;
    for page in files.chunks(8) {
        receiver.control(&serde_json::json!({"type":"page","id":id,"files":page.iter().map(|f|&f.0).collect::<Vec<_>>()} ).to_string())?;
    }
    receiver.control(&serde_json::json!({"type":"offer-end","id":id}).to_string())?;
    Ok(id)
}
fn put(receiver: &mut Receiver, id: Uuid, index: usize, bytes: &[u8]) -> Result<Reply> {
    receiver.file_marker(
        &serde_json::json!({"type":"begin","id":id,"index":index}).to_string(),
        |_| {},
    )?;
    for chunk in bytes.chunks(16384) {
        receiver.bytes(chunk)?;
    }
    receiver
        .file_marker(
            &serde_json::json!({"type":"end","id":id,"index":index}).to_string(),
            |_| {},
        )?
        .ok_or(OriginalError::Invalid)
}
fn receive_all(receiver: &mut Receiver, files: &[(Entry, Vec<u8>)]) -> Result<(usize, usize)> {
    let mut received = 0;
    let mut skipped = 0;
    loop {
        match receiver.advance(|_| {})?.ok_or(OriginalError::Invalid)? {
            Reply::Get { id, index } => {
                assert!(matches!(
                    put(receiver, id, index, &files[index].1)?,
                    Reply::Stored { .. }
                ));
                received += 1;
            }
            Reply::Stored { .. } => skipped += 1,
            Reply::Complete { .. } => return Ok((received, skipped)),
        }
    }
}
#[test]
fn received_originals_get_byte_exact_receipts_and_a_fresh_complete_inventory() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let ctx = context(&r);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    assert_eq!(receive_all(&mut receiver, &files).unwrap(), (7, 0));
    assert!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
    drop(receiver);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    assert_eq!(receive_all(&mut receiver, &files).unwrap(), (0, 7));
    let receipts = dir
        .path()
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("metadata/received");
    assert_eq!(fs::read_dir(receipts).unwrap().count(), 1);
}
#[test]
fn reoffer_after_an_interrupted_file_reuses_only_read_back_files() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let ctx = context(&r);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    let id = offer(&mut receiver, &r, &files, true).unwrap();
    for index in 0..4 {
        assert!(matches!(
            receiver.advance(|_| {}).unwrap(),
            Some(Reply::Get { .. })
        ));
        put(&mut receiver, id, index, &files[index].1).unwrap();
    }
    receiver.advance(|_| {}).unwrap();
    receiver
        .file_marker(
            &serde_json::json!({"type":"begin","id":id,"index":4}).to_string(),
            |_| {},
        )
        .unwrap();
    receiver.bytes(&files[4].1[..1024]).unwrap();
    drop(receiver);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    assert_eq!(receive_all(&mut receiver, &files).unwrap(), (3, 4));
    assert!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
}
#[test]
fn a_changed_existing_original_is_never_overwritten_or_acknowledged() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let ctx = context(&r);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    receive_all(&mut receiver, &files).unwrap();
    drop(receiver);
    let path = dir
        .path()
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join(&files[4].0.path);
    let mut changed = fs::read(&path).unwrap();
    changed[56] ^= 1;
    fs::write(&path, &changed).unwrap();
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    for _ in 0..4 {
        assert!(matches!(
            receiver.advance(|_| {}).unwrap(),
            Some(Reply::Stored { .. })
        ));
    }
    assert_eq!(
        receiver.advance(|_| {}).err(),
        Some(OriginalError::Conflict)
    );
    assert_eq!(fs::read(path).unwrap(), changed);
}
#[test]
fn malformed_payloads_and_incomplete_files_do_not_get_stored() {
    for corrupt in [false, true] {
        let (r, files) = source();
        let dir = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(dir.path()).unwrap());
        let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
        let id = offer(&mut receiver, &r, &files, true).unwrap();
        receiver.advance(|_| {}).unwrap();
        let mut changed = files[0].1.clone();
        if corrupt {
            changed[0] ^= 1;
        } else {
            changed.pop();
        }
        assert_eq!(
            put(&mut receiver, id, 0, &changed).err(),
            Some(OriginalError::Checksum)
        );
        let base = dir
            .path()
            .join("local")
            .join(r.recording_id.to_string())
            .join(r.participant_id.to_string());
        assert!(!base.join("recording.json").exists());
        assert!(
            fs::read_dir(base).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".part"))
        );
    }
}
#[test]
fn invalid_room_source_paths_inventory_pages_and_markers_are_rejected() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let mut ctx = context(&r);
    ctx.source_id = Uuid::new_v4();
    assert_eq!(
        offer(
            &mut Receiver::new(archive.clone(), ctx).unwrap(),
            &r,
            &files,
            true
        )
        .err(),
        Some(OriginalError::Invalid)
    );
    for path in [
        "../outside",
        "recording.json/extra",
        "tracks/nope/track.json",
        "metadata/transfers/x.json",
        "clocks/../../recording.json",
    ] {
        let mut changed = files.clone();
        changed[0].0.path = path.into();
        let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
        assert!(offer(&mut receiver, &r, &changed, true).is_err());
    }
    let mut duplicate = files.clone();
    duplicate.push(files[0].clone());
    let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
    assert!(offer(&mut receiver, &r, &duplicate, true).is_err());
    let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    assert!(receiver.bytes(&[1]).is_err());
    assert!(receiver.advance(|_| {}).unwrap().is_none());
    let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
    let id = offer(&mut receiver, &r, &files, true).unwrap();
    receiver.advance(|_| {}).unwrap();
    assert!(
        receiver
            .file_marker(
                &serde_json::json!({"type":"begin","id":id,"index":1}).to_string(),
                |_| {}
            )
            .is_err()
    );
    assert!(receiver.advance(|_| {}).unwrap().is_none());
    let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
    let id = offer(&mut receiver, &r, &files, true).unwrap();
    receiver.advance(|_| {}).unwrap();
    receiver
        .file_marker(
            &serde_json::json!({"type":"begin","id":id,"index":0}).to_string(),
            |_| {},
        )
        .unwrap();
    assert!(receiver.bytes(&vec![0; 16385]).is_err());
    assert!(
        receiver
            .file_marker(
                &serde_json::json!({"type":"begin","id":id,"index":0}).to_string(),
                |_| {}
            )
            .is_err()
    );
    receiver.cancel();
}
#[test]
fn only_one_receiver_can_hold_a_participant_until_cancel_or_completion() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let ctx = context(&r);
    let mut first = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut first, &r, &files, true).unwrap();
    let mut other = Receiver::new(archive.clone(), ctx).unwrap();
    assert_eq!(
        offer(&mut other, &r, &files, true).err(),
        Some(OriginalError::Busy)
    );
    first.cancel();
    let mut other = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut other, &r, &files, true).unwrap();
    receive_all(&mut other, &files).unwrap();
}
#[test]
fn partial_auxiliary_evidence_gets_byte_ack_but_no_complete_recording_claim() {
    for complete in [false, true] {
        let (r, mut files) = source();
        let path = format!("events/{}.json", Uuid::new_v4());
        files.push((
            Entry {
                path,
                bytes: 0,
                hash: format!("{:x}", Sha256::digest([])),
            },
            vec![],
        ));
        let dir = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(dir.path()).unwrap());
        let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
        offer(&mut receiver, &r, &files, complete).unwrap();
        let result = receive_all(&mut receiver, &files);
        if complete {
            assert_eq!(result.err(), Some(OriginalError::Invalid));
        } else {
            assert_eq!(result.unwrap(), (8, 0));
        }
        assert!(
            !archive
                .scan(r.recording_id, r.participant_id)
                .unwrap()
                .complete
        );
    }
}
#[test]
fn a_real_inventory_receipt_write_failure_cannot_emit_complete() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let ctx = context(&r);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    let id = offer(&mut receiver, &r, &files, true).unwrap();
    for (index, (_, bytes)) in files.iter().enumerate() {
        assert!(matches!(
            receiver.advance(|_| {}).unwrap(),
            Some(Reply::Get { .. })
        ));
        put(&mut receiver, id, index, bytes).unwrap();
    }
    let path = dir
        .path()
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("metadata");
    fs::write(&path, b"synthetic obstruction").unwrap();
    assert_eq!(receiver.advance(|_| {}).err(), Some(OriginalError::Storage));
    receiver.cancel();
    fs::remove_file(path).unwrap();
    drop(receiver);
    let mut receiver = Receiver::new(archive.clone(), ctx).unwrap();
    offer(&mut receiver, &r, &files, true).unwrap();
    assert_eq!(receive_all(&mut receiver, &files).unwrap(), (0, 7));
}
#[test]
fn a_file_changed_after_publication_cannot_emit_stored() {
    let (r, files) = source();
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let mut receiver = Receiver::new(archive.clone(), context(&r)).unwrap();
    let id = offer(&mut receiver, &r, &files, true).unwrap();
    receiver.advance(|_| {}).unwrap();
    receiver
        .file_marker(
            &serde_json::json!({"type":"begin","id":id,"index":0}).to_string(),
            |_| {},
        )
        .unwrap();
    receiver.bytes(&files[0].1).unwrap();
    let path = dir
        .path()
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("recording.json");
    assert_eq!(
        receiver
            .file_marker(
                &serde_json::json!({"type":"end","id":id,"index":0}).to_string(),
                |stage| {
                    if stage == ReceiveStage::FilePublished {
                        fs::write(&path, b"synthetic changed file").unwrap();
                    }
                }
            )
            .err(),
        Some(OriginalError::Checksum)
    );
    assert!(receiver.advance(|_| {}).unwrap().is_none());
    assert_eq!(fs::read(path).unwrap(), b"synthetic changed file");
}
