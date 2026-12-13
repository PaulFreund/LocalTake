//! Narrow, room-owned recorder channel. The optional OS/source adapter lives
//! outside the signaling actor; its real shutdown retains room/profile leases.
use crate::{
    PreparedTake, Quality, RecorderTake, RoomState, SavedRoom, SessionClock, StartedTake,
    StoppedTake, Store,
    originals::{Archive, MeasuredClock, SourceState, SourceStatus},
    store::IdentityLease,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::VecDeque, future::Future, sync::Arc, time::Instant};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Unavailable,
    Idle,
    Preparing,
    Prepared,
    Recording,
    Finalizing,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TakeStatus {
    pub recording_id: Uuid,
    pub state: SourceState,
    pub sources: Vec<SourceStatus>,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderSnapshot {
    pub phase: Phase,
    pub source_ready: bool,
    pub recording_id: Option<Uuid>,
    pub token: Option<Uuid>,
    pub status: Option<TakeStatus>,
    pub reason: String,
    /// Local device menu lookup during an exclusive camera handover.
    #[serde(skip)]
    pub previous_camera_id: Option<Arc<str>>,
    #[serde(skip)]
    pub camera_gap_since: Option<Instant>,
}

/// Constructed by the room owner, not deserialized from a saved recording.
/// Keep the adapter's source/worker children owned and joined before returning.
pub struct Scope {
    pub room_id: Uuid,
    pub participant_id: Uuid,
    pub participant_name: String,
    pub origin: Instant,
    /// Live media needs no original directory. Only a selected, opened archive
    /// permits original preparation; room/profile leases remain mandatory.
    pub archive: Option<Arc<Archive>>,
    pub camera: crate::live::Camera,
    /// Independent encoded Screen capability; no native producer is implied.
    pub screen: crate::live::Screen,
    pub audio: crate::live_audio::Audio,
    lease: Arc<IdentityLease>,
    store: Arc<Store>,
}
pub enum Input {
    Prepare {
        plan: PreparedTake,
        quality: Quality,
    },
    Start(StartedTake),
    Stop(StoppedTake),
    /// Optional measured metadata; no OS handles, media or blocking file work.
    Clock(MeasuredClock),
    Interrupt(String),
}
pub struct Io {
    pub commands: mpsc::Receiver<Input>,
    pub shutdown: watch::Receiver<bool>,
    pub updates: watch::Sender<RecorderSnapshot>,
}
pub type Factory = Arc<dyn Fn(Scope) -> Recorder + Send + Sync>;
pub struct Recorder {
    commands: mpsc::Sender<Input>,
    shutdown: watch::Sender<bool>,
    updates: watch::Receiver<RecorderSnapshot>,
    task: Option<tokio::task::JoinHandle<()>>,
    ended: bool,
    supports_resume: bool,
}
impl Scope {
    pub(crate) fn new(
        room: &SavedRoom,
        origin: Instant,
        archive: Option<Arc<Archive>>,
        lease: Arc<IdentityLease>,
        store: Arc<Store>,
    ) -> Self {
        Self {
            room_id: room.credentials.room_id,
            participant_id: room.credentials.participant_id,
            participant_name: room.name.clone(),
            origin,
            archive,
            camera: crate::live::Camera::default(),
            screen: crate::live::Screen::default(),
            audio: crate::live_audio::Audio::default(),
            lease,
            store,
        }
    }
}
impl Recorder {
    pub fn spawn<F, R>(scope: Scope, run: F) -> Self
    where
        F: FnOnce(Scope, Io) -> R + Send + 'static,
        R: Future<Output = ()> + Send + 'static,
    {
        let (commands, inputs) = mpsc::channel(4);
        let (shutdown, stopped) = watch::channel(false);
        let (updates, snapshots) = watch::channel(RecorderSnapshot::default());
        let task = tokio::spawn(async move {
            // The wrapper holds these independently of adapter field/drop order.
            let lease = scope.lease.clone();
            let store = scope.store.clone();
            let archive = scope.archive.clone();
            run(
                scope,
                Io {
                    commands: inputs,
                    shutdown: stopped,
                    updates,
                },
            )
            .await;
            drop(archive);
            drop(store);
            drop(lease);
        });
        Self {
            commands,
            shutdown,
            updates: snapshots,
            task: Some(task),
            ended: false,
            supports_resume: false,
        }
    }
    /// Opt in only when the adapter can append to a verified predecessor disk
    /// manifest and can start fresh tracks on a resumed plan.
    pub fn with_take_resume(mut self) -> Self {
        self.supports_resume = true;
        self
    }
    fn send(&self, input: Input) -> bool {
        if self.commands.try_send(input).is_ok() {
            true
        } else {
            self.shutdown.send_replace(true);
            false
        }
    }
    fn snapshot(&self) -> RecorderSnapshot {
        self.updates.borrow().clone()
    }
    fn observe_clock(&self, sample: MeasuredClock) -> bool {
        // Only publish into an empty channel. At most one optional snapshot
        // can be queued, leaving the other three slots for actual controls.
        // Missing optional metadata must never trigger recorder shutdown.
        self.alive()
            && self.commands.capacity() == self.commands.max_capacity()
            && self.commands.try_send(Input::Clock(sample)).is_ok()
    }
    fn alive(&self) -> bool {
        !self.ended
            && self.task.as_ref().is_some_and(|t| !t.is_finished())
            && !self.commands.is_closed()
            && !*self.shutdown.borrow()
    }
    async fn changed(&mut self) {
        if self.ended {
            return std::future::pending().await;
        }
        let Some(task) = &mut self.task else {
            self.ended = true;
            return;
        };
        tokio::select! {
            result = self.updates.changed() => {
                if result.is_err() { self.ended=true; self.shutdown(); }
            }
            _ = task => { self.task.take(); self.ended=true; }
        }
    }
    fn shutdown(&self) {
        self.shutdown.send_replace(true);
    }
    async fn close(&mut self) {
        self.shutdown();
        if let Some(task) = &mut self.task {
            let _ = task.await;
        }
        self.task.take();
        self.ended = true;
    }
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
impl Drop for Recorder {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct Active {
    prepared: PreparedTake,
    take: RecorderTake,
    started: Option<StartedTake>,
    acknowledged: bool,
    stopping: bool,
    retired: bool,
    last_clock_ms: Option<f64>,
}
pub(crate) struct Session {
    port: Option<Recorder>,
    active: Option<Active>,
    recent: VecDeque<Uuid>,
    epoch: Option<String>,
    last_status_epoch: Option<String>,
    last_finished: Option<(Uuid, Uuid)>,
    last_wire: Option<String>,
    pending: Vec<Value>,
    failure: Option<RecorderSnapshot>,
    restored_status: Option<TakeStatus>,
    archive: Option<Arc<Archive>>,
    missed_take: Option<Uuid>,
    resume_take: Option<Uuid>,
    unstarted_resume: Option<Uuid>,
}
impl Session {
    pub(crate) fn new(port: Option<Recorder>) -> Self {
        Self {
            port,
            active: None,
            recent: VecDeque::new(),
            epoch: None,
            last_status_epoch: None,
            last_finished: None,
            last_wire: None,
            pending: vec![],
            failure: None,
            restored_status: None,
            archive: None,
            missed_take: None,
            resume_take: None,
            unstarted_resume: None,
        }
    }
    pub(crate) fn set_archive(&mut self, archive: Option<Arc<Archive>>) {
        self.archive = archive;
    }
    /// An actual joined predecessor from this authenticated room/identity. This
    /// restores only its wire completion, never a capture plan or readiness bit.
    pub(crate) fn restore_final_status(&mut self, status: TakeStatus) {
        if status.recording_id.is_nil()
            || !matches!(
                status.state,
                SourceState::Saved | SourceState::Partial | SourceState::Failed
            )
        {
            return;
        }
        if self.recent.len() == 32 {
            self.recent.pop_front();
        }
        self.recent.push_back(status.recording_id);
        self.restored_status = Some(status);
    }
    pub(crate) fn snapshot(&self) -> RecorderSnapshot {
        let mut snapshot = self.failure.clone().unwrap_or_else(|| {
            let mut snapshot = self
                .port
                .as_ref()
                .map_or_else(RecorderSnapshot::default, Recorder::snapshot);
            snapshot.source_ready &= self.port.as_ref().is_some_and(Recorder::alive);
            snapshot
        });
        if self.unstarted_resume.is_some() && self.unstarted_resume == snapshot.token {
            snapshot.status = None;
            snapshot.token = None;
        }
        if self.active.is_none()
            && let Some(status) = self
                .restored_status
                .as_ref()
                .filter(|status| self.missed_take == Some(status.recording_id))
        {
            snapshot.phase = Phase::Finished;
            snapshot.recording_id = Some(status.recording_id);
            snapshot.token = None;
            snapshot.status = Some(status.clone());
            snapshot.reason = "Die lokale Aufnahme wurde durch den Programmneustart unterbrochen. Gesicherte Originale bleiben im Archiv; ungesicherte Enden können fehlen.".into();
        }
        snapshot
    }
    pub(crate) fn resume_id(&self) -> Option<Uuid> {
        self.resume_take
            .filter(|_| self.active.is_none() && self.port.as_ref().is_some_and(Recorder::alive))
    }
    pub(crate) async fn changed(&mut self) {
        match &mut self.port {
            Some(port) => port.changed().await,
            None => std::future::pending().await,
        }
    }
    pub(crate) fn readiness(
        &self,
        clock: &SessionClock,
        archive_available: bool,
    ) -> (bool, String) {
        let Some(port) = &self.port else {
            return (false, crate::session::MEDIA_UNAVAILABLE.into());
        };
        let snapshot = self.snapshot();
        let reason = if !archive_available {
            "Originalablage nicht verfügbar."
        } else if !port.alive() || !snapshot.source_ready {
            "Native Quelle nicht bereit."
        } else if self.active.is_some() || !matches!(snapshot.phase, Phase::Idle | Phase::Finished)
        {
            "Recorder ist noch beschäftigt."
        } else if clock.mapping(clock.now_ms()).is_none() {
            "Aktuelle Raumzeit wird gemessen."
        } else {
            return (true, String::new());
        };
        (false, reason.into())
    }
    fn reject(&mut self, id: Uuid, reason: &str) {
        let reason = reason.chars().take(190).collect::<String>();
        self.pending
            .push(json!({"type":"record.ready","recordingId":id,"ready":false,"reason":reason}));
    }
    pub(crate) fn prepare(
        &mut self,
        take: RecorderTake,
        clock: &SessionClock,
        room_id: Uuid,
        participant_id: Uuid,
        quality: Quality,
        available: bool,
    ) {
        if let Some(active) = &self.active {
            if active.take == take && !active.retired {
                if !active.prepared.resumed()
                    && active.acknowledged
                    && active.prepared.current(clock).is_ok()
                {
                    self.pending.push(json!({"type":"record.ready","recordingId":take.id,"ready":true,"prepared":true}));
                }
            } else {
                self.reject(take.id, "Ein anderer Recorderauftrag ist noch aktiv.");
            }
            return;
        }
        if self.recent.contains(&take.id) {
            self.reject(take.id, "Dieser Take wurde bereits beendet.");
            return;
        }
        let (ready, reason) = self.readiness(clock, available);
        if !ready {
            self.reject(take.id, &reason);
            return;
        }
        let plan = match clock.prepare_take(room_id, participant_id, take.clone()) {
            Ok(plan) => plan,
            Err(error) => {
                self.reject(take.id, &error.to_string());
                return;
            }
        };
        if let Err(reason) = self.admit(take.clone(), plan, quality) {
            self.reject(take.id, reason);
        }
    }
    pub(crate) fn resume(
        &mut self,
        take: RecorderTake,
        clock: &SessionClock,
        room_id: Uuid,
        participant_id: Uuid,
        quality: Quality,
        available: bool,
    ) -> Result<(), String> {
        if self.resume_id() != Some(take.id) {
            return Err("Der bestätigte laufende Take ist nicht mehr verfügbar.".into());
        }
        let (ready, reason) = self.readiness(clock, available);
        if !ready {
            return Err(reason);
        }
        let plan = clock
            .resume_take(room_id, participant_id, take.clone())
            .map_err(|error| error.to_string())?;
        self.admit(take, plan, quality).map_err(str::to_owned)
    }
    fn admit(
        &mut self,
        take: RecorderTake,
        plan: PreparedTake,
        quality: Quality,
    ) -> Result<(), &'static str> {
        if !self.port.as_ref().is_some_and(|p| {
            p.send(Input::Prepare {
                plan: plan.clone(),
                quality,
            })
        }) {
            return Err("Recorderauftrag konnte nicht übernommen werden.");
        }
        self.missed_take = None;
        self.active = Some(Active {
            prepared: plan,
            take,
            started: None,
            acknowledged: false,
            stopping: false,
            retired: false,
            last_clock_ms: None,
        });
        Ok(())
    }
    pub(crate) fn start(&mut self, take: RecorderTake, clock: &SessionClock) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.prepared.recording_id() != take.id || active.retired || active.stopping {
            return;
        }
        if let Some(started) = &active.started {
            if take.start_at != Some(started.server_start_ms()) {
                self.interrupt("Widersprüchlicher Aufnahmebeginn.");
            }
            return;
        }
        if !active.acknowledged {
            if !active.prepared.resumed() {
                self.interrupt("Aufnahmebeginn ohne gültige bestätigte Vorbereitung.");
            }
            return;
        }
        let plan = match active.prepared.start(&take, clock) {
            Ok(plan) => plan,
            Err(error) => {
                self.interrupt(&format!("Aufnahmebeginn abgelehnt: {error}"));
                return;
            }
        };
        if !self
            .port
            .as_ref()
            .is_some_and(|p| p.send(Input::Start(plan.clone())))
        {
            self.interrupt("Aufnahmebeginn konnte nicht übernommen werden.");
            return;
        }
        active.started = Some(plan);
        self.status(TakeStatus {
            recording_id: take.id,
            state: SourceState::Recording,
            sources: vec![],
        });
    }
    pub(crate) fn stop(&mut self, id: Uuid, at: Option<f64>, clock: &SessionClock) {
        self.resume_take = self.resume_take.filter(|take| *take != id);
        let Some(active) = &mut self.active else {
            return;
        };
        if active.prepared.recording_id() != id || active.stopping || active.retired {
            return;
        }
        if active.prepared.resumed() && active.started.is_none() {
            self.retire_interrupted(id, true);
            self.interrupt("Der gemeinsame Stopp hat die Wiederaufnahme beendet.");
            return;
        }
        let plan = active
            .started
            .as_ref()
            .zip(at)
            .and_then(|(s, at)| s.stop(id, at, clock).ok());
        self.apply_stop(id, plan);
    }
    pub(crate) fn stop_local(&mut self, id: Uuid, at: Instant) {
        let Some(active) = &self.active else {
            return;
        };
        if active.prepared.recording_id() != id || active.stopping || active.retired {
            return;
        }
        let plan = active
            .started
            .as_ref()
            .and_then(|s| s.stop_source_at(at).ok());
        self.apply_stop(id, plan);
    }
    fn apply_stop(&mut self, id: Uuid, plan: Option<StoppedTake>) {
        let Some(plan) = plan else {
            self.interrupt("Vorbereitung abgebrochen oder Aufnahmeende nicht belegt.");
            return;
        };
        if !self
            .port
            .as_ref()
            .is_some_and(|p| p.send(Input::Stop(plan)))
        {
            self.interrupt("Aufnahmeende konnte nicht übernommen werden.");
            return;
        }
        if let Some(active) = &mut self.active {
            active.stopping = true;
        }
        self.status(TakeStatus {
            recording_id: id,
            state: SourceState::Finalizing,
            sources: vec![],
        });
    }
    pub(crate) fn interrupt(&mut self, reason: &str) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.retired {
            return;
        }
        active.retired = true;
        active.stopping = true;
        if let Some(port) = &self.port {
            port.send(Input::Interrupt(reason.into()));
        }
    }
    pub(crate) fn disconnected(&mut self) {
        if self.active.as_ref().is_some_and(|a| a.started.is_none()) {
            self.interrupt("Vorbereitung durch Signalisierungsabbruch unterbrochen.");
        }
        self.pending.clear();
        self.resume_take = None;
        self.last_wire = None;
    }
    pub(crate) fn connected(&mut self) {
        self.last_wire = None;
    }
    pub(crate) fn reconcile(
        &mut self,
        state: &RoomState,
        clock: &SessionClock,
        participant_id: Uuid,
    ) {
        self.epoch = clock.state(clock.now_ms()).epoch;
        let interrupted = state
            .take
            .as_ref()
            .filter(|take| {
                matches!(take.phase.as_str(), "recording" | "stopping" | "done")
                    && take.participants.contains(&participant_id)
                    && self.last_finished.is_none_or(|(id, _)| id != take.id)
            })
            .filter(|take| !take.excluded.contains_key(&participant_id))
            .and_then(|take| {
                let peer = state
                    .peers
                    .iter()
                    .find(|peer| peer.id == participant_id && peer.connected)?;
                let reported = peer
                    .recording
                    .as_ref()
                    .filter(|previous| previous.recording_id == Some(take.id));
                match reported {
                    Some(previous)
                        if matches!(previous.state.as_str(), "recording" | "finalizing") =>
                    {
                        Some((take, Some(previous.state.as_str())))
                    }
                    None if (matches!(take.phase.as_str(), "recording" | "stopping")
                        || (take.phase == "done" && take.stop_at.is_some()))
                        && take.ready.contains(&participant_id)
                        && take.start_at.is_some() =>
                    {
                        Some((take, None))
                    }
                    _ => None,
                }
            });
        let local_evidence = interrupted.and_then(|(take, previous)| {
            if self.active.is_none()
                && !self.recent.contains(&take.id)
                && previous != Some("finalizing")
            {
                self.archive
                    .as_ref()?
                    .interrupted_capture(state.room_id, participant_id, take)
            } else {
                None
            }
        });
        let already_resuming = interrupted.is_some_and(|(take, _)| {
            self.active.as_ref().is_some_and(|active| {
                active.prepared.resumed() && active.prepared.recording_id() == take.id
            })
        });
        self.resume_take = interrupted
            .filter(|(take, previous)| {
                self.port
                    .as_ref()
                    .is_some_and(|port| port.supports_resume && port.alive())
                    && *previous != Some("finalizing")
                    && (local_evidence == Some(true) || already_resuming)
                    && take.phase == "recording"
                    && take.start_at.is_some()
                    && take.stop_at.is_none()
                    && take.participants.iter().all(|id| take.ready.contains(id))
                    && !take.excluded.contains_key(&participant_id)
                    && !self.recent.contains(&take.id)
            })
            .map(|(take, _)| take.id);
        let Some(active) = &self.active else {
            if let Some(status) = self
                .restored_status
                .as_ref()
                .filter(|status| {
                    state
                        .take
                        .as_ref()
                        .is_some_and(|take| take.id == status.recording_id)
                })
                .cloned()
            {
                self.status(status);
            } else if let Some((take, previous)) = interrupted
                && self.resume_take != Some(take.id)
            {
                self.retire_interrupted(take.id, previous.is_some() || local_evidence.is_some());
            }
            if let Some(take) = state
                .take
                .as_ref()
                .filter(|t| t.phase == "preparing" && self.recent.contains(&t.id))
            {
                self.reject(take.id, "Diese Vorbereitung wurde bereits unterbrochen.");
            }
            return;
        };
        if self.epoch.as_deref() != Some(&active.prepared.clock().epoch) {
            self.interrupt(
                "Koordinator-Zeitbasis gewechselt. Gesicherter Teilbestand bleibt erhalten.",
            );
            return;
        }
        let Some(take) = state
            .take
            .as_ref()
            .filter(|t| t.id == active.prepared.recording_id())
        else {
            self.interrupt("Aufnahmeauftrag im wiederverbundenen Raum fehlt.");
            return;
        };
        if let Some(reason) = take.excluded.get(&participant_id) {
            self.interrupt(reason);
            return;
        }
        match take.phase.as_str() {
            "preparing" if active.started.is_none() => {}
            "recording" if active.started.is_some() => {}
            "recording"
                if active.prepared.resumed()
                    && self.resume_take == Some(take.id)
                    && take.command_id == active.take.command_id
                    && take.created_at == active.take.created_at
                    && take.start_at == active.take.start_at => {}
            "stopping" | "done" if active.started.is_some() => {
                self.stop(take.id, take.stop_at, clock)
            }
            "stopping" | "done" if active.prepared.resumed() => {
                self.stop(take.id, take.stop_at, clock)
            }
            _ => self.interrupt("Aufnahmeauftrag beendet oder Aufnahmebeginn verpasst."),
        }
    }
    fn retire_interrupted(&mut self, id: Uuid, partial: bool) {
        // A stale wire report proves neither media counts nor a disk completion.
        let status = TakeStatus {
            recording_id: id,
            state: if partial {
                SourceState::Partial
            } else {
                SourceState::Failed
            },
            sources: vec![],
        };
        self.restore_final_status(status.clone());
        self.missed_take = Some(id);
        self.status(status);
    }
    fn status(&mut self, mut status: TakeStatus) {
        for source in &mut status.sources {
            source.label = match source.kind {
                crate::originals::Kind::Audio => "Mikrofon",
                crate::originals::Kind::Video => "Kamera",
                crate::originals::Kind::Screen => "Bildschirm",
            }
            .into();
            if source.error.is_some() {
                source.error = Some("Aufnahmequelle unterbrochen.".into());
            }
            if source.warning.is_some() {
                source.warning = Some("Aufnahmequelle mit Warnung.".into());
            }
        }
        let wire = json!({"type":"record.status","status":status});
        let fingerprint = wire.to_string();
        if self.last_wire.as_ref() != Some(&fingerprint) {
            self.pending.push(wire);
            self.last_wire = Some(fingerprint);
        }
    }
    pub(crate) fn flush(&mut self, clock: &SessionClock) -> Vec<Value> {
        if self
            .port
            .as_ref()
            .is_some_and(|p| p.ended && p.snapshot().phase != Phase::Finished)
        {
            if let Some(active) = &self.active {
                self.failure = Some(RecorderSnapshot {
                    phase: Phase::Finished,
                    recording_id: Some(active.prepared.recording_id()),
                    token: Some(active.prepared.token()),
                    reason: "Recorder ohne bestätigten Abschluss beendet.".into(),
                    status: Some(TakeStatus {
                        recording_id: active.prepared.recording_id(),
                        state: SourceState::Failed,
                        sources: vec![],
                    }),
                    ..Default::default()
                });
            }
        }
        let snapshot = self.snapshot();
        let mut resume_start = None;
        if let Some(active) = &mut self.active {
            let matches = snapshot.token == Some(active.prepared.token())
                && snapshot.recording_id == Some(active.prepared.recording_id());
            if matches
                && snapshot.phase == Phase::Prepared
                && !active.acknowledged
                && !active.retired
            {
                if snapshot.source_ready && active.prepared.current(clock).is_ok() {
                    active.acknowledged = true;
                    if active.prepared.resumed() {
                        resume_start = Some(active.take.clone());
                    } else {
                        self.pending.push(json!({"type":"record.ready","recordingId":active.prepared.recording_id(),"ready":true,"prepared":true}));
                    }
                } else {
                    if !active.prepared.resumed() {
                        let id = active.prepared.recording_id();
                        self.reject(
                            id,
                            "Recorder erst nach Ende der gültigen Vorbereitung bereit.",
                        );
                    }
                    self.interrupt("Vorbereitung nicht mehr aktuell.");
                }
            }
            if matches
                && snapshot.phase == Phase::Finished
                && snapshot.status.as_ref().is_some_and(|s| {
                    matches!(
                        s.state,
                        SourceState::Saved | SourceState::Partial | SourceState::Failed
                    )
                })
            {
                let active = self.active.take().unwrap();
                if active.prepared.resumed() && active.started.is_none() {
                    self.unstarted_resume = Some(active.prepared.token());
                    return std::mem::take(&mut self.pending);
                }
                if active.started.is_none() {
                    let reason = if snapshot.reason.is_empty() {
                        "Native Vorbereitung fehlgeschlagen oder unterbrochen."
                    } else {
                        &snapshot.reason
                    };
                    self.reject(active.prepared.recording_id(), reason);
                }
                if self.recent.len() == 32 {
                    self.recent.pop_front();
                }
                self.recent.push_back(active.prepared.recording_id());
                self.last_status_epoch = Some(active.prepared.clock().epoch.clone());
                self.last_finished =
                    Some((active.prepared.recording_id(), active.prepared.token()));
            }
        }
        if let Some(take) = resume_start {
            self.start(take, clock);
        }
        if let Some(status) = snapshot.status {
            let expected = self
                .active
                .as_ref()
                .map(|a| (a.prepared.recording_id(), a.prepared.token()))
                .or(self.last_finished);
            let bound = expected.is_some_and(|(id, token)| {
                status.recording_id == id
                    && snapshot.recording_id == Some(id)
                    && snapshot.token == Some(token)
            });
            let epoch = self
                .active
                .as_ref()
                .map(|a| a.prepared.clock().epoch.as_str())
                .or(self.last_status_epoch.as_deref());
            if bound && epoch == self.epoch.as_deref() {
                self.status(status);
            }
        }
        self.observe_clock(clock, clock.now_ms());
        std::mem::take(&mut self.pending)
    }
    fn observe_clock(&mut self, clock: &SessionClock, now: f64) {
        let snapshot = self.snapshot();
        let Some(active) = &mut self.active else {
            return;
        };
        let Some(started) = &active.started else {
            return;
        };
        if active.stopping
            || active.retired
            || !active.acknowledged
            || snapshot.phase != Phase::Recording
            || snapshot.token != Some(active.prepared.token())
            || snapshot.recording_id != Some(active.prepared.recording_id())
            || now < started.local_start_ms()
            || active
                .last_clock_ms
                .is_some_and(|last| now < last || now - last < 10_000.)
        {
            return;
        }
        let Some(sample) = active.prepared.measured_clock(clock, now) else {
            return;
        };
        if self.port.as_ref().is_some_and(|p| p.observe_clock(sample)) {
            active.last_clock_ms = Some(now);
        }
    }
    pub(crate) fn shutdown(&self) {
        if let Some(port) = &self.port {
            port.shutdown();
        }
    }
    pub(crate) async fn close(&mut self, clock: &SessionClock) {
        if let Some(port) = &mut self.port {
            port.close().await;
        }
        let _ = self.flush(clock);
    }
}
