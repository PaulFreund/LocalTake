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
        }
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
    missed_take: Option<Uuid>,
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
            missed_take: None,
        }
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
                if active.acknowledged && active.prepared.current(clock).is_ok() {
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
        if !self.port.as_ref().is_some_and(|p| {
            p.send(Input::Prepare {
                plan: plan.clone(),
                quality,
            })
        }) {
            self.reject(take.id, "Recorderauftrag konnte nicht übernommen werden.");
            return;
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
            self.interrupt("Aufnahmebeginn ohne gültige bestätigte Vorbereitung.");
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
        let Some(active) = &mut self.active else {
            return;
        };
        if active.prepared.recording_id() != id || active.stopping || active.retired {
            return;
        }
        let plan = active
            .started
            .as_ref()
            .zip(at)
            .and_then(|(s, at)| s.stop(id, at, clock).ok());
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
        active.stopping = true;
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
            } else if let Some(take) = state.take.as_ref().filter(|take| {
                matches!(take.phase.as_str(), "recording" | "stopping" | "done")
                    && take.participants.contains(&participant_id)
                    && self.last_finished.is_none_or(|(id, _)| id != take.id)
                    && state.peers.iter().any(|peer| {
                        peer.id == participant_id
                            && peer.connected
                            && peer.recording.as_ref().is_some_and(|status| {
                                status.recording_id == Some(take.id)
                                    && matches!(status.state.as_str(), "recording" | "finalizing")
                            })
                    })
            }) {
                // The authenticated participant still advertises capture from
                // a former process, but this process owns no active plan. Only
                // retire that stale wire status; do not invent source counts,
                // completion.json, an archive inventory or a capture command.
                let status = TakeStatus {
                    recording_id: take.id,
                    state: SourceState::Partial,
                    sources: vec![],
                };
                self.restore_final_status(status.clone());
                self.missed_take = Some(take.id);
                self.status(status);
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
            "stopping" | "done" if active.started.is_some() => {
                self.stop(take.id, take.stop_at, clock)
            }
            _ => self.interrupt("Aufnahmeauftrag beendet oder Aufnahmebeginn verpasst."),
        }
    }
    fn status(&mut self, status: TakeStatus) {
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
                    source_ready: false,
                    recording_id: Some(active.prepared.recording_id()),
                    token: Some(active.prepared.token()),
                    reason: "Recorder ohne bestätigten Abschluss beendet.".into(),
                    status: Some(TakeStatus {
                        recording_id: active.prepared.recording_id(),
                        state: SourceState::Failed,
                        sources: vec![],
                    }),
                });
            }
        }
        let snapshot = self.snapshot();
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
                    self.pending.push(json!({"type":"record.ready","recordingId":active.prepared.recording_id(),"ready":true,"prepared":true}));
                } else {
                    let id = active.prepared.recording_id();
                    self.reject(
                        id,
                        "Recorder erst nach Ende der gültigen Vorbereitung bereit.",
                    );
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
                if !active.acknowledged {
                    self.reject(
                        active.prepared.recording_id(),
                        "Native Vorbereitung fehlgeschlagen oder unterbrochen.",
                    );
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
