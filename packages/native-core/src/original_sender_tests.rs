use crate::{
    original_completion_tests::one_second,
    original_sender::*,
    original_transfer::{Entry, ReceiveContext, Receiver, Reply},
    original_worker::Worker,
    originals::*,
};
use serde_json::{Value, json};
use std::{
    fs,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use uuid::Uuid;

#[path = "original_crash_tests.rs"]
mod crash_tests;

fn fixture(
    finish: bool,
) -> (
    tempfile::TempDir,
    Arc<Archive>,
    Recording,
    Completion,
    SendContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(directory.path()).unwrap());
    let (recording, _, _, completion) = one_second(&archive);
    if finish {
        archive.finish(&recording, &completion).unwrap();
    }
    let context = SendContext {
        room_id: recording.room_id.unwrap(),
        source_id: recording.participant_id,
        destination_id: Uuid::new_v4(),
    };
    (directory, archive, recording, completion, context)
}
fn begin(
    sender: &mut Sender,
    recording: &Recording,
    receiver: Option<&mut Receiver>,
) -> (Uuid, Vec<Entry>) {
    let Output::Started(Some(id)) = sender
        .work(Input::Start(recording.recording_id), |_| {})
        .unwrap()
    else {
        panic!("expected a fresh offer");
    };
    let mut files = Vec::new();
    let mut receiver = receiver;
    loop {
        let Output::Frame(Some(Frame::Control(text))) = sender.work(Input::Next, |_| {}).unwrap()
        else {
            panic!("header frame missing");
        };
        if let Some(receiver) = receiver.as_deref_mut() {
            receiver.control(&text).unwrap();
        }
        let value: Value = serde_json::from_str(&text).unwrap();
        if value["type"] == "page" {
            files.extend(serde_json::from_value::<Vec<Entry>>(value["files"].clone()).unwrap());
        }
        if value["type"] == "offer-end" {
            break;
        }
    }
    (id, files)
}
fn control(sender: &mut Sender, value: Value) -> Result<Output> {
    sender.work(Input::Control(value.to_string()), |_| {})
}
fn finish(sender: &mut Sender, receiver: &mut Receiver, final_ack: bool) -> Result<(usize, usize)> {
    let mut requested = 0;
    let mut reused = 0;
    loop {
        let reply = receiver.advance(|_| {})?.ok_or(OriginalError::Invalid)?;
        match reply {
            Reply::Get { .. } => {
                requested += 1;
                control(sender, serde_json::to_value(reply).unwrap())?;
                loop {
                    match sender.work(Input::Next, |_| {})? {
                        Output::Frame(Some(Frame::Marker(text))) => {
                            if let Some(reply) = receiver.file_marker(&text, |_| {})? {
                                control(sender, serde_json::to_value(reply).unwrap())?;
                                break;
                            }
                        }
                        Output::Frame(Some(Frame::Bytes(bytes))) => {
                            assert!(!bytes.is_empty() && bytes.len() <= 16_384);
                            receiver.bytes(&bytes)?;
                        }
                        _ => return Err(OriginalError::Invalid),
                    }
                }
            }
            Reply::Stored { .. } => {
                reused += 1;
                control(sender, serde_json::to_value(reply).unwrap())?;
            }
            Reply::Complete { .. } => {
                if final_ack {
                    assert!(matches!(
                        control(sender, serde_json::to_value(reply).unwrap())?,
                        Output::Completed(_)
                    ));
                }
                return Ok((requested, reused));
            }
        }
    }
}
fn destination(context: SendContext) -> (tempfile::TempDir, Arc<Archive>, Receiver) {
    let dir = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(dir.path()).unwrap());
    let receiver = Receiver::new(
        archive.clone(),
        ReceiveContext {
            room_id: context.room_id,
            source_id: context.source_id,
            destination_id: context.destination_id,
        },
    )
    .unwrap();
    (dir, archive, receiver)
}

#[test]
fn source_streams_to_a_real_receiver_and_its_durable_receipt_is_target_and_inventory_specific() {
    let (_dir, archive, recording, _, context) = fixture(true);
    let mut sender = Sender::new(archive.clone(), context).unwrap();
    let (_destination, target, mut receiver) = destination(context);
    let (_, files) = begin(&mut sender, &recording, Some(&mut receiver));
    assert_eq!(
        finish(&mut sender, &mut receiver, true).unwrap(),
        (files.len(), 0)
    );
    assert!(
        target
            .scan(recording.recording_id, recording.participant_id)
            .unwrap()
            .complete
    );
    assert!(
        archive
            .scan(recording.recording_id, recording.participant_id)
            .unwrap()
            .complete,
        "sending never deletes original segments"
    );
    let mut restarted = Sender::new(archive.clone(), context).unwrap();
    assert!(matches!(
        restarted
            .work(Input::Start(recording.recording_id), |_| {})
            .unwrap(),
        Output::Started(None)
    ));
    let mut another = Sender::new(
        archive,
        SendContext {
            destination_id: Uuid::new_v4(),
            ..context
        },
    )
    .unwrap();
    assert!(matches!(
        another
            .work(Input::Start(recording.recording_id), |_| {})
            .unwrap(),
        Output::Started(Some(_))
    ));
}
#[test]
fn missing_final_ack_reoffers_and_reuses_every_verified_destination_file() {
    let (_dir, archive, recording, _, context) = fixture(true);
    let mut sender = Sender::new(archive.clone(), context).unwrap();
    let (_destination, _target, mut receiver) = destination(context);
    let (_, files) = begin(&mut sender, &recording, Some(&mut receiver));
    finish(&mut sender, &mut receiver, false).unwrap();
    drop(sender);
    let mut restarted = Sender::new(archive, context).unwrap();
    begin(&mut restarted, &recording, Some(&mut receiver));
    assert_eq!(
        finish(&mut restarted, &mut receiver, true).unwrap(),
        (0, files.len())
    );
}
#[test]
fn ordered_hash_receipts_are_required_and_late_transfer_ids_cannot_cancel_current_work() {
    for bad in 0..5 {
        let (_dir, archive, recording, _, context) = fixture(true);
        let mut sender = Sender::new(archive.clone(), context).unwrap();
        let (id, files) = begin(&mut sender, &recording, None);
        assert!(matches!(
            control(&mut sender, json!({"type":"complete","id":Uuid::new_v4()})).unwrap(),
            Output::Idle
        ));
        let invalid = match bad {
            0 => json!({"type":"get","id":id,"index":1}),
            1 => json!({"type":"stored","id":id,"index":0,"hash":"0".repeat(64)}),
            2 => json!({"type":"stored","id":id,"index":1,"hash":files[1].hash}),
            3 => json!({"type":"complete","id":id}),
            _ => {
                control(&mut sender, json!({"type":"get","id":id,"index":0})).unwrap();
                json!({"type":"stored","id":id,"index":0,"hash":files[0].hash})
            }
        };
        assert_eq!(
            control(&mut sender, invalid).err(),
            Some(OriginalError::Invalid)
        );
        let mut restarted = Sender::new(archive, context).unwrap();
        assert!(matches!(
            restarted
                .work(Input::Start(recording.recording_id), |_| {})
                .unwrap(),
            Output::Started(Some(_))
        ));
    }
}
#[test]
fn source_changes_after_offer_are_not_sent_under_the_old_hash() {
    let (dir, archive, recording, _, context) = fixture(true);
    let mut sender = Sender::new(archive.clone(), context).unwrap();
    let (id, _) = begin(&mut sender, &recording, None);
    let path = dir
        .path()
        .join("local")
        .join(recording.recording_id.to_string())
        .join(recording.participant_id.to_string())
        .join("recording.json");
    let changed = b"{\"changed\":true}";
    fs::write(&path, changed).unwrap();
    assert_eq!(
        control(&mut sender, json!({"type":"get","id":id,"index":0})).err(),
        Some(OriginalError::Checksum)
    );
    assert_eq!(fs::read(path).unwrap(), changed);
}

#[test]
fn a_source_changed_during_streaming_never_emits_the_file_end_marker() {
    use std::io::{Seek, SeekFrom, Write};
    let (dir, archive, recording, _, context) = fixture(true);
    let mut sender = Sender::new(archive, context).unwrap();
    let (id, files) = begin(&mut sender, &recording, None);
    let index = files
        .iter()
        .position(|file| file.path.ends_with(".wav"))
        .unwrap();
    for (index, file) in files.iter().enumerate().take(index) {
        control(
            &mut sender,
            json!({"type":"stored","id":id,"index":index,"hash":file.hash}),
        )
        .unwrap();
    }
    control(&mut sender, json!({"type":"get","id":id,"index":index})).unwrap();
    assert!(matches!(
        sender.work(Input::Next, |_| {}).unwrap(),
        Output::Frame(Some(Frame::Marker(_)))
    ));
    assert!(matches!(
        sender.work(Input::Next, |_| {}).unwrap(),
        Output::Frame(Some(Frame::Bytes(_)))
    ));
    let path = dir
        .path()
        .join("local")
        .join(recording.recording_id.to_string())
        .join(recording.participant_id.to_string())
        .join(&files[index].path);
    let mut file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.seek(SeekFrom::Start(20_000)).unwrap();
    file.write_all(&[0x19, 0x38, 0x67, 0x42]).unwrap();
    file.sync_all().unwrap();
    drop(file);
    loop {
        match sender.work(Input::Next, |_| {}) {
            Ok(Output::Frame(Some(Frame::Bytes(_)))) => {}
            Err(OriginalError::Checksum) => break,
            _ => panic!("changed source emitted a final marker or wrong result"),
        }
    }
}
#[test]
fn partial_source_is_retained_and_a_later_completion_needs_a_new_receipt() {
    let (_dir, archive, recording, completion, context) = fixture(false);
    let mut sender = Sender::new(archive.clone(), context).unwrap();
    let (_destination, _target, mut receiver) = destination(context);
    begin(&mut sender, &recording, Some(&mut receiver));
    finish(&mut sender, &mut receiver, true).unwrap();
    assert!(
        !archive
            .scan(recording.recording_id, recording.participant_id)
            .unwrap()
            .complete
    );
    archive.finish(&recording, &completion).unwrap();
    assert!(matches!(
        sender
            .work(Input::Start(recording.recording_id), |_| {})
            .unwrap(),
        Output::Started(Some(_))
    ));
}
#[test]
fn receipt_publication_failure_or_corruption_never_reports_source_done() {
    for corrupt in [false, true] {
        let (dir, archive, recording, _, context) = fixture(true);
        let mut sender = Sender::new(archive.clone(), context).unwrap();
        let (id, files) = begin(&mut sender, &recording, None);
        for (index, file) in files.iter().enumerate() {
            control(
                &mut sender,
                json!({"type":"stored","id":id,"index":index,"hash":file.hash}),
            )
            .unwrap();
        }
        let base = dir
            .path()
            .join("local")
            .join(recording.recording_id.to_string())
            .join(recording.participant_id.to_string());
        if !corrupt {
            fs::write(base.join("metadata"), b"blocker").unwrap();
        }
        let result = sender.work(
            Input::Control(json!({"type":"complete","id":id}).to_string()),
            |stage| {
                if corrupt && stage == SendStage::ReceiptPublished {
                    let receipt = fs::read_dir(base.join("metadata/transfers"))
                        .unwrap()
                        .next()
                        .unwrap()
                        .unwrap()
                        .path();
                    fs::write(receipt, b"{}").unwrap();
                }
            },
        );
        assert!(result.is_err());
        assert!(
            archive
                .scan(recording.recording_id, recording.participant_id)
                .unwrap()
                .complete
        );
        if !corrupt {
            assert_eq!(fs::read(base.join("metadata")).unwrap(), b"blocker");
        }
    }
}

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
#[tokio::test]
async fn cancelled_source_reads_keep_the_real_worker_and_source_lock_until_join() {
    let (_dir, archive, recording, _, context) = fixture(true);
    let reached = Arc::new(tokio::sync::Notify::new());
    let held = Arc::new((Mutex::new(false), Condvar::new()));
    let _unblock = Unblock(held.clone());
    let (signal, gate) = (reached.clone(), held.clone());
    let mut worker = Worker::start_sender_with_progress(archive.clone(), context, move |stage| {
        if stage == SendStage::SourceVerified {
            signal.notify_one();
            let (lock, cond) = &*gate;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = cond.wait(released).unwrap();
            }
        }
    })
    .unwrap();
    let handle = worker.handle();
    let id = recording.recording_id;
    let read = tokio::spawn(async move { handle.send_request(Input::Start(id)).await });
    tokio::time::timeout(Duration::from_secs(3), reached.notified())
        .await
        .unwrap();
    read.abort();
    assert!(matches!(read.await,Err(error) if error.is_cancelled()));
    assert!(
        tokio::time::timeout(Duration::from_millis(25), worker.close())
            .await
            .is_err()
    );
    assert!(matches!(
        archive.recording_lease(recording.recording_id, recording.participant_id, true),
        Err(OriginalError::Busy)
    ));
    let (lock, cond) = &*held;
    *lock.lock().unwrap() = true;
    cond.notify_all();
    tokio::time::timeout(Duration::from_secs(3), worker.close())
        .await
        .unwrap()
        .unwrap();
    assert!(
        archive
            .recording_lease(recording.recording_id, recording.participant_id, true)
            .is_ok()
    );
}
