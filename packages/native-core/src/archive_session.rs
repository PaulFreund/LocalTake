//! Room admission and owned file work for one current RTC link. No media
//! readiness follows from archive readiness. All disk work ends before return.
use crate::{
    Store,
    original_transfer::{ReceiveContext, Reply},
    original_worker::{Input, Worker},
    originals::{
        Archive, OriginalEntry, OriginalError as Error, Recording, Result, SessionEntry,
        WebArchiveCatalog,
    },
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{future::Future, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;
use webrtc::data_channel::DataChannel;

pub(crate) const UNAVAILABLE: &str =
    "Originalempfang für diese Verbindung nicht freigegeben. Originale beim Absender behalten.";

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveState {
    pub directory: String,
    pub available: bool,
    pub error: String,
    // Discovery is metadata only; this list never claims fresh verification.
    pub entries: Vec<OriginalEntry>,
    pub sessions: Vec<SessionEntry>,
    pub web_archives: WebArchiveCatalog,
}

/// Reopen only an existing explicitly selected directory. In particular, a
/// missing remembered volume must not create an empty replacement directory.
pub(crate) async fn open(
    directory: PathBuf,
) -> Result<(
    Arc<Archive>,
    Vec<OriginalEntry>,
    Vec<SessionEntry>,
    WebArchiveCatalog,
)> {
    tokio::task::spawn_blocking(move || {
        if !directory.is_absolute() {
            return Err(Error::Invalid);
        }
        crate::originals::ordinary(&directory, true)?;
        let archive = Arc::new(Archive::open(directory)?);
        archive.check_writable()?;
        let entries = archive.catalog()?;
        let sessions = archive.sessions()?;
        let web_archives = archive.web_archives();
        Ok((archive, entries, sessions, web_archives))
    })
    .await
    .map_err(|_| Error::Storage)?
}

pub(crate) async fn remember(store: Arc<Store>, directory: Option<PathBuf>) -> Result<()> {
    tokio::task::spawn_blocking(move || store.save_archive_choice(directory.as_deref()))
        .await
        .map_err(|_| Error::Storage)?
        .map_err(|_| Error::Storage)
}

/// Read bounded metadata only, with one real file owner retaining the selected
/// archive/profile until its join. No media scan, hash verification or repair.
pub(crate) async fn refresh(
    archive: Arc<Archive>,
    store: Arc<Store>,
) -> Result<(Vec<OriginalEntry>, Vec<SessionEntry>, WebArchiveCatalog)> {
    let mut read = crate::file_job::Owned::spawn(archive, store, |archive, _| {
        Ok((
            archive.catalog()?,
            archive.sessions()?,
            archive.web_archives(),
        ))
    })?;
    read.wait().await
}

#[derive(Clone, Copy)]
pub(crate) struct Access {
    pub generation: Uuid,
    pub allowed: bool,
    pub sending: bool,
}
impl Access {
    pub(crate) fn new(allowed: bool) -> Self {
        Self {
            generation: Uuid::new_v4(),
            allowed,
            sending: false,
        }
    }
    pub(crate) fn sender(allowed: bool) -> Self {
        Self {
            sending: true,
            ..Self::new(allowed)
        }
    }
}
pub(crate) struct Incoming {
    pub generation: Uuid,
    pub control: Option<Arc<dyn DataChannel>>,
    pub files: Option<Arc<dyn DataChannel>>,
    pub input: Option<Input>,
}
#[derive(Default)]
pub(crate) struct Channels {
    pub control: Option<Arc<dyn DataChannel>>,
    pub files: Option<Arc<dyn DataChannel>>,
}
impl Channels {
    pub(crate) fn observe(&mut self, message: &Incoming) {
        if let Some(channel) = &message.control {
            self.control = Some(channel.clone());
        }
        if let Some(channel) = &message.files {
            self.files = Some(channel.clone());
        }
    }
}
pub(crate) enum Event {
    Status(String),
    Received(OriginalEntry),
    Unavailable,
    /// Bytes of the current recording's files through the channel and their
    /// offered total (Paul 01.12.: visible progress). Display only; never a
    /// confirmation.
    Progress(u64, u64),
    /// The receiver confirmed the current recording (receipt stored).
    Done,
}
/// Throttled byte progress of one offered recording: at most one event per
/// percent, so the room state is not republished for every file chunk.
pub(crate) struct Progress {
    done: u64,
    total: u64,
    shown: u64,
}
impl Progress {
    pub(crate) fn start(total: u64) -> (Self, Event) {
        (
            Self {
                done: 0,
                total,
                shown: 0,
            },
            Event::Progress(0, total),
        )
    }
    pub(crate) fn add(&mut self, bytes: u64) -> Option<Event> {
        self.done = self.done.saturating_add(bytes).min(self.total);
        let step = (self.total / 100).max(1);
        let due = self.done == self.total || self.done >= self.shown.saturating_add(step);
        (self.done > self.shown && due).then(|| {
            self.shown = self.done;
            Event::Progress(self.done, self.total)
        })
    }
}
/// The offered total of an `offer` control message, if it is one.
pub(crate) fn offered_total(text: &str) -> Option<u64> {
    let value: Value = serde_json::from_str(text).ok()?;
    (value["type"] == "offer").then(|| value["total"].as_u64())?
}
struct Active {
    id: Uuid,
    recording: Recording,
}

pub(crate) fn live(
    access: &watch::Receiver<Access>,
    stop: &watch::Receiver<bool>,
    generation: Uuid,
) -> bool {
    let current = *access.borrow();
    !*stop.borrow() && current.allowed && current.generation == generation
}

/// Dropping a pending request closes its result port. The I/O owner then
/// suppresses that result and remains owned until close() joins the real work.
pub(crate) async fn while_live<T>(
    access: &mut watch::Receiver<Access>,
    stop: &mut watch::Receiver<bool>,
    generation: Uuid,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    if !live(access, stop, generation) {
        return Err(Error::Cancelled);
    }
    let result = tokio::select! {
        biased;
        _ = stop.wait_for(|v| *v) => Err(Error::Cancelled),
        _ = access.changed() => Err(Error::Cancelled),
        _ = tokio::time::sleep(Duration::from_secs(30)) => Err(Error::Cancelled),
        result = work => result,
    };
    if live(access, stop, generation) {
        result
    } else {
        Err(Error::Cancelled)
    }
}

/// Peer silence has a deadline; bounded local hashing may legitimately take
/// longer. Cancellation still closes the awaiter, and the owner must join I/O.
pub(crate) async fn during_io<T>(
    access: &mut watch::Receiver<Access>,
    stop: &mut watch::Receiver<bool>,
    generation: Uuid,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    if !live(access, stop, generation) {
        return Err(Error::Cancelled);
    }
    let result = tokio::select! {
        biased;
        _ = stop.wait_for(|v| *v) => Err(Error::Cancelled),
        _ = access.changed() => Err(Error::Cancelled),
        result = work => result,
    };
    if live(access, stop, generation) {
        result
    } else {
        Err(Error::Cancelled)
    }
}

pub(crate) async fn send(
    control: &Arc<dyn DataChannel>,
    value: &impl Serialize,
    access: &mut watch::Receiver<Access>,
    stop: &mut watch::Receiver<bool>,
    generation: Uuid,
) -> Result<()> {
    let text = serde_json::to_string(value).map_err(|_| Error::Invalid)?;
    while_live(access, stop, generation, async {
        control.send_text(&text).await.map_err(|_| Error::Cancelled)
    })
    .await
}

pub(crate) async fn receive(
    archive: Option<Arc<Archive>>,
    context: ReceiveContext,
    mut access: watch::Receiver<Access>,
    mut stop: watch::Receiver<bool>,
    mut incoming: mpsc::Receiver<Incoming>,
    emit: &(dyn Fn(Uuid, Event) + Send + Sync),
) {
    let mut channels = Channels::default();
    loop {
        let current = *access.borrow_and_update();
        if *stop.borrow() {
            return;
        }
        if !current.allowed || archive.is_none() {
            let message = tokio::select! {
                biased;
                _ = stop.wait_for(|v| *v) => return,
                changed = access.changed() => { if changed.is_err() { return; } continue; },
                message = incoming.recv() => { let Some(message) = message else { return; }; message },
            };
            channels.observe(&message);
            if message.generation != current.generation {
                continue;
            }
            if let (Some(control), Some(Input::Control(text))) = (message.control, message.input) {
                if let Ok(value) = serde_json::from_str::<Value>(&text) {
                    if value["type"] == "offer" {
                        if let Some(id) = value["id"].as_str().and_then(|s| Uuid::parse_str(s).ok())
                        {
                            let text =
                                json!({"type":"cancel","id":id,"reason":UNAVAILABLE}).to_string();
                            // Refusal never acknowledges bytes. Still cancel the send
                            // when this link or admission generation is retired.
                            tokio::select! {
                                biased;
                                _ = stop.wait_for(|v| *v) => return,
                                _ = access.changed() => {},
                                _ = tokio::time::timeout(Duration::from_secs(5), control.send_text(&text)) => {},
                            }
                        }
                    }
                }
            }
            continue;
        }
        let mut worker = None;
        let mut active = None;
        if current.sending {
            crate::archive_send_session::run(
                archive.as_ref().unwrap().clone(),
                context,
                current.generation,
                &mut access,
                &mut stop,
                &mut incoming,
                &mut channels,
                emit,
            )
            .await;
            if incoming.is_closed() {
                return;
            }
            if !live(&access, &stop, current.generation) {
                continue;
            }
            loop {
                tokio::select! {
                    biased;
                    _ = async { let _ = stop.wait_for(|v| *v).await; } => return,
                    _ = access.changed() => break,
                    message = incoming.recv() => {
                        let Some(message) = message else { return; }; channels.observe(&message);
                        if let (Some(control),Some(Input::Control(text))) = (&channels.control,message.input) {
                            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                                if value["type"] == "offer" {
                                    if let Some(id) = value["id"].as_str().and_then(|s| Uuid::parse_str(s).ok()) {
                                        let _ = send(control,&json!({"type":"cancel","id":id,"reason":UNAVAILABLE}),&mut access,&mut stop,current.generation).await;
                                    }
                                }
                            }
                        }
                    },
                }
            }
            continue;
        }
        let result = receive_enabled(
            archive.as_ref().unwrap(),
            context,
            current.generation,
            &mut worker,
            &mut active,
            &mut channels,
            &mut access,
            &mut stop,
            &mut incoming,
            emit,
        )
        .await;
        if let Err(error) = result {
            emit(current.generation, Event::Status(error.to_string()));
            if error == Error::Storage {
                emit(current.generation, Event::Unavailable);
            }
            if let (Some(active), Some(control)) = (&active, &channels.control) {
                let _ = send(
                    control,
                    &json!({"type":"cancel","id":active.id,"reason":error.to_string()}),
                    &mut access,
                    &mut stop,
                    current.generation,
                )
                .await;
            }
        }
        if let Some(mut worker) = worker {
            // Never abort this owner. Both the room and archive leases outlive
            // its real I/O thread, including a cancelled/expired wire awaiter.
            if worker.close().await.is_err() {
                emit(current.generation, Event::Unavailable);
                emit(
                    current.generation,
                    Event::Status(
                        "Datei-Worker unerwartet beendet. Übernahme nicht bestätigt.".into(),
                    ),
                );
                return;
            }
        }
        if incoming.is_closed() {
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn receive_enabled(
    archive: &Arc<Archive>,
    context: ReceiveContext,
    generation: Uuid,
    worker: &mut Option<Worker>,
    active: &mut Option<Active>,
    channels: &mut Channels,
    access: &mut watch::Receiver<Access>,
    stop: &mut watch::Receiver<bool>,
    incoming: &mut mpsc::Receiver<Incoming>,
    emit: &(dyn Fn(Uuid, Event) + Send + Sync),
) -> Result<()> {
    let mut advance = false;
    let mut receiving = false;
    let mut progress: Option<Progress> = None;
    loop {
        let message = if advance {
            match incoming.try_recv() {
                Ok(message) => Some(message),
                Err(mpsc::error::TryRecvError::Empty) => None,
                Err(_) => return Ok(()),
            }
        } else {
            Some(if active.is_some() {
                while_live(access, stop, generation, async {
                    incoming.recv().await.ok_or(Error::Cancelled)
                })
                .await?
            } else {
                if !live(access, stop, generation) {
                    return Err(Error::Cancelled);
                }
                tokio::select! {
                    biased;
                    _ = stop.wait_for(|v| *v) => return Err(Error::Cancelled),
                    _ = access.changed() => return Err(Error::Cancelled),
                    message = incoming.recv() => message.ok_or(Error::Cancelled)?,
                }
            })
        };
        let mut offered = None;
        let mut ended = false;
        let mut cancelled = false;
        let input = if let Some(message) = message {
            channels.observe(&message);
            if message.generation != generation {
                continue;
            }
            let Some(input) = message.input else {
                continue;
            };
            if let Input::Control(text) = &input {
                let value: Value = serde_json::from_str(text).map_err(|_| Error::Invalid)?;
                let kind = value["type"].as_str().ok_or(Error::Invalid)?;
                if kind == "offer" {
                    let id = value["id"]
                        .as_str()
                        .and_then(|s| Uuid::parse_str(s).ok())
                        .ok_or(Error::Invalid)?;
                    let recording: Recording = serde_json::from_value(value["recording"].clone())
                        .map_err(|_| Error::Invalid)?;
                    // Keep the transfer id for an explicit refusal even if
                    // storage/protocol validation of this offer then fails.
                    if active.is_none() {
                        *active = Some(Active {
                            id,
                            recording: recording.clone(),
                        });
                    }
                    offered = Some(recording);
                    if worker.is_none() {
                        *worker = Some(Worker::start(archive.clone(), context)?);
                    }
                    if let Some(total) = value["total"].as_u64() {
                        let (started, event) = Progress::start(total);
                        progress = Some(started);
                        emit(generation, event);
                    }
                } else if active.is_none() {
                    continue;
                }
                ended = kind == "offer-end";
                cancelled = kind == "cancel";
            } else if active.is_none() {
                continue;
            }
            input
        } else {
            Input::Advance
        };
        let Some(owner) = worker.as_ref() else {
            continue;
        };
        let received = match &input {
            Input::Bytes(bytes) => bytes.len() as u64,
            _ => 0,
        };
        let reply = during_io(access, stop, generation, owner.request(input)).await?;
        if received > 0 {
            if let Some(event) = progress.as_mut().and_then(|p| p.add(received)) {
                emit(generation, event);
            }
        }
        if offered.is_some() {
            receiving = false;
            emit(
                generation,
                Event::Status("Dateiinventar wird geprüft …".into()),
            );
        }
        if ended {
            advance = true;
        }
        if cancelled {
            *active = None;
            advance = false;
            emit(
                generation,
                Event::Status("Übernahme abgebrochen. Gesicherte Dateien bleiben erhalten.".into()),
            );
        }
        if let Some(reply) = reply {
            let channel = channels.control.as_ref().ok_or(Error::Invalid)?;
            send(channel, &reply, access, stop, generation).await?;
            advance = reply.needs_advance();
            match reply {
                Reply::Get { .. } if !receiving => {
                    receiving = true;
                    emit(
                        generation,
                        Event::Status("Originaldateien werden empfangen …".into()),
                    );
                }
                Reply::Complete { .. } => {
                    if let Some(active) = active.take() {
                        emit(
                            generation,
                            Event::Received(OriginalEntry {
                                recording_id: active.recording.recording_id,
                                participant_id: active.recording.participant_id,
                                recording: Some(active.recording),
                                issue: None,
                                // Receipt admission is separate from the catalog's
                                // bounded stop-report read on explicit refresh.
                                completion: crate::originals::CompletionMetadata::Unchecked,
                                markers: Vec::new(),
                            }),
                        );
                    }
                    emit(
                        generation,
                        Event::Status("Dateibestand geprüft und bestätigt.".into()),
                    );
                    progress = None;
                    emit(generation, Event::Done);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::original_transfer::{Entry, ReceiveStage};
    use crate::original_transfer_tests::{context, source};
    use crate::{Credentials, Endpoint, RoomState, SavedRoom};
    use std::sync::{Condvar, Mutex};

    #[test]
    fn transfer_progress_is_throttled_to_percent_steps_and_reaches_the_offered_total() {
        assert_eq!(
            offered_total(&json!({"type":"offer","id":Uuid::new_v4(),"total":1000}).to_string()),
            Some(1000)
        );
        assert_eq!(
            offered_total(&json!({"type":"get","total":5}).to_string()),
            None
        );
        let (mut p, first) = Progress::start(1000);
        assert!(matches!(first, Event::Progress(0, 1000)));
        assert!(p.add(5).is_none());
        assert!(matches!(p.add(5), Some(Event::Progress(10, 1000))));
        let mut shown = 0;
        for _ in 0..150 {
            if p.add(5).is_some() {
                shown += 1;
            }
        }
        assert_eq!(shown, 75);
        assert!(matches!(p.add(5000), Some(Event::Progress(1000, 1000))));
        assert!(p.add(5).is_none());
    }

    #[test]
    fn archive_admission_requires_the_current_host_destination_and_idle_sources() {
        let own = Uuid::new_v4();
        let source = Uuid::new_v4();
        let mut room: RoomState = serde_json::from_value(json!({
            "roomId":Uuid::new_v4(),"archiveDestinationId":own,"peers":[
                {"id":own,"name":"Host","role":"host","connected":true,"connectionId":Uuid::new_v4(),"ready":false},
                {"id":source,"name":"Guest","role":"guest","connected":true,"connectionId":Uuid::new_v4(),"ready":false}
            ]
        })).unwrap();
        let credentials = Credentials {
            room_id: room.room_id,
            participant_id: own,
            token: "synthetic".into(),
            invite_token: None,
        };
        assert!(room.validate(&credentials).is_ok());
        assert!(room.archive_source(own, source));
        assert!(!room.archive_source(source, own));
        for phase in ["preparing", "recording", "stopping"] {
            room.take = Some(crate::RoomTake {
                phase: phase.into(),
                id: Uuid::new_v4(),
                command_id: Uuid::new_v4(),
                created_at: "2026-11-03T12:00:00Z".into(),
                participants: vec![own, source],
                ready: vec![],
                excluded: Default::default(),
                start_at: None,
                stop_at: None,
                markers: Vec::new(),
            });
            assert!(!room.archive_host(own));
        }
        for phase in ["done", "cancelled"] {
            room.take = Some(crate::RoomTake {
                phase: phase.into(),
                id: Uuid::new_v4(),
                command_id: Uuid::new_v4(),
                created_at: "2026-11-03T12:00:00Z".into(),
                participants: vec![own, source],
                ready: vec![],
                excluded: Default::default(),
                start_at: None,
                stop_at: None,
                markers: Vec::new(),
            });
            assert!(room.archive_source(own, source));
        }
        room.take = None;
        for state in ["recording", "finalizing", "unknown"] {
            room.peers[1].recording = Some(crate::RecordingState {
                recording_id: None,
                state: state.into(),
            });
            assert!(!room.archive_source(own, source));
        }
        room.peers[1].recording = None;
        room.peers[1].connection_id = None;
        assert!(!room.archive_source(own, source));
        room.peers[1].connection_id = Some(Uuid::new_v4());
        room.peers[1].connected = false;
        assert!(!room.archive_source(own, source));
        room.peers[1].connected = true;
        room.archive_destination_id = None;
        assert!(!room.archive_host(own));
        room.archive_destination_id = Some(source);
        assert!(room.validate(&credentials).is_err());
        assert!(!room.archive_host(own));
        room.archive_destination_id = Some(own);
        room.peers.remove(0);
        // Missing host and remembered destination are legitimate coordinator
        // states. Neither permits a guest to take over receiving authority.
        let guest_credentials = Credentials {
            participant_id: source,
            ..credentials
        };
        assert!(room.validate(&guest_credentials).is_ok());
        assert!(!room.archive_host(own));
        assert!(!room.archive_host(source));
    }

    struct Unblock(Arc<(Mutex<bool>, Condvar)>);
    #[test]
    fn source_admission_requires_a_current_writable_host_and_idle_take() {
        let own = Uuid::new_v4();
        let host = Uuid::new_v4();
        let mut room: RoomState=serde_json::from_value(json!({"roomId":Uuid::new_v4(),"archiveDestinationId":host,"peers":[
            {"id":own,"name":"Guest","role":"guest","connected":true,"connectionId":Uuid::new_v4(),"ready":false},
            {"id":host,"name":"Host","role":"host","connected":true,"connectionId":Uuid::new_v4(),"ready":false}
        ]})).unwrap();
        assert!(!room.archive_target(own, host));
        room.peers[1].archive_ready = true;
        assert!(room.archive_target(own, host));
        assert!(
            !room.archive_source(own, host),
            "source capability does not authorize inbound originals"
        );
        for phase in ["preparing", "recording", "stopping"] {
            room.take = Some(crate::RoomTake {
                phase: phase.into(),
                id: Uuid::new_v4(),
                command_id: Uuid::new_v4(),
                created_at: "2026-11-03T12:00:00Z".into(),
                participants: vec![own, host],
                ready: vec![],
                excluded: Default::default(),
                start_at: None,
                stop_at: None,
                markers: Vec::new(),
            });
            assert!(!room.archive_target(own, host));
        }
        room.take = None;
        room.peers[0].recording = Some(crate::RecordingState {
            recording_id: None,
            state: "finalizing".into(),
        });
        assert!(!room.archive_target(own, host));
        room.peers[0].recording = None;
        room.peers[1].connection_id = None;
        assert!(!room.archive_target(own, host));
        room.peers[1].connection_id = Some(Uuid::new_v4());
        room.peers[1].connected = false;
        assert!(!room.archive_target(own, host));
        room.peers[1].connected = true;
        assert!(!room.archive_target(own, Uuid::new_v4()));
        room.archive_destination_id = Some(own);
        assert!(!room.archive_target(own, host));
    }
    impl Drop for Unblock {
        fn drop(&mut self) {
            let (lock, cond) = &*self.0;
            if let Ok(mut released) = lock.lock() {
                *released = true;
                cond.notify_all();
            }
        }
    }
    async fn prepare(worker: &Worker, recording: &Recording, files: &[(Entry, Vec<u8>)]) -> Uuid {
        let id = Uuid::new_v4();
        for text in [
            json!({"type":"offer","id":id,"recording":recording,"count":files.len(),"total":files.iter().map(|f|f.0.bytes).sum::<u64>(),"complete":true}),
            json!({"type":"page","id":id,"files":files.iter().map(|f|&f.0).collect::<Vec<_>>()}),
            json!({"type":"offer-end","id":id}),
        ] {
            worker
                .request(Input::Control(text.to_string()))
                .await
                .unwrap();
        }
        assert!(matches!(
            worker.request(Input::Advance).await.unwrap(),
            Some(Reply::Get { index: 0, .. })
        ));
        worker
            .request(Input::Marker(
                json!({"type":"begin","id":id,"index":0}).to_string(),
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
    async fn revoking_admission_suppresses_a_real_commit_result_and_holds_the_room_identity_until_join()
     {
        let (recording, files) = source();
        let directory = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(directory.path().join("originals")).unwrap());
        let reached = Arc::new(tokio::sync::Notify::new());
        let cancelled = Arc::new(tokio::sync::Notify::new());
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let _unblock = Unblock(gate.clone());
        let (signal, held) = (reached.clone(), gate.clone());
        let mut worker =
            Worker::start_with_progress(archive.clone(), context(&recording), move |stage| {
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
        let id = prepare(&worker, &recording, &files).await;
        let locks = directory.path().join("locks");
        let owner = Store::open(directory.path().join("owner"), &locks).unwrap();
        let other = Store::open(directory.path().join("other"), &locks).unwrap();
        let room = SavedRoom {
            version: 1,
            endpoint: Endpoint::parse("http://localhost:3123").unwrap(),
            name: "Synthetic".into(),
            credentials: Credentials {
                room_id: recording.room_id.unwrap(),
                participant_id: Uuid::new_v4(),
                token: "synthetic".into(),
                invite_token: None,
            },
        };
        let lease = owner.lease(&room).unwrap();
        let admission = Access::new(true);
        let (update, mut access) = watch::channel(admission);
        let (_stop, mut stopped) = watch::channel(false);
        let ended = cancelled.clone();
        let parent = tokio::spawn(async move {
            let _lease = lease;
            let result = while_live(
                &mut access,
                &mut stopped,
                admission.generation,
                worker.request(Input::Marker(
                    json!({"type":"end","id":id,"index":0}).to_string(),
                )),
            )
            .await;
            assert!(matches!(result, Err(Error::Cancelled)));
            ended.notify_one();
            worker.close().await.unwrap();
        });
        tokio::time::timeout(Duration::from_secs(3), reached.notified())
            .await
            .unwrap();
        update.send_replace(Access::new(false));
        tokio::time::timeout(Duration::from_secs(3), cancelled.notified())
            .await
            .unwrap();
        assert!(!parent.is_finished());
        assert!(matches!(
            other.lease(&room),
            Err(crate::Error::IdentityInUse)
        ));
        assert!(matches!(
            archive.recording_lease(recording.recording_id, recording.participant_id, true),
            Err(Error::Busy)
        ));
        assert!(matches!(
            Archive::open(directory.path().join("originals")),
            Err(Error::Busy)
        ));
        let (lock, cond) = &*gate;
        *lock.lock().unwrap() = true;
        cond.notify_all();
        tokio::time::timeout(Duration::from_secs(3), parent)
            .await
            .unwrap()
            .unwrap();
        assert!(other.lease(&room).is_ok());
        assert!(
            archive
                .recording_lease(recording.recording_id, recording.participant_id, true)
                .is_ok()
        );
        assert!(
            !directory
                .path()
                .join("originals/local")
                .join(recording.recording_id.to_string())
                .join(recording.participant_id.to_string())
                .join("metadata/received")
                .exists()
        );
    }
    #[tokio::test]
    async fn an_old_admission_cannot_even_start_a_new_file_operation_after_reenable() {
        let old = Access::new(true);
        let (_, mut access) = watch::channel(Access::new(true));
        let (_stop, mut stopped) = watch::channel(false);
        let result = while_live::<()>(&mut access, &mut stopped, old.generation, async {
            panic!("retired file operation was polled")
        })
        .await;
        assert_eq!(result, Err(Error::Cancelled));
    }

    #[tokio::test]
    async fn owned_io_can_exceed_the_thirty_second_peer_silence_deadline() {
        let admission = Access::new(true);
        let (_update, mut access) = watch::channel(admission);
        let (_stop, mut stop) = watch::channel(false);
        let result = during_io(&mut access, &mut stop, admission.generation, async {
            tokio::time::sleep(Duration::from_secs(31)).await;
            Ok(())
        })
        .await;
        assert_eq!(result, Ok(()));
    }
}
