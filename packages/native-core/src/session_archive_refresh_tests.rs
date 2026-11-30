use super::*;
use crate::{
    Lifecycle,
    original_completion_tests::{completion, one_second},
    original_tests::{audio, fixture},
    originals::{Archive, CompletionMetadata, SourceState},
    recording::{Factory, Recorder},
};
use std::{fs, sync::Mutex};
use tokio::{net::TcpListener, sync::oneshot};

#[derive(Clone, Copy)]
enum End {
    Disconnect,
    Suspend,
    Shutdown,
}

async fn wait(
    state: &mut watch::Receiver<Snapshot>,
    predicate: impl Fn(&Snapshot) -> bool,
) -> Snapshot {
    timeout(Duration::from_secs(4), async {
        loop {
            let value = state.borrow_and_update().clone();
            if predicate(&value) {
                return value;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .expect("archive refresh actor deadline")
}

async fn exercise(end: End, expected: CompletionMetadata) {
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let archive_root = root.path().join("archive");
    let archive = Archive::open(&archive_root).unwrap();
    let (old, old_track, old_segment, old_completion) = one_second(&archive);
    archive.finish(&old, &old_completion).unwrap();
    let old_wave =
        crate::original_tests::epoch(&archive_root, &old, &old_track).join(old_segment.file_name);
    let old_bytes = fs::read(&old_wave).unwrap();
    drop(archive);
    store.save_archive_choice(Some(&archive_root)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic late finalization".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    store.save(&room).unwrap();
    let room_file = root
        .path()
        .join("profile/rooms")
        .join(format!("{}.json", room.key()));
    let room_bytes = fs::read(&room_file).unwrap();
    let choice_file = root.path().join("profile/archive-choice.json");
    let choice_bytes = fs::read(&choice_file).unwrap();
    let competing = Store::open(root.path().join("other"), root.path().join("locks")).unwrap();
    let (ready, entered) = oneshot::channel();
    let (closing, closed) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let (mut recording, mut track) = fixture();
    recording.participant_id = room.credentials.participant_id;
    recording.room_id = Some(room.credentials.room_id);
    track.sample_rate = Some(1000);
    let recording_id = recording.recording_id;
    let participant_id = recording.participant_id;
    let pending = Arc::new(Mutex::new(Some((
        ready, closing, released, recording, track,
    ))));
    let factory: Factory = Arc::new(move |scope| {
        let (ready, closing, released, recording, track) = pending.lock().unwrap().take().unwrap();
        Recorder::spawn(scope, move |scope, mut io| async move {
            let archive = scope.archive.as_ref().unwrap();
            ready.send(()).unwrap();
            io.shutdown.wait_for(|s| *s).await.unwrap();
            closing.send(()).unwrap();
            released.await.unwrap();
            // A real source can publish its final segment/completion only here,
            // after room shutdown was requested and before its owner joins.
            let segment =
                audio(archive, &recording, &track, 0, 0, &[0.25, 0.5].repeat(1000)).unwrap();
            if expected != CompletionMetadata::Missing {
                let mut evidence = completion(&recording, &track, &[segment], 1000.0);
                if expected == CompletionMetadata::Partial {
                    evidence.sources[0].state = SourceState::Partial;
                    evidence.sources[0].error = Some("Synthetic interruption".into());
                    evidence.issues.push("Synthetic interruption".into());
                }
                archive.finish(&recording, &evidence).unwrap();
            }
            crate::original_session_tests::remember_recording(archive, &recording);
        })
    });
    let signal = Lifecycle::default();
    let (sender, commands) = mpsc::channel(4);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(run_inner(
        store.clone(),
        commands,
        updates,
        Some(signal.subscribe()),
        Some(factory),
        None,
    ));
    wait(&mut state, |s| s.archive.available && !s.busy).await;
    assert_eq!(state.borrow().archive.entries.len(), 1);
    sender
        .send(Command::Resume { key: room.key() })
        .await
        .unwrap();
    timeout(Duration::from_secs(4), entered)
        .await
        .unwrap()
        .unwrap();
    let socket = timeout(Duration::from_secs(4), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    match end {
        End::Disconnect => sender.send(Command::Disconnect).await.unwrap(),
        End::Suspend => signal.suspend(),
        End::Shutdown => sender.send(Command::Shutdown).await.unwrap(),
    }
    timeout(Duration::from_secs(4), closed)
        .await
        .unwrap()
        .unwrap();
    assert!(state.borrow().busy && state.borrow().session_open);
    assert_eq!(state.borrow().archive.entries.len(), 1);
    assert!(matches!(competing.lease(&room), Err(Error::IdentityInUse)));
    release.send(()).unwrap();
    let final_state = wait(&mut state, |s| !s.session_open && !s.busy).await;
    assert_eq!(
        final_state.archive.entries.len(),
        2,
        "late finalization must be discovered without an explicit refresh or archive reopen"
    );
    let fresh = final_state
        .archive
        .entries
        .iter()
        .find(|e| e.recording_id == recording_id && e.participant_id == participant_id)
        .unwrap();
    assert_eq!(fresh.completion, expected);
    assert!(fresh.recording.is_some() && fresh.issue.is_none());
    assert!(
        final_state
            .archive
            .entries
            .iter()
            .any(|e| e.recording_id == old.recording_id
                && e.completion == CompletionMetadata::SourcesSaved)
    );
    assert!(
        final_state
            .archive
            .sessions
            .iter()
            .any(|e| e.recording_id == recording_id && e.manifest.is_some())
    );
    assert_eq!(fs::read(&old_wave).unwrap(), old_bytes);
    assert_eq!(fs::read(&room_file).unwrap(), room_bytes);
    assert_eq!(fs::read(&choice_file).unwrap(), choice_bytes);
    assert!(competing.lease(&room).is_ok());
    if !matches!(end, End::Shutdown) {
        sender.send(Command::Shutdown).await.unwrap();
    }
    timeout(Duration::from_secs(4), actor)
        .await
        .unwrap()
        .unwrap();
    drop((socket, store));
    Archive::open(archive_root).unwrap();
}

#[tokio::test]
async fn room_catalog_refresh_after_disconnect_waits_for_final_writer_and_discovers_saved_take() {
    exercise(End::Disconnect, CompletionMetadata::SourcesSaved).await;
}

#[tokio::test]
async fn room_catalog_refresh_after_suspend_preserves_partial_completion() {
    exercise(End::Suspend, CompletionMetadata::Partial).await;
}

#[tokio::test]
async fn room_catalog_refresh_after_shutdown_discovers_committed_take_without_completion() {
    exercise(End::Shutdown, CompletionMetadata::Missing).await;
}
