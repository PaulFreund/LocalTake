use crate::{
    ClockState, Credentials, Endpoint, Error, Invitation, Peer, Quality, RoomEntry, SavedRoom,
    SessionClock, Store, protocol::ServerMessage, text,
};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::{
    net::TcpStream,
    sync::{mpsc, watch},
    time::{Instant, MissedTickBehavior, sleep, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig},
};
use uuid::Uuid;
#[cfg(all(test, feature = "rtc", feature = "originals"))]
#[path = "session_archive_refresh_tests.rs"]
mod archive_refresh_tests;
#[cfg(test)]
#[path = "session_diagnostics_tests.rs"]
mod diagnostics_tests;
#[cfg(test)]
#[path = "session_dialog_tests.rs"]
mod dialog_tests;
#[cfg(test)]
#[path = "session_lifecycle_tests.rs"]
mod lifecycle_tests;
#[cfg(test)]
#[path = "session_quality_tests.rs"]
mod quality_tests;
#[cfg(test)]
#[path = "session_record_control_tests.rs"]
mod record_control_tests;

pub const MEDIA_UNAVAILABLE: &str =
    "Native Medienadapter noch nicht bereit. Keine Aufnahme möglich.";
/// Clock probes 150 ms apart after the first five while still unsynchronized
/// (at most ~5 s; the coordinator admits 300 messages per 10 s).
const PROBE_EXTRA: u8 = 35;
/// Diagnostics sample and report period (host view, Paul 04.12.).
const DIAG_INTERVAL: Duration = Duration::from_secs(2);

pub enum Command {
    Create {
        server: String,
        name: String,
        room_name: String,
    },
    Join {
        link: String,
        name: String,
    },
    Resume {
        key: String,
    },
    Disconnect,
    Reconnect,
    /// Explicit user room-open intent based on the latest rendered interruption.
    /// Only Create/Join/Resume/Reconnect are permitted inside this envelope.
    ConfirmLifecycle {
        generation: u64,
        command: Box<Command>,
    },
    Shutdown,
    Chat(String),
    Quality(Quality),
    RecordPrepare {
        command_id: Uuid,
    },
    RecordStop {
        command_id: Uuid,
        recording_id: Uuid,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    RecordResume {
        recording_id: Uuid,
    },
    /// Mark the running take now (Paul 04.12.): kind 'A', 'B' or 'C' and the
    /// participant's own name for it. Ignored outside a recording take.
    Marker {
        kind: char,
        name: String,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    Archive {
        directory: Option<std::path::PathBuf>,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    SyncArchive,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    RefreshArchive,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    RepairOriginals {
        recording_id: Uuid,
        participant_id: Uuid,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    Export {
        kind: crate::ExportKind,
        recording_id: Uuid,
        participant_id: Uuid,
        destination: std::path::PathBuf,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    ExportSession {
        recording_id: Uuid,
        destination: std::path::PathBuf,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    CheckWebArchive {
        path: [String; 2],
        catalog_file: String,
        recording_id: Uuid,
        participant_id: Uuid,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    CheckWebArchiveOriginals {
        recording_id: Uuid,
        participant_id: Uuid,
        destination: std::path::PathBuf,
        path: [String; 2],
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    CancelExport,
}

#[derive(Clone, Serialize)]
pub struct ChatLine {
    pub id: Uuid,
    pub from: Uuid,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// The room owner remains open through signaling retries and until all
    /// transports and recorders have actually joined. Saved access is separate.
    pub session_open: bool,
    pub connected: bool,
    pub busy: bool,
    pub status: String,
    pub lifecycle: crate::LifecycleState,
    pub error: String,
    pub catalog_warning: String,
    pub saved_rooms: Vec<RoomEntry>,
    pub active: Option<RoomEntry>,
    pub participant_id: Option<Uuid>,
    pub server_epoch: Option<String>,
    pub clock: ClockState,
    pub participants: Vec<Peer>,
    pub room_name: String,
    pub quality: Option<Quality>,
    /// Latest validated room take, independent of this process's recorder.
    pub room_take: Option<crate::RecorderTake>,
    /// Last confirmed take this host can stop while signaling reconnects.
    #[serde(skip)]
    pub last_stoppable_take: Option<Uuid>,
    pub group_stop_pending: bool,
    pub chat: VecDeque<ChatLine>,
    pub links: Vec<LinkState>,
    /// This participant's own live report (sampled every 2 s in a room).
    pub diagnostics: crate::diagnostics::Diagnostics,
    /// Reports of the other participants; hosts receive them only.
    pub peer_diagnostics: Vec<crate::diagnostics::PeerDiagnostics>,
    #[cfg(feature = "rtc")]
    pub live_camera: crate::live::CameraState,
    #[cfg(feature = "rtc")]
    pub live_screen: crate::live::ScreenState,
    #[cfg(feature = "rtc")]
    pub live_audio: crate::live_audio::AudioState,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub archive: crate::archive_session::ArchiveState,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub export: crate::ExportState,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub web_archive_check: crate::WebArchiveCheckState,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub web_original_check: crate::WebOriginalCheckState,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub original_repair: crate::OriginalRepairState,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub recorder: crate::recording::RecorderSnapshot,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub resumable_take: Option<Uuid>,
    // Capability URL belongs in the user's invite field, never diagnostics.
    #[serde(skip_serializing)]
    pub invite_link: String,
}

impl Snapshot {
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub fn resume_recording_id(&self) -> Option<Uuid> {
        self.resumable_take.filter(|id| {
            self.session_open
                && self.connected
                && !self.busy
                && !self.lifecycle.suspended
                && !self.lifecycle.dialog
                && !self.lifecycle.reopen_required
                && self.archive.available
                && self.clock.synchronized
                && self.recorder.source_ready
                && matches!(
                    self.recorder.phase,
                    crate::recording::Phase::Idle | crate::recording::Phase::Finished
                )
                && self
                    .room_take
                    .as_ref()
                    .is_some_and(|take| take.id == *id && take.phase == "recording")
        })
    }
    /// Only the connected host may stop the current shared preparation/capture.
    /// A failed, absent or retired local recorder does not finish other peers.
    pub fn stop_recording_id(&self) -> Option<Uuid> {
        if !self.session_open
            || !self.connected
            || self.busy
            || self.lifecycle.suspended
            || self.lifecycle.dialog
            || self.lifecycle.reopen_required
            || !self.participants.iter().any(|peer| {
                Some(peer.id) == self.participant_id && peer.role == "host" && peer.connected
            })
        {
            return None;
        }
        self.room_take
            .as_ref()
            .filter(|take| matches!(take.phase.as_str(), "preparing" | "recording"))
            .map(|take| take.id)
    }
    fn shared_stop_target(&self) -> Option<Uuid> {
        if self.group_stop_pending {
            return None;
        }
        self.stop_recording_id().or_else(|| {
            (!self.connected)
                .then_some(self.last_stoppable_take)
                .flatten()
        })
    }
    pub fn record_stop_target(&self) -> Option<Uuid> {
        if !self.session_open
            || self.lifecycle.suspended
            || self.lifecycle.dialog
            || self.lifecycle.reopen_required
        {
            return None;
        }
        #[cfg(all(feature = "rtc", feature = "originals"))]
        if matches!(self.recorder.phase, crate::recording::Phase::Recording) {
            return self.shared_stop_target().or(self.recorder.recording_id);
        }
        self.shared_stop_target()
    }
    fn observe_room_take(&mut self, take: Option<crate::RecorderTake>) {
        self.room_take = take;
        self.last_stoppable_take = self.stop_recording_id();
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkState {
    pub peer_id: Uuid,
    pub connection_id: Uuid,
    pub link_id: Option<Uuid>,
    pub state: String,
    pub control_open: bool,
    pub files_open: bool,
    #[cfg(feature = "rtc")]
    pub camera_error: String,
    #[cfg(feature = "rtc")]
    pub screen_error: String,
    #[cfg(feature = "rtc")]
    pub audio_error: String,
    #[cfg(feature = "originals")]
    pub archive_status: String,
    /// Bytes of the current recording through the channel and their total
    /// (display only; the confirmation is `archive_done`).
    #[cfg(feature = "originals")]
    pub archive_progress: Option<(u64, u64)>,
    /// The receiver confirmed the current recording.
    #[cfg(feature = "originals")]
    pub archive_done: bool,
}

impl Command {
    pub fn chat(value: &str) -> Result<Self, Error> {
        Ok(Self::Chat(text(value, 2000, false)?))
    }
}

enum Start {
    Create {
        endpoint: Endpoint,
        name: String,
        room_name: String,
    },
    Join {
        invitation: Invitation,
        name: String,
    },
    Resume(String),
}
enum Control {
    Chat(String),
    Quality(Quality),
    RecordPrepare(Uuid),
    RecordStop(RecordStop),
    #[cfg(all(feature = "rtc", feature = "originals"))]
    StopLocal(Uuid, std::time::Instant),
    #[cfg(all(feature = "rtc", feature = "originals"))]
    RecordResume(Uuid),
    Marker {
        recording_id: Uuid,
        kind: char,
        name: String,
        pressed: std::time::Instant,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    SyncArchive,
}
struct RecordStop {
    command_id: Uuid,
    recording_id: Uuid,
    epoch: String,
    local_cutoff: Option<std::time::Instant>,
}
impl RecordStop {
    fn matches(&self, take: Option<&crate::RecorderTake>) -> bool {
        take.is_some_and(|take| {
            take.id == self.recording_id && matches!(take.phase.as_str(), "preparing" | "recording")
        })
    }

    fn message(&self) -> Value {
        json!({"type":"record.stop","commandId":self.command_id,"recordingId":self.recording_id})
    }
}
struct Running {
    task: tokio::task::JoinHandle<()>,
    control: mpsc::Sender<Control>,
    stop: watch::Sender<bool>,
}
#[cfg(all(feature = "rtc", feature = "originals"))]
struct RetiredRecording {
    room_key: String,
    participant: Uuid,
    status: crate::recording::TakeStatus,
}
#[cfg(all(feature = "rtc", feature = "originals"))]
impl RetiredRecording {
    fn from_snapshot(snapshot: &Snapshot) -> Option<Self> {
        use crate::{originals::SourceState, recording::Phase};
        let status = snapshot.recorder.status.as_ref()?;
        if snapshot.recorder.phase != Phase::Finished
            || snapshot.recorder.recording_id != Some(status.recording_id)
            || !matches!(
                status.state,
                SourceState::Saved | SourceState::Partial | SourceState::Failed
            )
        {
            return None;
        }
        Some(Self {
            room_key: snapshot.active.as_ref()?.key.clone(),
            participant: snapshot.participant_id?,
            status: status.clone(),
        })
    }
    fn for_room(self, room: &SavedRoom) -> Option<crate::recording::TakeStatus> {
        (self.room_key == room.key() && self.participant == room.credentials.participant_id)
            .then_some(self.status)
    }
}
impl Running {
    fn request_stop(&self, state: &watch::Sender<Snapshot>) {
        self.stop.send_replace(true);
        state.send_modify(|s| {
            s.connected = false;
            s.room_take = None;
            s.last_stoppable_take = None;
            s.group_stop_pending = false;
            s.clock.synchronized = false;
            s.busy = true;
            s.status = "Trennung läuft. Laufende Dateiarbeit wird abgewartet …".into();
            for peer in &mut s.participants {
                peer.connected = false;
            }
        });
    }
    async fn stop(self, state: &watch::Sender<Snapshot>) {
        self.request_stop(state);
        let _ = self.task.await;
    }
}

async fn close_for_interruption(
    running: &mut Option<Running>,
    state: &watch::Sender<Snapshot>,
    #[cfg(all(feature = "rtc", feature = "originals"))] export: &mut Option<crate::file_job::Job>,
) {
    if let Some(room) = &running {
        room.request_stop(state);
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    if let Some(job) = &export {
        job.cancel(state);
    }
    let close_room = async {
        // Retain the handle in its owner if this await is cancelled.
        if let Some(room) = running.as_mut() {
            let _ = (&mut room.task).await;
        }
        running.take();
    };
    #[cfg(all(feature = "rtc", feature = "originals"))]
    {
        let close_file = async {
            match export.as_mut() {
                Some(job) => Some(job.wait().await),
                None => None,
            }
        };
        let (_, file) = tokio::join!(close_room, close_file);
        if let Some(result) = file {
            result.publish(state);
        }
        export.take();
    }
    #[cfg(not(all(feature = "rtc", feature = "originals")))]
    close_room.await;
}

/// One actor owns a session at a time. Request and await retirement before
/// starting another; its identity lease outlives all socket/RTC cleanup.
pub async fn run(
    store: Arc<Store>,
    commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
) {
    run_inner(
        store,
        commands,
        state,
        None,
        #[cfg(all(feature = "rtc", feature = "originals"))]
        None,
        #[cfg(feature = "rtc")]
        None,
    )
    .await;
}

/// Explicit source adapter injection. The normal client uses `run`, with no
/// source and negative media readiness. Live capture is independent of the
/// optional archive; original preparation still requires a selected archive.
#[cfg(all(feature = "rtc", feature = "originals"))]
pub async fn run_with_recorder(
    store: Arc<Store>,
    commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
    factory: crate::recording::Factory,
) {
    run_inner(store, commands, state, None, Some(factory), None).await;
}
/// Playback is independent of capture consent and the optional original archive.
#[cfg(all(feature = "rtc", feature = "originals"))]
pub async fn run_with_media(
    store: Arc<Store>,
    commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
    recorder: crate::recording::Factory,
    playback: crate::playback::Factory,
) {
    run_inner(store, commands, state, None, Some(recorder), Some(playback)).await;
}
/// The platform owner retains the signal until this actor and its real joins end.
#[cfg(all(feature = "rtc", feature = "originals"))]
pub async fn run_with_lifecycle(
    store: Arc<Store>,
    commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
    recorder: crate::recording::Factory,
    playback: Option<crate::playback::Factory>,
    lifecycle: crate::Lifecycle,
) {
    run_inner(
        store,
        commands,
        state,
        Some(lifecycle.subscribe()),
        Some(recorder),
        playback,
    )
    .await;
}
async fn run_inner(
    store: Arc<Store>,
    mut commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
    mut lifecycle: Option<watch::Receiver<crate::lifecycle::Event>>,
    #[cfg(all(feature = "rtc", feature = "originals"))] factory: Option<crate::recording::Factory>,
    #[cfg(feature = "rtc")] playback: Option<crate::playback::Factory>,
) {
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let mut archive = {
        let choice = {
            let store = store.clone();
            tokio::task::spawn_blocking(move || store.archive_choice()).await
        };
        match choice {
            Ok(Ok(Some(directory))) => {
                state.send_modify(|s| {
                    s.busy = true;
                    s.archive.directory = directory.to_string_lossy().into_owned();
                });
                match crate::archive_session::open(directory).await {
                    Ok((archive, entries, sessions, web_archives)) => {
                        state.send_modify(|s| {
                            s.archive.available = true;
                            s.archive.entries = entries;
                            s.archive.sessions = sessions;
                            s.archive.web_archives = web_archives;
                        });
                        Some(archive)
                    }
                    Err(error) => {
                        state.send_modify(|s| s.archive.error = error.to_string());
                        None
                    }
                }
            }
            Ok(Ok(None)) => None,
            _ => {
                state.send_modify(|s| s.archive.error = "Gespeicherte Ordnerwahl nicht lesbar. Ordner erneut wählen; Dateien bleiben erhalten.".into());
                None
            }
        }
    };
    state.send_modify(|s| {
        s.busy = false;
        s.status = "Raum erstellen oder gespeicherten Raum öffnen.".into();
        match store.list() {
            Ok(catalog) => {
                s.saved_rooms = catalog.rooms;
                s.catalog_warning = catalog_warning(catalog.unreadable);
            }
            Err(e) => s.error = e.to_string(),
        }
    });
    let mut running: Option<Running> = None;
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let mut export: Option<crate::file_job::Job> = None;
    let mut observed = crate::lifecycle::Event::default();
    enum Input {
        Command(Option<Command>),
        Lifecycle(crate::lifecycle::Event),
        #[cfg(all(feature = "rtc", feature = "originals"))]
        File(crate::file_job::Outcome),
    }
    loop {
        #[cfg(all(feature = "rtc", feature = "originals"))]
        let input = tokio::select! {
            biased;
            event = crate::lifecycle::next(&mut lifecycle,observed) => Input::Lifecycle(event),
            command = commands.recv() => Input::Command(command),
            result = async {
                match export.as_mut() {
                    Some(job) => job.wait().await,
                    None => std::future::pending().await,
                }
            } => Input::File(result)
        };
        #[cfg(not(all(feature = "rtc", feature = "originals")))]
        let input = tokio::select! {
            biased;
            event = crate::lifecycle::next(&mut lifecycle,observed) => Input::Lifecycle(event),
            command = commands.recv() => Input::Command(command),
        };
        let command = match input {
            Input::Command(command) => command,
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Input::File(result) => {
                result.publish(&state);
                export.take();
                continue;
            }
            Input::Lifecycle(event) => {
                let interrupted = event.generation != observed.generation;
                observed = event;
                state.send_modify(|s| {
                    s.lifecycle.generation = event.generation;
                    s.lifecycle.suspended = event.suspended;
                    s.lifecycle.dialog = event.dialog;
                    s.lifecycle.reopen_required |= interrupted;
                    // Only a room that was actually open is reported as closed;
                    // an idle lobby still confirms its next opening silently.
                    s.lifecycle.room_closed |= interrupted && s.session_open;
                    if interrupted {
                        s.busy = true;
                    }
                });
                if interrupted {
                    // Signal every owner before waiting for either real join.
                    close_for_interruption(
                        &mut running,
                        &state,
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        &mut export,
                    )
                    .await;
                    state.send_modify(|s| {
                        s.session_open = false;
                        s.connected = false;
                        s.busy = false;
                        s.status =
                            "Durch Systemunterbrechung getrennt. Raumzugang bleibt gespeichert."
                                .into();
                    });
                }
                continue;
            }
        };
        let Some(command) = command else {
            break;
        };
        let (command, confirmation) = match command {
            Command::ConfirmLifecycle {
                generation,
                command,
            } => match *command {
                command @ (Command::Create { .. }
                | Command::Join { .. }
                | Command::Resume { .. }
                | Command::Reconnect) => (command, Some(generation)),
                _ => {
                    state.send_modify(|s| {
                        s.error = "Ungültige Bestätigung nach Systemunterbrechung.".into()
                    });
                    continue;
                }
            },
            command => (command, None),
        };
        let admission = crate::lifecycle::current(&lifecycle);
        let opens_room = matches!(
            command,
            Command::Create { .. }
                | Command::Join { .. }
                | Command::Resume { .. }
                | Command::Reconnect
        );
        let requires_confirmation =
            state.borrow().lifecycle.reopen_required || admission.generation != observed.generation;
        let system_control = matches!(command, Command::Shutdown | Command::Disconnect);
        #[cfg(all(feature = "rtc", feature = "originals"))]
        let system_control = system_control || matches!(command, Command::CancelExport);
        if !system_control
            && (admission.suspended
                || admission.dialog
                || (opens_room
                    && requires_confirmation
                    && confirmation != Some(admission.generation))
                || (opens_room && confirmation.is_some_and(|c| c != admission.generation)))
        {
            state.send_modify(|s| s.error = if admission.dialog {
                "Systemauswahl geöffnet. Neue Aktionen erst nach der Rückkehr.".into()
            } else {
                "Systemunterbrechung: Rückkehr und tatsächlichen Abschluss abwarten, dann den Raum bewusst erneut öffnen.".into()
            });
            continue;
        }
        #[cfg(all(feature = "rtc", feature = "originals"))]
        if export.is_some() && !matches!(command, Command::Shutdown | Command::CancelExport) {
            state.send_modify(|s| {
                s.error = "Die laufende Dateiarbeit abwarten oder abbrechen.".into()
            });
            continue;
        }
        let start = match command {
            Command::Create {
                server,
                name,
                room_name,
            } => Endpoint::parse(&server).and_then(|endpoint| {
                Ok(Start::Create {
                    endpoint,
                    name: text(&name, 60, false)?,
                    room_name: text(&room_name, 60, true)?,
                })
            }),
            Command::Join { link, name } => Invitation::parse(&link).and_then(|invitation| {
                Ok(Start::Join {
                    invitation,
                    name: text(&name, 60, false)?,
                })
            }),
            Command::Resume { key } => Ok(Start::Resume(key)),
            Command::Reconnect => state
                .borrow()
                .active
                .as_ref()
                .map(|r| Start::Resume(r.key.clone()))
                .ok_or(Error::MissingRoom),
            Command::Shutdown => break,
            Command::ConfirmLifecycle { .. } => unreachable!("validated above"),
            Command::Disconnect => {
                if let Some(old) = running.take() {
                    old.stop(&state).await;
                }
                state.send_modify(|s| {
                    s.session_open = false;
                    s.connected = false;
                    s.busy = false;
                    s.status = "Getrennt. Raumzugang bleibt gespeichert.".into();
                    for p in &mut s.participants {
                        p.connected = false;
                    }
                });
                continue;
            }
            Command::Chat(value) => {
                let result = text(&value, 2000, false)
                    .and_then(|v| send_control(&running, &state, Control::Chat(v)));
                if let Err(e) = result {
                    state.send_modify(|s| s.error = e.to_string());
                }
                continue;
            }
            Command::Quality(value) => {
                if let Err(e) = send_control(&running, &state, Control::Quality(value)) {
                    state.send_modify(|s| s.error = e.to_string());
                }
                continue;
            }
            Command::RecordPrepare { command_id } => {
                if let Err(e) = record_control(
                    &running,
                    &state,
                    command_id,
                    Control::RecordPrepare(command_id),
                ) {
                    state.send_modify(|s| s.error = e.to_string());
                }
                continue;
            }
            Command::RecordStop {
                command_id,
                recording_id,
            } => {
                let result = if command_id.is_nil() || recording_id.is_nil() {
                    Err(Error::Input)
                } else {
                    let request = {
                        let s = state.borrow();
                        if s.record_stop_target() != Some(recording_id) {
                            Err(Error::NoActiveTake)
                        } else if s.shared_stop_target() == Some(recording_id) {
                            let local_cutoff = (!s.connected).then(std::time::Instant::now);
                            s.server_epoch
                                .clone()
                                .map(|epoch| {
                                    Control::RecordStop(RecordStop {
                                        command_id,
                                        recording_id,
                                        epoch,
                                        local_cutoff,
                                    })
                                })
                                .ok_or(Error::Network)
                        } else {
                            #[cfg(all(feature = "rtc", feature = "originals"))]
                            {
                                Ok(Control::StopLocal(recording_id, std::time::Instant::now()))
                            }
                            #[cfg(not(all(feature = "rtc", feature = "originals")))]
                            {
                                Err(Error::NoActiveTake)
                            }
                        }
                    };
                    request.and_then(|request| {
                        let group_pending = matches!(&request, Control::RecordStop(_));
                        let running = running.as_ref().ok_or(Error::Network)?;
                        state.send_modify(|s| {
                            s.error.clear();
                            if group_pending {
                                s.group_stop_pending = true;
                            }
                        });
                        if running.control.try_send(request).is_err() {
                            if group_pending {
                                state.send_modify(|s| s.group_stop_pending = false);
                            }
                            return Err(Error::Network);
                        }
                        Ok(())
                    })
                };
                if let Err(e) = result {
                    state.send_modify(|s| s.error = e.to_string());
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::RecordResume { recording_id } => {
                let result = if state.borrow().resume_recording_id() == Some(recording_id) {
                    send_control(&running, &state, Control::RecordResume(recording_id))
                } else {
                    Err(Error::NoActiveTake)
                };
                if let Err(error) = result {
                    state.send_modify(|s| s.error = error.to_string());
                }
                continue;
            }
            Command::Marker { kind, name } => {
                let pressed = std::time::Instant::now();
                let recording = state.borrow().room_take.as_ref().filter(|t| t.phase == "recording").map(|t| t.id);
                let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
                if let (Some(recording_id), true) = (recording, matches!(kind, 'A' | 'B' | 'C')) {
                    let _ = send_control(&running, &state, Control::Marker { recording_id, kind, name, pressed });
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::SyncArchive => {
                if let Err(error) = send_control(&running, &state, Control::SyncArchive) {
                    state.send_modify(|s| s.archive.error = error.to_string());
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::CancelExport => {
                if let Some(job) = &export {
                    job.cancel(&state);
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            command @ (Command::Export { .. } | Command::ExportSession { .. }) => {
                let (kind, recording_id, participant_id, destination) = match command {
                    Command::Export {
                        kind,
                        recording_id,
                        participant_id,
                        destination,
                    } => (kind, recording_id, Some(participant_id), destination),
                    Command::ExportSession {
                        recording_id,
                        destination,
                    } => (crate::ExportKind::Session, recording_id, None, destination),
                    _ => unreachable!(),
                };
                let allowed =
                    {
                        let s = state.borrow();
                        !s.session_open
                            && !s.connected
                            && !s.busy
                            && s.archive.available
                            && match participant_id {
                                Some(participant_id) => {
                                    kind != crate::ExportKind::Session
                                        && s.archive.entries.iter().any(|e| {
                                            e.recording_id == recording_id
                                                && e.participant_id == participant_id
                                                && e.recording.is_some()
                                        })
                                }
                                None => s.archive.sessions.iter().any(|e| {
                                    e.recording_id == recording_id && e.manifest.is_some()
                                }),
                            }
                    };
                if !allowed
                    || recording_id.is_nil()
                    || participant_id.is_some_and(|id| id.is_nil())
                    || !destination.is_absolute()
                {
                    state.send_modify(|s| s.error = format!("Zum {} den Raum trennen, einen vorhandenen Bestand und einen absoluten Zielordner wählen.", kind.label()));
                    continue;
                }
                let Some(selected) = archive.clone() else {
                    continue;
                };
                state.send_modify(|s| {
                    s.error.clear();
                    s.export =
                        crate::ExportState::begin(kind, recording_id, participant_id, &destination);
                    s.web_original_check = Default::default();
                    s.original_repair = Default::default();
                });
                let progress = state.clone();
                match crate::export_session::Job::start(
                    kind,
                    selected,
                    store.clone(),
                    recording_id,
                    participant_id,
                    destination,
                    move |stage| progress.send_modify(|s| s.export.progress(stage)),
                ) {
                    Ok(job) => export = Some(crate::file_job::Job::Export(job)),
                    Err(error) => state.send_modify(|s| s.export.finish(Err(error))),
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::CheckWebArchive {
                path,
                catalog_file,
                recording_id,
                participant_id,
            } => {
                let allowed = {
                    let s = state.borrow();
                    !s.session_open
                        && !s.connected
                        && !s.busy
                        && s.archive.available
                        && s.archive.web_archives.entries.iter().any(|e| {
                            e.path == path
                                && e.issue.is_none()
                                && e.catalog_file == catalog_file
                                && e.kind == crate::originals::WebCatalogKind::Archive
                                && e.participant_id == participant_id
                                && e.recording.as_ref().is_some_and(|r| {
                                    r.recording_id == recording_id
                                        && r.participant_id == participant_id
                                })
                        })
                };
                if !allowed || recording_id.is_nil() || participant_id.is_nil() {
                    state.send_modify(|s|s.error="Für die Dateiprüfung den Raum trennen und einen lesbaren Web-Archivbeleg auswählen. Bestandsliste gegebenenfalls aktualisieren.".into());
                    continue;
                }
                let Some(selected) = archive.clone() else {
                    continue;
                };
                state.send_modify(|s| {
                    s.error.clear();
                    s.export = Default::default();
                    s.web_archive_check =
                        crate::WebArchiveCheckState::begin(path.clone(), catalog_file.clone());
                    s.web_original_check = Default::default();
                    s.original_repair = Default::default();
                });
                let progress = state.clone();
                match crate::web_archive_check_session::Job::start_web_check(
                    selected,
                    store.clone(),
                    path,
                    catalog_file,
                    recording_id,
                    participant_id,
                    move |stage| progress.send_modify(|s| s.web_archive_check.progress(stage)),
                ) {
                    Ok(job) => export = Some(crate::file_job::Job::WebCheck(job)),
                    Err(error) => state.send_modify(|s| s.web_archive_check.finish(Err(error))),
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::CheckWebArchiveOriginals {
                recording_id,
                participant_id,
                destination,
                path,
            } => {
                let allowed = {
                    let s = state.borrow();
                    !s.session_open
                        && !s.connected
                        && !s.busy
                        && s.archive.available
                        && s.archive.entries.iter().any(|e| {
                            e.recording_id == recording_id
                                && e.participant_id == participant_id
                                && e.recording.as_ref().is_some_and(|r| {
                                    r.recording_id == recording_id
                                        && r.participant_id == participant_id
                                        && crate::originals::web_archive_path(r).as_ref().ok()
                                            == Some(&path)
                                })
                        })
                };
                if !allowed
                    || recording_id.is_nil()
                    || participant_id.is_nil()
                    || !destination.is_absolute()
                {
                    state.send_modify(|s|s.error="Für den Originalabgleich den Raum trennen, einen vorhandenen Originalbestand und den angezeigten Web-Pfad in einem absoluten Zielordner wählen.".into());
                    continue;
                }
                let Some(selected) = archive.clone() else {
                    continue;
                };
                state.send_modify(|s| {
                    s.error.clear();
                    s.export = Default::default();
                    s.web_archive_check = Default::default();
                    s.web_original_check = crate::WebOriginalCheckState::begin(&destination);
                    s.original_repair = Default::default();
                });
                let progress = state.clone();
                match crate::web_original_check_session::Job::start_web_original_check(
                    selected,
                    store.clone(),
                    recording_id,
                    participant_id,
                    destination,
                    path,
                    move |stage| progress.send_modify(|s| s.web_original_check.progress(stage)),
                ) {
                    Ok(job) => export = Some(crate::file_job::Job::WebOriginalCheck(job)),
                    Err(error) => state.send_modify(|s| s.web_original_check.finish(Err(error))),
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::RepairOriginals {
                recording_id,
                participant_id,
            } => {
                let allowed = {
                    let s = state.borrow();
                    !s.session_open
                        && !s.connected
                        && !s.busy
                        && s.archive.available
                        && s.archive.entries.iter().any(|e| {
                            e.recording_id == recording_id
                                && e.participant_id == participant_id
                                && e.recording.as_ref().is_some_and(|r| {
                                    r.recording_id == recording_id
                                        && r.participant_id == participant_id
                                })
                        })
                };
                if !allowed || recording_id.is_nil() || participant_id.is_nil() {
                    state.send_modify(|s| s.error = "Zur Wiederherstellung den Raum trennen und einen lesbaren Originalbestand auswählen. Bestandsliste gegebenenfalls aktualisieren.".into());
                    continue;
                }
                let Some(selected) = archive.clone() else {
                    continue;
                };
                state.send_modify(|s| {
                    s.error.clear();
                    s.export = Default::default();
                    s.web_archive_check = Default::default();
                    s.web_original_check = Default::default();
                    s.original_repair =
                        crate::OriginalRepairState::begin(recording_id, participant_id);
                });
                let progress = state.clone();
                match crate::original_repair_session::Job::start_original_repair(
                    selected,
                    store.clone(),
                    recording_id,
                    participant_id,
                    move |stage| progress.send_modify(|s| s.original_repair.progress(stage)),
                ) {
                    Ok(job) => export = Some(crate::file_job::Job::OriginalRepair(job)),
                    Err(error) => state.send_modify(|s| s.original_repair.finish(Err(error))),
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::RefreshArchive => {
                if state.borrow().session_open || state.borrow().connected || state.borrow().busy {
                    state.send_modify(|s| s.archive.error = "Zum Aktualisieren der Bestandsliste den Raum trennen und laufende Dateiarbeit abwarten.".into());
                    continue;
                }
                if let Some(selected) = archive.clone() {
                    state.send_modify(|s| {
                        s.busy = true;
                        s.web_archive_check = Default::default();
                        s.web_original_check = Default::default();
                        s.original_repair = Default::default();
                    });
                    let result = crate::archive_session::refresh(selected, store.clone()).await;
                    state.send_modify(|s| {
                        s.busy = false;
                        match result {
                            Ok((entries,sessions,web_archives)) => { s.archive.entries = entries; s.archive.sessions = sessions; s.archive.web_archives=web_archives; s.archive.error.clear(); },
                            _ => s.archive.error = "Bestandsliste konnte nicht erneut gelesen werden. Vorhandene Originale bleiben erhalten.".into(),
                        }
                    });
                }
                continue;
            }
            #[cfg(all(feature = "rtc", feature = "originals"))]
            Command::Archive { directory } => {
                if state.borrow().connected || state.borrow().busy {
                    state.send_modify(|s| {
                        s.archive.error = "Vor dem Ordnerwechsel den Raum trennen.".into()
                    });
                    continue;
                }
                if store
                    .validate_archive_selection(directory.as_deref())
                    .is_err()
                {
                    state.send_modify(|s| {
                        s.archive.error = "Diese Ablage ist für das App-Profil nicht freigegeben. Die bisherige Auswahl bleibt erhalten.".into()
                    });
                    continue;
                }
                if let Some(old) = running.take() {
                    old.stop(&state).await;
                }
                // All room-owned receiver threads have ended before the old
                // root lock is released or a different root can be selected.
                archive.take();
                state.send_modify(|s| {
                    s.busy = true;
                    s.archive.available = false;
                    s.archive.error.clear();
                    s.archive.entries.clear();
                    s.archive.sessions.clear();
                    s.archive.web_archives = Default::default();
                    s.export = Default::default();
                    s.web_archive_check = Default::default();
                    s.web_original_check = Default::default();
                    s.original_repair = Default::default();
                });
                let opened = match &directory {
                    Some(directory) => crate::archive_session::open(directory.clone())
                        .await
                        .map(Some),
                    None => Ok(None),
                };
                match opened {
                    Ok(opened) => {
                        match crate::archive_session::remember(store.clone(), directory.clone())
                            .await
                        {
                            Ok(()) => {
                                state.send_modify(|s| {
                                    s.archive.directory = directory
                                        .as_ref()
                                        .map(|p| p.to_string_lossy().into_owned())
                                        .unwrap_or_default();
                                    if let Some((_, entries, sessions, web_archives)) = &opened {
                                        s.archive.available = true;
                                        s.archive.entries = entries.clone();
                                        s.archive.sessions = sessions.clone();
                                        s.archive.web_archives = web_archives.clone();
                                    }
                                });
                                archive = opened.map(|(archive, _, _, _)| archive);
                            }
                            Err(error) => {
                                state.send_modify(|s| s.archive.error = error.to_string())
                            }
                        }
                    }
                    Err(error) => state.send_modify(|s| s.archive.error = error.to_string()),
                }
                state.send_modify(|s| s.busy = false);
                continue;
            }
        };
        let start = match start {
            Ok(s) => s,
            Err(e) => {
                state.send_modify(|s| s.error = e.to_string());
                continue;
            }
        };
        if let Some(old) = running.take() {
            old.stop(&state).await;
        }
        // A new suspend may have arrived while a real old owner was joining.
        if crate::lifecycle::current(&lifecycle) != admission {
            state.send_modify(|s| {
                s.error =
                    "Erneute Systemunterbrechung. Raum nach Abschluss bewusst erneut öffnen.".into()
            });
            continue;
        }
        #[cfg(all(feature = "rtc", feature = "originals"))]
        let retired = RetiredRecording::from_snapshot(&state.borrow());
        state.send_modify(|s| {
            s.lifecycle.reopen_required = false;
            s.lifecycle.room_closed = false;
            s.connected = false;
            s.busy = true;
            s.status = "Raumzugang wird geöffnet …".into();
            s.session_open = true;
            s.error.clear();
            s.active = None;
            s.participant_id = None;
            s.server_epoch = None;
            s.last_stoppable_take = None;
            s.group_stop_pending = false;
            s.participants.clear();
            s.links.clear();
            s.chat.clear();
            s.invite_link.clear();
            s.quality = None;
            s.room_take = None;
            s.clock = ClockState::default();
            #[cfg(all(feature = "rtc", feature = "originals"))]
            {
                s.recorder = crate::recording::RecorderSnapshot::default();
            }
        });
        let store = store.clone();
        let events = state.clone();
        #[cfg(all(feature = "rtc", feature = "originals"))]
        let selected_archive = archive.clone();
        #[cfg(all(feature = "rtc", feature = "originals"))]
        let selected_factory = factory.clone();
        #[cfg(feature = "rtc")]
        let selected_playback = playback.clone();
        let (control, receiver) = mpsc::channel(16);
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(async move {
            if let Err(error) = open_room(
                start,
                store,
                receiver,
                stopped,
                events.clone(),
                #[cfg(all(feature = "rtc", feature = "originals"))]
                selected_archive,
                #[cfg(all(feature = "rtc", feature = "originals"))]
                selected_factory,
                #[cfg(all(feature = "rtc", feature = "originals"))]
                retired,
                #[cfg(feature = "rtc")]
                selected_playback,
            )
            .await
            {
                events.send_modify(|s| {
                    s.connected = false;
                    s.room_take = None;
                    s.busy = false;
                    s.status = "Raumverbindung beendet.".into();
                    s.error = error.to_string();
                    for p in &mut s.participants {
                        p.connected = false;
                    }
                });
            }
            events.send_modify(|s| s.session_open = false);
        });
        running = Some(Running {
            task,
            control,
            stop,
        });
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    if let Some(mut job) = export {
        job.cancel(&state);
        let result = job.wait().await;
        result.publish(&state);
    }
    if let Some(old) = running {
        old.stop(&state).await;
    }
    state.send_modify(|s| {
        s.connected = false;
        s.busy = false;
        s.session_open = false;
        s.status = "Getrennt. Raumzugang bleibt gespeichert.".into();
        for peer in &mut s.participants {
            peer.connected = false;
        }
    });
}

fn record_control(
    running: &Option<Running>,
    state: &watch::Sender<Snapshot>,
    id: Uuid,
    command: Control,
) -> Result<(), Error> {
    if id.is_nil() {
        return Err(Error::Input);
    }
    let snapshot = state.borrow();
    if !snapshot
        .participants
        .iter()
        .any(|p| Some(p.id) == snapshot.participant_id && p.role == "host")
    {
        return Err(Error::NotHost);
    }
    if let Control::RecordStop(request) = &command
        && snapshot.stop_recording_id() != Some(request.recording_id)
    {
        return Err(Error::NoActiveTake);
    }
    drop(snapshot);
    send_control(running, state, command)
}

fn send_control(
    running: &Option<Running>,
    state: &watch::Sender<Snapshot>,
    command: Control,
) -> Result<(), Error> {
    if !state.borrow().connected {
        return Err(Error::Network);
    }
    running
        .as_ref()
        .ok_or(Error::Network)?
        .control
        .try_send(command)
        .map_err(|_| Error::Network)?;
    state.send_modify(|s| s.error.clear());
    Ok(())
}

async fn request(endpoint: &Endpoint, path: &str, body: Value) -> Result<Credentials, Error> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| Error::Network)?;
    let mut response = client
        .post(endpoint.url(path))
        .header("Origin", endpoint.origin())
        .json(&body)
        .send()
        .await
        .map_err(|_| Error::Network)?;
    if !response.status().is_success() {
        return Err(Error::Rejected);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Network)? {
        if data.len() + chunk.len() > 32_768 {
            return Err(Error::Protocol);
        }
        data.extend_from_slice(&chunk);
    }
    let credentials: Credentials = serde_json::from_slice(&data).map_err(|_| Error::Protocol)?;
    credentials.validate()?;
    Ok(credentials)
}

async fn open_room(
    start: Start,
    store: Arc<Store>,
    mut control: mpsc::Receiver<Control>,
    mut stop: watch::Receiver<bool>,
    state: watch::Sender<Snapshot>,
    #[cfg(all(feature = "rtc", feature = "originals"))] archive: Option<
        Arc<crate::originals::Archive>,
    >,
    #[cfg(all(feature = "rtc", feature = "originals"))] factory: Option<crate::recording::Factory>,
    #[cfg(all(feature = "rtc", feature = "originals"))] retired: Option<RetiredRecording>,
    #[cfg(feature = "rtc")] playback: Option<crate::playback::Factory>,
) -> Result<(), Error> {
    // Only the HTTP preparation may be cancelled. After acquiring a lease,
    // every path must finish owned transport shutdown before returning.
    let room = tokio::select! {
        biased;
        _ = stopped(&mut stop) => return Ok(()),
        room = prepare_room(start, &store) => room?,
    };
    let lease = Arc::new(store.lease(&room)?);
    store.save(&room)?;
    let catalog = store.list()?;
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let remembered_completion = store
        .recording_completion_io(room.clone(), lease.clone(), archive.clone(), None)
        .await?;
    if *stop.borrow() {
        return Ok(());
    }
    state.send_modify(|s| {
        s.saved_rooms = catalog.rooms;
        s.catalog_warning = catalog_warning(catalog.unreadable);
        s.active = Some(RoomEntry {
            key: room.key(),
            name: room.name.clone(),
            server: room.endpoint.origin(),
            room_id: room.credentials.room_id,
        });
        s.participant_id = Some(room.credentials.participant_id);
        s.invite_link = room
            .credentials
            .invite_token
            .as_deref()
            .map(|token| room.endpoint.invite_link(room.credentials.room_id, token))
            .unwrap_or_default();
    });
    let mut retry = 0u32;
    let mut clock = SessionClock::new();
    let mut pending_stop = None;
    #[cfg(feature = "rtc")]
    let camera = crate::live::Camera::default();
    #[cfg(feature = "rtc")]
    let screen = crate::live::Screen::default();
    #[cfg(feature = "rtc")]
    let audio = crate::live_audio::Audio::default();
    #[cfg(feature = "rtc")]
    let mut playback = playback.map(|factory| factory());
    #[cfg(feature = "rtc")]
    let received_audio = playback
        .as_ref()
        .map(|port| port.audio.clone())
        .unwrap_or_default();
    #[cfg(feature = "rtc")]
    let received_video = playback
        .as_ref()
        .map(|port| port.video.clone())
        .unwrap_or_default();
    #[cfg(feature = "rtc")]
    let received_screen = playback
        .as_ref()
        .map(|port| port.screen.clone())
        .unwrap_or_default();
    #[cfg(feature = "rtc")]
    let signaling_session = Uuid::new_v4();
    #[cfg(feature = "rtc")]
    let mut mesh = {
        let mut mesh = crate::mesh::Mesh::new(
            room.credentials.participant_id,
            state.clone(),
            clock.sender_clock,
        );
        mesh.set_camera(camera.clone());
        mesh.set_screen(screen.clone());
        mesh.set_audio(audio.clone());
        mesh.set_playback(received_audio.clone());
        mesh.set_video(received_video.clone());
        mesh.set_received_screen(received_screen.clone());
        #[cfg(feature = "originals")]
        mesh.set_archive(
            room.credentials.room_id,
            archive.clone().filter(|_| state.borrow().archive.available),
        );
        mesh
    };
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let mut recorder = crate::recording::Session::new(factory.map(|factory| {
        let mut scope = crate::recording::Scope::new(
            &room,
            clock.origin(),
            archive.clone(),
            lease.clone(),
            store.clone(),
        );
        scope.camera = camera.clone();
        scope.screen = screen.clone();
        scope.audio = audio.clone();
        factory(scope)
    }));
    #[cfg(all(feature = "rtc", feature = "originals"))]
    recorder.set_archive(archive.clone());
    #[cfg(all(feature = "rtc", feature = "originals"))]
    if let Some(status) = remembered_completion {
        recorder.restore_final_status(status);
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    if let Some(status) = retired.and_then(|retired| retired.for_room(&room)) {
        recorder.restore_final_status(status);
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let mut roster =
        crate::session_roster::Roster::new(archive.clone(), store.clone(), lease.clone());
    let result = async {
    loop {
        if *stop.borrow() {
            return Ok(());
        }
        state.send_modify(|s| {
            s.connected = false;
            s.room_take = None;
            #[cfg(all(feature = "rtc", feature = "originals"))]
            { s.resumable_take = None; }
            s.clock.synchronized = false;
            s.busy = true;
            s.status = "Verbinde gespeicherte Raumidentität …".into();
            for p in &mut s.participants {
                p.connected = false;
            }
        });
        let result = connection(
            &room,
            &mut control,
            &mut stop,
            &state,
            &mut clock,
            &mut pending_stop,
            #[cfg(feature = "rtc")]
            signaling_session,
            #[cfg(feature = "rtc")]
            &mut mesh,
            #[cfg(feature = "rtc")]
            &camera,
            #[cfg(feature = "rtc")]
            &screen,
            #[cfg(feature = "rtc")]
            &audio,
            #[cfg(all(feature = "rtc", feature = "originals"))]
            archive.clone(),
            #[cfg(all(feature = "rtc", feature = "originals"))]
            &mut recorder,
            #[cfg(all(feature = "rtc", feature = "originals"))]
            &mut roster,
        )
        .await;
        clock.disconnected();
        publish_clock(&state, &clock);
        #[cfg(all(feature = "rtc", feature = "originals"))]
        recorder.disconnected();
        match result {
            Err(ConnectionError::Fatal(error)) => return Err(error),
            Ok(()) => return Ok(()),
            Err(ConnectionError::Retry) => {}
        }
        if state.borrow().connected {
            retry = 0;
        }
        let seconds = (1u64 << retry.min(4)).min(15);
        retry = retry.saturating_add(1);
        while let Ok(command) = control.try_recv() {
            queue_offline_stop(command, &mut pending_stop, &state,
                #[cfg(all(feature = "rtc", feature = "originals"))]
                &mut recorder);
        }
        state.send_modify(|s| {
            s.connected = false;
            s.room_take = None;
            s.busy = true;
            s.status = if pending_stop.is_some() {
                format!("Verbindung unterbrochen. Stopp wird beim nächsten Verbindungsversuch in {seconds} s geprüft.")
            } else {
                format!("Verbindung unterbrochen. Erneuter Versuch in {seconds} s mit demselben Zugang.")
            };
            for p in &mut s.participants {
                p.connected = false;
            }
        });
        let delay = sleep(Duration::from_secs(seconds));
        tokio::pin!(delay);
        loop {
            tokio::select! {
                _ = stopped(&mut stop) => return Ok(()),
                _ = &mut delay => break,
                _ = wait_deadline({
                    #[cfg(feature = "rtc")]
                    { mesh.reconnect_deadline() }
                    #[cfg(not(feature = "rtc"))]
                    { None }
                }) => {
                    #[cfg(feature = "rtc")]
                    mesh.close().await;
                }
                _ = async {
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    { recorder.changed().await; }
                    #[cfg(not(all(feature = "rtc", feature = "originals")))]
                    std::future::pending::<()>().await;
                } => {
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    { let _ = recorder.flush(&clock); state.send_modify(|s| s.recorder = recorder.snapshot()); }
                }
                command = control.recv() => {
                    match command {
                        Some(command) => queue_offline_stop(command, &mut pending_stop, &state,
                            #[cfg(all(feature = "rtc", feature = "originals"))]
                            &mut recorder),
                        None => return Ok(()),
                    }
                }
            }
        }
    }
    }.await;
    #[cfg(feature = "rtc")]
    {
        mesh.close().await;
        received_audio.clear_sources();
        received_video.clear_sources();
        received_screen.clear_sources();
    }
    #[cfg(feature = "rtc")]
    if let Some(port) = &playback {
        port.request_close();
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    {
        recorder.close(&clock).await;
        state.send_modify(|s| s.recorder = recorder.snapshot());
        if roster.close().await.is_err() {
            state.send_modify(|s|s.archive.error="Sitzungsroster: Dateiarbeiterende nicht bestätigt; Raumidentität bleibt gebunden.".into());
            std::future::pending::<()>().await;
        }
    }
    #[cfg(feature = "rtc")]
    if let Some(port) = &mut playback {
        if port.close().await.is_err() {
            state.send_modify(|s| {
                s.busy = true;
                s.error =
                    "Medienwiedergabe beendet; Abbau unbestätigt. Raumidentität bleibt gesperrt."
                        .into();
            });
            std::future::pending::<()>().await;
        }
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    {
        let snapshot = recorder.snapshot();
        if snapshot.phase == crate::recording::Phase::Finished {
            if let Some(status) = snapshot
                .status
                .filter(|s| snapshot.recording_id == Some(s.recording_id))
            {
                if store
                    .recording_completion_io(
                        room.clone(),
                        lease.clone(),
                        archive.clone(),
                        Some(status),
                    )
                    .await
                    .is_err()
                {
                    state.send_modify(|s| s.error = "Aufnahmeabschluss nicht für den Programmneustart gesichert. Originale bleiben erhalten; dieser Lauf behält seine Abschlussmeldung.".into());
                }
            }
        }
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    if let Some(archive) = archive {
        // All recorder, receiver, roster and playback owners have actually
        // ended. Refresh once at room end, before the actor can release or
        // replace this root. Never scan from the signaling/media update loop.
        match crate::archive_session::refresh(archive, store.clone()).await {
            Ok((entries, sessions, web_archives)) => state.send_modify(|s| {
                s.archive.entries = entries;
                s.archive.sessions = sessions;
                s.archive.web_archives = web_archives;
            }),
            Err(_) => state.send_modify(|s| {
                if s.archive.error.is_empty() {
                    s.archive.error = "Bestandsliste nach Raumende nicht aktualisiert. Vorhandene Dateien bleiben erhalten; Ablage erneut prüfen.".into();
                }
            }),
        }
    }
    drop(lease);
    #[cfg(feature = "rtc")]
    {
        camera.set_enabled(false);
        screen.set_enabled(false);
        audio.set_enabled(false);
        state.send_modify(|s| {
            s.live_camera = camera.state();
            s.live_screen = screen.state();
            s.live_audio = audio.state();
        });
    }
    result
}

async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|value| *value).await;
}

async fn prepare_room(start: Start, store: &Store) -> Result<SavedRoom, Error> {
    Ok(match start {
        Start::Resume(key) => store.load(&key)?,
        Start::Create {
            endpoint,
            name,
            room_name,
        } => {
            let mut body = json!({"name":name});
            if !room_name.is_empty() {
                body["roomName"] = room_name.into();
            }
            let credentials = request(&endpoint, "/api/rooms", body).await?;
            SavedRoom {
                version: 1,
                endpoint,
                name,
                credentials,
            }
        }
        Start::Join { invitation, name } => {
            if let Some(saved) = store.find(&invitation.endpoint, invitation.room_id)? {
                saved
            } else {
                let credentials = request(
                    &invitation.endpoint,
                    "/api/rooms/join",
                    json!({"name":name,"inviteToken":invitation.token}),
                )
                .await?;
                if credentials.room_id != invitation.room_id {
                    return Err(Error::Invitation);
                }
                SavedRoom {
                    version: 1,
                    endpoint: invitation.endpoint,
                    name,
                    credentials,
                }
            }
        }
    })
}

fn catalog_warning(unreadable: usize) -> String {
    if unreadable == 0 {
        String::new()
    } else {
        format!(
            "{unreadable} gespeicherte Raumzugänge sind nicht lesbar. Ihre Dateien bleiben erhalten; andere Räume können geöffnet werden."
        )
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
enum ConnectionError {
    Retry,
    Fatal(Error),
}
impl From<Error> for ConnectionError {
    fn from(e: Error) -> Self {
        Self::Fatal(e)
    }
}

async fn send(socket: &mut Socket, mut message: Value) -> Result<(), ConnectionError> {
    match message["type"].as_str() {
        Some("ready") if message["reason"] != "Nur Archiv" => {
            message.as_object_mut().unwrap().remove("reason");
        }
        Some("record.ready") => {
            message.as_object_mut().unwrap().remove("reason");
        }
        _ => {}
    }
    timeout(
        Duration::from_secs(5),
        socket.send(Message::Text(message.to_string().into())),
    )
    .await
    .map_err(|_| ConnectionError::Retry)?
    .map_err(|_| ConnectionError::Retry)
}

fn queue_offline_stop(
    command: Control,
    pending: &mut Option<RecordStop>,
    state: &watch::Sender<Snapshot>,
    #[cfg(all(feature = "rtc", feature = "originals"))] recorder: &mut crate::recording::Session,
) {
    match command {
        Control::RecordStop(request) => {
            #[cfg(all(feature = "rtc", feature = "originals"))]
            recorder.stop_local(
                request.recording_id,
                request.local_cutoff.unwrap_or_else(std::time::Instant::now),
            );
            pending.get_or_insert(request);
        }
        #[cfg(all(feature = "rtc", feature = "originals"))]
        Control::StopLocal(id, at) => recorder.stop_local(id, at),
        _ => {
            state.send_modify(|s| {
                s.error =
                    "Offline: Nachricht wurde nicht gesendet und wird nicht automatisch wiederholt."
                        .into()
            });
            return;
        }
    }
    state.send_modify(|s| {
        s.group_stop_pending = pending.is_some();
        #[cfg(all(feature = "rtc", feature = "originals"))]
        {
            s.recorder = recorder.snapshot();
        }
    });
}

async fn wait_deadline(deadline: Option<tokio::time::Instant>) {
    if let Some(deadline) = deadline {
        tokio::time::sleep_until(deadline).await;
    } else {
        std::future::pending::<()>().await;
    }
}

async fn connection(
    room: &SavedRoom,
    control: &mut mpsc::Receiver<Control>,
    stop: &mut watch::Receiver<bool>,
    state: &watch::Sender<Snapshot>,
    clock: &mut SessionClock,
    pending_stop: &mut Option<RecordStop>,
    #[cfg(feature = "rtc")] signaling_session: Uuid,
    #[cfg(feature = "rtc")] mesh: &mut crate::mesh::Mesh,
    #[cfg(feature = "rtc")] camera: &crate::live::Camera,
    #[cfg(feature = "rtc")] screen: &crate::live::Screen,
    #[cfg(feature = "rtc")] audio: &crate::live_audio::Audio,
    #[cfg(all(feature = "rtc", feature = "originals"))] archive: Option<
        Arc<crate::originals::Archive>,
    >,
    #[cfg(all(feature = "rtc", feature = "originals"))] recorder: &mut crate::recording::Session,
    #[cfg(all(feature = "rtc", feature = "originals"))] roster: &mut crate::session_roster::Roster,
) -> Result<(), ConnectionError> {
    let mut request = room
        .endpoint
        .websocket()
        .as_str()
        .into_client_request()
        .map_err(|_| Error::Address)?;
    request.headers_mut().insert(
        "Origin",
        room.endpoint.origin().parse().map_err(|_| Error::Address)?,
    );
    let config = WebSocketConfig::default()
        .write_buffer_size(0)
        .max_write_buffer_size(65_536)
        .max_message_size(Some(4 * 1024 * 1024))
        .max_frame_size(Some(4 * 1024 * 1024));
    let attempt = timeout(
        Duration::from_secs(15),
        tokio_tungstenite::connect_async_with_config(request, Some(config), false),
    );
    tokio::pin!(attempt);
    let connected = loop {
        tokio::select! {
            biased;
            _ = stopped(stop) => return Ok(()),
            result = &mut attempt => break result,
            command = control.recv() => {
                let Some(command) = command else { return Ok(()); };
                queue_offline_stop(command, pending_stop, state,
                    #[cfg(all(feature = "rtc", feature = "originals"))] recorder);
            }
            _ = wait_deadline({
                #[cfg(feature = "rtc")]
                { mesh.reconnect_deadline() }
                #[cfg(not(feature = "rtc"))]
                { None }
            }) => {
                #[cfg(feature = "rtc")]
                mesh.close().await;
            }
        }
    };
    let (mut socket, _) = connected
        .map_err(|_| ConnectionError::Retry)?
        .map_err(|error| match error {
            tokio_tungstenite::tungstenite::Error::Http(response)
                if matches!(response.status().as_u16(), 400 | 401 | 403 | 404) =>
            {
                ConnectionError::Fatal(Error::Rejected)
            }
            _ => ConnectionError::Retry,
        })?;
    let mut auth =
        json!({"type":"auth","version":1,"token":room.credentials.token,"name":room.name});
    #[cfg(feature = "rtc")]
    {
        auth["signalingSession"] = json!(signaling_session);
    }
    send(&mut socket, auth).await?;
    // Take markers go into this participant's own recording (take_markers).
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let marker_archive = archive.clone().filter(|_| state.borrow().archive.available);
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let markers_written = Arc::new(std::sync::Mutex::new(std::collections::HashSet::new()));
    let mut welcomed = false;
    let result = async {
    let started = Instant::now();
    let welcome_deadline = started + Duration::from_secs(15);
    let mut last_reply = started;
    #[cfg(feature = "rtc")]
    let mut camera_updates = camera.updates();
    #[cfg(feature = "rtc")]
    let mut screen_updates = screen.updates();
    #[cfg(feature = "rtc")]
    let mut audio_updates = audio.updates();
    #[cfg(feature = "rtc")]
    let mut advertised_camera = false;
    #[cfg(feature = "rtc")]
    let mut advertised_screen = false;
    #[cfg(feature = "rtc")]
    let mut advertised_audio = false;
    let mut burst_left = 0u8;
    // Extra short-spaced probes while still unsynchronized (see below).
    let mut burst_extra = 0u8;
    let mut next_probe: Option<Instant> = None;
    let mut advertised_ready: Option<(bool,bool,String)> = None;
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let mut advertised_archive = false;
    #[cfg(not(all(feature = "rtc", feature = "originals")))]
    let advertised_archive = false;
    let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut diag_tick = tokio::time::interval(DIAG_INTERVAL);
    diag_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut diag_supported = false;
    // Older coordinators reject unknown messages; markers need "marker".
    let mut marker_supported = false;
    loop {
        tokio::select! {
            _ = stopped(stop) => {
                #[cfg(all(feature = "rtc", feature = "originals"))]
                recorder.shutdown();
                return Ok(());
            }
            _ = async {
                #[cfg(feature = "rtc")]
                { let _ = camera_updates.changed().await; }
                #[cfg(not(feature = "rtc"))]
                std::future::pending::<()>().await;
            } => {
                #[cfg(feature = "rtc")]
                {
                    let live = camera.state();
                    state.send_if_modified(|s| if s.live_camera != live {s.live_camera = live.clone(); true} else {false});
                    if welcomed { mesh.refresh_media().await.map_err(|_| ConnectionError::Retry)?; }
                    if welcomed && advertised_camera != live.active {
                        advertised_camera = live.active;
                        send(&mut socket, media_state(advertised_audio, live.active, advertised_screen)).await?;
                    }
                }
            }
            _ = async {
                #[cfg(feature = "rtc")]
                { let _ = screen_updates.changed().await; }
                #[cfg(not(feature = "rtc"))]
                std::future::pending::<()>().await;
            } => {
                #[cfg(feature = "rtc")]
                {
                    let live = screen.state();
                    state.send_if_modified(|s| if s.live_screen != live {s.live_screen = live.clone(); true} else {false});
                    if welcomed { mesh.refresh_media().await.map_err(|_| ConnectionError::Retry)?; }
                    if welcomed && advertised_screen != live.active {
                        advertised_screen = live.active;
                        send(&mut socket, media_state(advertised_audio, advertised_camera, live.active)).await?;
                    }
                }
            }
            _ = async {
                #[cfg(feature = "rtc")]
                { let _ = audio_updates.changed().await; }
                #[cfg(not(feature = "rtc"))]
                std::future::pending::<()>().await;
            } => {
                #[cfg(feature = "rtc")]
                {
                    let live = audio.state();
                    state.send_if_modified(|s| if s.live_audio != live { s.live_audio = live.clone(); true } else { false });
                    if welcomed { mesh.refresh_media().await.map_err(|_| ConnectionError::Retry)?; }
                    if welcomed && advertised_audio != live.active {
                        advertised_audio = live.active;
                        send(&mut socket, media_state(live.active, advertised_camera, advertised_screen)).await?;
                    }
                }
            }
            _ = async {
                #[cfg(all(feature = "rtc", feature = "originals"))]
                { recorder.changed().await; }
                #[cfg(not(all(feature = "rtc", feature = "originals")))]
                std::future::pending::<()>().await;
            } => {
                if welcomed {
                    flush_recorder(&mut socket, clock, state, advertised_archive, &mut advertised_ready,
                        #[cfg(all(feature = "rtc", feature = "originals"))] recorder).await?;
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    mesh.refresh_sender();
                }
            }
            _ = wait_deadline({
                #[cfg(feature = "rtc")]
                { mesh.reconnect_deadline() }
                #[cfg(not(feature = "rtc"))]
                { None }
            }) => {
                #[cfg(feature = "rtc")]
                mesh.close().await;
            }
            event = async {
                #[cfg(feature = "rtc")]
                { mesh.next().await }
                #[cfg(not(feature = "rtc"))]
                { std::future::pending::<Result<(), Error>>().await }
            }, if welcomed => {
                #[cfg(feature = "rtc")]
                match event.map_err(|_| ConnectionError::Retry)? {
                    Some(crate::mesh::Action::Signal(signal)) => send(&mut socket, signal).await?,
                    Some(crate::mesh::Action::Rebuild(peer)) => mesh.rebuild(peer).await.map_err(|_| ConnectionError::Retry)?,
                    #[cfg(feature = "originals")]
                    Some(crate::mesh::Action::ArchiveUnavailable) => {
                        mesh.disable_archive();
                        state.send_modify(|s| { s.archive.available = false; s.archive.error = "Dateizugriff nicht bestätigt. Raum trennen und Empfangsordner erneut prüfen. Vorhandene Originale bleiben erhalten.".into(); });
                        advertised_archive = false;
                        recorder.interrupt("Originalablage nicht mehr verfügbar.");
                        flush_recorder(&mut socket,clock,state,false,&mut advertised_ready,recorder).await?;
                    },
                    None => {},
                }
                #[cfg(not(feature = "rtc"))]
                let _ = event;
            }
            raw = socket.next() => {
                let message = raw.ok_or(ConnectionError::Retry)?.map_err(|_| ConnectionError::Retry)?;
                let data = match message {
                    Message::Text(data) => data,
                    Message::Close(frame) => {
                        if frame.is_some_and(|f| matches!(u16::from(f.code), 1008 | 4001)) { return Err(Error::Rejected.into()); }
                        return Err(ConnectionError::Retry);
                    }
                    Message::Ping(_) | Message::Pong(_) => continue,
                    _ => return Err(Error::Protocol.into()),
                };
                // Timestamp arrival before JSON parsing, UI updates or RTC work.
                let received_ms = clock.now_ms();
                let message: ServerMessage = serde_json::from_str(&data).map_err(|_| Error::Protocol)?;
                last_reply = Instant::now();
                match message {
                    ServerMessage::Welcome { participant_id, server_epoch, state: room_state, ice_servers, ice_transport_policy, features } => {
                        if welcomed || participant_id != room.credentials.participant_id || server_epoch.len() > 100 { return Err(Error::Protocol.into()); }
                        room_state.validate(&room.credentials)?;
                        let stop_unconfirmed = if let Some(request) = pending_stop.as_ref() {
                            if request.epoch == server_epoch
                                && request.matches(room_state.take.as_ref())
                                && room_state.peers.iter().any(|peer| peer.id == participant_id && peer.role == "host" && peer.connected)
                            {
                                send(&mut socket, request.message()).await?;
                                false
                            } else {
                                let finished = room_state.take.as_ref().is_some_and(|take|
                                    take.id == request.recording_id && !request.matches(Some(take))
                                );
                                *pending_stop = None;
                                !finished
                            }
                        } else { false };
                        // A replacement coordinator restores access from the signed
                        // credentials, but its empty room starts with default quality.
                        // Re-publish only this same host's previous choice. Ordinary
                        // reconnects, guests and an existing take follow room state.
                        let restored_quality = {
                            let previous = state.borrow();
                            let same_host = previous.active.as_ref().is_some_and(|r| r.key == room.key())
                                && previous.participant_id == Some(participant_id)
                                && previous.participants.iter().any(|p| p.id == participant_id && p.role == "host")
                                && room_state.peers.iter().any(|p| p.id == participant_id && p.role == "host" && p.connected);
                            if same_host && room_state.take.is_none()
                                && previous.server_epoch.as_deref().is_some_and(|epoch| epoch != server_epoch)
                            {
                                previous.quality.filter(|quality| Some(*quality) != room_state.quality)
                            } else { None }
                        };
                        if !clock.welcome(&server_epoch) { return Err(Error::Protocol.into()); }
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        roster.observe(&room_state,room.credentials.participant_id,state).await;
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        { recorder.connected(); recorder.reconcile(&room_state,clock,room.credentials.participant_id); }
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        if let (Some(archive), Some(take)) = (&marker_archive, &room_state.take) {
                            crate::take_markers::persist(archive, take, room.credentials.participant_id, clock, &markers_written);
                        }
                        #[cfg(feature = "rtc")]
                        {
                            mesh.signaling_restored(&room_state, &server_epoch).await;
                            mesh.configure(ice_servers, &ice_transport_policy)?;
                            mesh.sync(&room_state).await?;
                            mesh.refresh_media().await?;
                        }
                        #[cfg(not(feature = "rtc"))]
                        let _ = (ice_servers, ice_transport_policy);
                        welcomed = true;
                        diag_supported = features.iter().any(|f| f == "diag");
                        marker_supported = features.iter().any(|f| f == "marker");
                        burst_left = 5;
                        burst_extra = PROBE_EXTRA;
                        next_probe = Some(Instant::now());
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        { advertised_archive = mesh.archive_ready(&room_state); }
                        #[cfg(feature = "rtc")]
                        {
                            let live = camera.state();
                            advertised_camera = live.active;
                            let live_audio = audio.state();
                            advertised_audio = live_audio.active;
                            let live_screen = screen.state();
                            advertised_screen = live_screen.active;
                            state.send_modify(|s| { s.live_camera = live; s.live_audio = live_audio; s.live_screen = live_screen; });
                            send(&mut socket, media_state(advertised_audio, advertised_camera, advertised_screen)).await?;
                        }
                        #[cfg(not(feature = "rtc"))]
                        send(&mut socket, media_state(false, false, false)).await?;
                        flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,
                            #[cfg(all(feature = "rtc", feature = "originals"))] recorder).await?;
                        if let Some(quality) = restored_quality {
                            send(&mut socket, json!({"type":"room.quality","quality":quality})).await?;
                        }
                        state.send_modify(|s| {
                            s.connected = true; s.busy = false;
                            s.status = "Verbunden · Chat und Raumsteuerung bereit.".into();
                            s.error = if stop_unconfirmed {
                                "Der Stopp für die frühere Aufnahme wurde nicht bestätigt.".into()
                            } else { String::new() };
                            s.server_epoch = Some(server_epoch); s.room_name = room_state.name.unwrap_or_default();
                            s.participants = room_state.peers; s.quality = room_state.quality;
                            s.observe_room_take(room_state.take); s.clock = clock.state(clock.now_ms());
                            s.group_stop_pending = pending_stop.is_some();
                        });
                    }
                    ServerMessage::ClockReply { t1, t2, t3, epoch } if welcomed => {
                        if clock.accept(t1, t2, t3, received_ms, &epoch) {
                            publish_clock(state, clock);
                            flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,
                                #[cfg(all(feature = "rtc", feature = "originals"))] recorder).await?;
                        }
                    }
                    ServerMessage::State { state: room_state } if welcomed => {
                        room_state.validate(&room.credentials)?;
                        if pending_stop.as_ref().is_some_and(|request| !request.matches(room_state.take.as_ref())) {
                            *pending_stop = None;
                        }
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        roster.observe(&room_state,room.credentials.participant_id,state).await;
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        recorder.reconcile(&room_state,clock,room.credentials.participant_id);
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        if let (Some(archive), Some(take)) = (&marker_archive, &room_state.take) {
                            crate::take_markers::persist(archive, take, room.credentials.participant_id, clock, &markers_written);
                        }
                        #[cfg(feature = "rtc")]
                        mesh.sync(&room_state).await?;
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        {
                            let ready = mesh.archive_ready(&room_state);
                            if ready != advertised_archive {
                                advertised_archive = ready;
                            }
                        }
                        flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,
                            #[cfg(all(feature = "rtc", feature = "originals"))] recorder).await?;
                        state.send_modify(|s| { s.room_name = room_state.name.unwrap_or_default(); s.participants = room_state.peers; s.quality = room_state.quality; s.observe_room_take(room_state.take); s.group_stop_pending = pending_stop.is_some(); });
                    }
                    ServerMessage::PeerDiag { from, diag } if welcomed => {
                        // Hosts only; a malformed or foreign report is ignored.
                        if let Ok(diagnostics) = serde_json::from_value::<crate::diagnostics::Diagnostics>(diag) {
                            state.send_modify(|s| {
                                if !s.participants.iter().any(|p| p.id == from) { return; }
                                let row = crate::diagnostics::PeerDiagnostics { id: from, diagnostics, received: Some(std::time::Instant::now()) };
                                match s.peer_diagnostics.iter_mut().find(|d| d.id == from) {
                                    Some(existing) => *existing = row,
                                    None => s.peer_diagnostics.push(row),
                                }
                            });
                        }
                    }
                    ServerMessage::Chat { id, from, name, text: message } if welcomed => {
                        text(&name, 60, false)?; text(&message, 2000, false)?;
                        state.send_modify(|s| {
                            if s.chat.iter().any(|c| c.id == id) { return; }
                            if s.chat.len() >= 100 { s.chat.pop_front(); }
                            s.chat.push_back(ChatLine { id, from, name, text: message });
                        });
                    }
                    ServerMessage::Prepare { take } if welcomed => {
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        {
                            let (quality,available) = {
                                let snapshot = state.borrow();
                                (snapshot.quality.unwrap_or(Quality::P1080),snapshot.archive.available)
                            };
                            recorder.prepare(take,clock,room.credentials.room_id,room.credentials.participant_id,quality,available);
                            flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,recorder).await?;
                        }
                        #[cfg(not(all(feature = "rtc", feature = "originals")))]
                        send(&mut socket, json!({"type":"record.ready","recordingId":take.id,"ready":false,"reason":MEDIA_UNAVAILABLE})).await?;
                    }
                    ServerMessage::Start { take } if welcomed => {
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        {
                            recorder.start(take,clock);
                            flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,recorder).await?;
                        }
                        #[cfg(not(all(feature = "rtc", feature = "originals")))]
                        let _ = take;
                    }
                    ServerMessage::Stop { recording_id, command_id, stop_at } if welcomed => {
                        if recording_id.is_nil() || command_id.is_nil() { return Err(Error::Protocol.into()); }
                        if pending_stop.as_ref().is_some_and(|request| request.recording_id == recording_id) {
                            *pending_stop = None;
                            state.send_modify(|s| s.group_stop_pending = false);
                        }
                        #[cfg(all(feature = "rtc", feature = "originals"))]
                        {
                            recorder.stop(recording_id,stop_at,clock);
                            flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,recorder).await?;
                        }
                        #[cfg(not(all(feature = "rtc", feature = "originals")))]
                        let _ = stop_at;
                    }
                    ServerMessage::Signal { from, connection_id, link_id, restart, description, candidate } if welcomed => {
                        #[cfg(feature = "rtc")]
                        mesh.signal(from, connection_id, link_id, restart, description, candidate).await.map_err(|_| ConnectionError::Retry)?;
                        #[cfg(not(feature = "rtc"))]
                        let _ = (from, connection_id, link_id, restart, description, candidate);
                    }
                    ServerMessage::Error { code, command_id } => {
                        if !welcomed { return Err(Error::Rejected.into()); }
                        if code.as_deref() == Some("record_stop_rejected")
                            && pending_stop.as_ref().is_some_and(|request| Some(request.command_id) == command_id)
                        {
                            *pending_stop = None;
                            state.send_modify(|s| {
                                s.group_stop_pending = false;
                                s.error = "Raumstopp unbestätigt. Stopp für den Raum erneut anfordern.".into();
                            });
                        } else {
                            state.send_modify(|s| s.error = Error::Rejected.to_string());
                        }
                    }
                    ServerMessage::Other => {},
                    _ => return Err(Error::Protocol.into()),
                }
            }
            _ = diag_tick.tick() => {
                if welcomed {
                    let rtt = state.borrow().clock.rtt_ms;
                    // System wall clock minus room clock, from the synced mapping.
                    let now = clock.now_ms();
                    let wall_offset = clock.mapping(now).and_then(|m| {
                        let room = m.local_ms + m.offset_ms + (now - m.local_ms) * m.drift;
                        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64() * 1000.;
                        let offset = wall - room;
                        offset.is_finite().then_some(offset)
                    });
                    let report = crate::diagnostics::sample(rtt, wall_offset);
                    let stale = DIAG_INTERVAL * 5;
                    state.send_modify(|s| {
                        s.diagnostics = report.clone();
                        let present: Vec<Uuid> = s.participants.iter().filter(|p| p.connected).map(|p| p.id).collect();
                        s.peer_diagnostics.retain(|d| present.contains(&d.id) && d.received.is_some_and(|at| at.elapsed() < stale));
                    });
                    if diag_supported {
                        send(&mut socket, json!({"type": "diag", "diag": report.for_room()})).await?;
                    }
                }
            }
            _ = heartbeat.tick() => {
                if (!welcomed && Instant::now() >= welcome_deadline) || Instant::now().duration_since(last_reply) > Duration::from_secs(20) { return Err(ConnectionError::Retry); }
                if welcomed {
                    if burst_left == 0 {
                        probe_clock(&mut socket, clock, state).await?;
                        // Re-measure in the background before the mapping goes
                        // stale, so a synchronized room never shows "Raumzeit
                        // wird abgeglichen" again just because one heartbeat
                        // reply was slow (Paul, 02.12.).
                        let current = clock.state(clock.now_ms());
                        if current.age_ms.is_some_and(|age| age >= crate::clock::REFRESH_AGE_MS) {
                            burst_left = 3;
                            next_probe = Some(Instant::now() + Duration::from_millis(150));
                        }
                    }
                    else { publish_clock(state, clock); }
                    flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,
                        #[cfg(all(feature = "rtc", feature = "originals"))] recorder).await?;
                }
            }
            _ = async {
                match next_probe { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending::<()>().await }
            } => {
                probe_clock(&mut socket, clock, state).await?;
                burst_left = burst_left.saturating_sub(1);
                // Until synchronized (three replies within 10 ms of the fastest),
                // keep the short spacing a while: on a jittery path five probes
                // often fall short, and each further sample then waited for a
                // 5 s heartbeat (B42, 27.11.: joining took 5-25 s instead of ~1 s).
                if burst_left == 0 && burst_extra > 0 && !clock.state(clock.now_ms()).synchronized {
                    burst_left = 1;
                    burst_extra -= 1;
                }
                next_probe = (burst_left > 0).then(|| Instant::now() + Duration::from_millis(150));
            }
            command = control.recv() => {
                let Some(command) = command else { return Ok(()); };
                #[cfg(all(feature = "rtc", feature = "originals"))]
                if let Control::StopLocal(id, at) = command {
                    recorder.stop_local(id, at);
                    if welcomed {
                        flush_recorder(&mut socket, clock, state, advertised_archive, &mut advertised_ready, recorder).await?;
                    }
                    continue;
                }
                if let Control::RecordStop(request) = command {
                    if welcomed {
                        let current = {
                            let snapshot = state.borrow();
                            snapshot.server_epoch.as_deref() == Some(request.epoch.as_str())
                                && request.matches(snapshot.room_take.as_ref())
                        };
                        if !current {
                            #[cfg(all(feature = "rtc", feature = "originals"))]
                            if let Some(at) = request.local_cutoff {
                                recorder.stop_local(request.recording_id, at);
                            }
                            state.send_modify(|s| {
                                s.group_stop_pending = pending_stop.is_some();
                                s.error = "Der Stopp für die frühere Aufnahme wurde nicht bestätigt.".into();
                            });
                            continue;
                        }
                    } else {
                        queue_offline_stop(Control::RecordStop(request), pending_stop, state,
                            #[cfg(all(feature = "rtc", feature = "originals"))] recorder);
                        continue;
                    }
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    if let Some(at) = request.local_cutoff {
                        recorder.stop_local(request.recording_id, at);
                    }
                    let stop = pending_stop.get_or_insert(request);
                    if welcomed {
                        send(&mut socket, stop.message()).await?;
                    }
                    continue;
                }
                if !welcomed { state.send_modify(|s| s.error = Error::Network.to_string()); continue; }
                #[cfg(all(feature = "rtc", feature = "originals"))]
                if let Control::RecordResume(id) = command {
                    let result = {
                        let snapshot = state.borrow();
                        if snapshot.resume_recording_id() != Some(id)
                            || pending_stop.as_ref().is_some_and(|stop| stop.recording_id == id)
                        {
                            Err(Error::NoActiveTake.to_string())
                        } else {
                            recorder.resume(
                                snapshot.room_take.as_ref().unwrap().clone(), clock,
                                room.credentials.room_id, room.credentials.participant_id,
                                snapshot.quality.unwrap_or(Quality::P1080), snapshot.archive.available,
                            )
                        }
                    };
                    if let Err(error) = result {
                        state.send_modify(|s| s.error = error);
                    }
                    flush_recorder(&mut socket,clock,state,advertised_archive,&mut advertised_ready,recorder).await?;
                    continue;
                }
                #[cfg(all(feature = "rtc", feature = "originals"))]
                if matches!(command,Control::SyncArchive) { mesh.refresh_sender(); continue; }
                let message = match command {
                    Control::Chat(text) => json!({"type":"chat","text":text}),
                    Control::Quality(quality) => json!({"type":"room.quality","quality":quality}),
                    Control::RecordPrepare(command_id) => json!({"type":"record.prepare","commandId":command_id}),
                    Control::RecordStop(_) => unreachable!(),
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    Control::StopLocal(..) => unreachable!(),
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    Control::RecordResume(_) => unreachable!(),
                    Control::Marker {..} if !marker_supported => continue,
                    Control::Marker {recording_id,kind,name,pressed} => {
                        // The press instant on the room clock; no network delay.
                        let local = clock.now_ms() - pressed.elapsed().as_secs_f64() * 1000.;
                        let Some(m) = clock.mapping(clock.now_ms()) else { continue; };
                        let at = m.local_ms + m.offset_ms + (local - m.local_ms) * m.drift;
                        json!({"type":"marker","recordingId":recording_id,"markerId":Uuid::new_v4(),"kind":kind.to_string(),"name":name,"at":at})
                    }
                    #[cfg(all(feature = "rtc", feature = "originals"))] Control::SyncArchive => unreachable!()
                };
                if send(&mut socket, message).await.is_err() {
                    state.send_modify(|s| s.error = "Senden nicht bestätigt. Nachricht wird nicht automatisch wiederholt.".into());
                    return Err(ConnectionError::Retry);
                }
            }
        }
    }
    }.await;
    clock.disconnected();
    publish_clock(state, clock);
    let retrying = matches!(result, Err(ConnectionError::Retry));
    #[cfg(feature = "rtc")]
    if retrying {
        if welcomed {
            mesh.signaling_lost();
        }
    } else {
        mesh.close().await;
    }
    let close = if retrying {
        Some(tokio_tungstenite::tungstenite::protocol::CloseFrame {
            code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Library(4000),
            reason: "Signaling reconnect".into(),
        })
    } else {
        None
    };
    let _ = timeout(Duration::from_secs(1), socket.close(close)).await;
    result
}

fn media_state(audio: bool, camera: bool, screen: bool) -> Value {
    json!({"type":"media","media":{"micMuted":!audio,"camMuted":!camera,"sharing":screen,"livePaused":!audio && !camera && !screen}})
}

#[cfg(test)]
mod screen_media_tests {
    #[test]
    fn screen_sharing_does_not_unmute_camera_or_microphone() {
        assert_eq!(
            super::media_state(false, false, true),
            serde_json::json!({"type":"media","media":{"micMuted":true,"camMuted":true,"sharing":true,"livePaused":false}})
        );
        assert_eq!(
            super::media_state(false, true, false)["media"]["sharing"],
            false
        );
        assert_eq!(
            super::media_state(false, false, false)["media"]["livePaused"],
            true
        );
    }
}

async fn flush_recorder(
    socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>,
    clock: &SessionClock,
    state: &watch::Sender<Snapshot>,
    archive_ready: bool,
    advertised: &mut Option<(bool, bool, String)>,
    #[cfg(all(feature = "rtc", feature = "originals"))] recorder: &mut crate::recording::Session,
) -> Result<(), ConnectionError> {
    #[cfg(all(feature = "rtc", feature = "originals"))]
    let (ready, reason) = {
        for message in recorder.flush(clock) {
            send(socket, message).await?;
        }
        let available = state.borrow().archive.available;
        state.send_modify(|s| {
            s.recorder = recorder.snapshot();
            s.resumable_take = recorder.resume_id();
        });
        recorder.readiness(clock, available)
    };
    #[cfg(not(all(feature = "rtc", feature = "originals")))]
    let (ready, reason) = {
        let _ = (clock, state);
        (false, MEDIA_UNAVAILABLE.to_string())
    };
    let next = (ready, archive_ready, reason);
    if advertised.as_ref() != Some(&next) {
        send(
            socket,
            json!({"type":"ready","ready":next.0,"archiveReady":next.1,"reason":next.2}),
        )
        .await?;
        *advertised = Some(next);
    }
    Ok(())
}

fn publish_clock(state: &watch::Sender<Snapshot>, clock: &SessionClock) {
    let mut estimate = clock.state(clock.now_ms());
    state.send_modify(|s| {
        estimate.synchronized &= s.connected;
        s.clock = estimate;
    });
}
async fn probe_clock(
    socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>,
    clock: &mut SessionClock,
    state: &watch::Sender<Snapshot>,
) -> Result<(), ConnectionError> {
    if let Some(t1) = clock.probe(clock.now_ms()) {
        send(socket, json!({"type":"clock.probe","t1":t1})).await?;
    }
    publish_clock(state, clock);
    Ok(())
}
