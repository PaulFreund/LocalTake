//! One recorder owner, one pending Start and one terminal Stop. No SDK handle
//! or Main-bound factory crosses this channel; notifications contain no media.
use super::*;
use localtake_native_core::recording::{Phase as RecorderPhase, RecorderSnapshot};
use tokio::sync::watch;

mod io;

pub(super) struct State {
    pub(super) start: Option<StartedTake>,
    accepted: Option<StartedTake>,
    pub(super) close: bool,
    pub(super) ended: bool,
}
#[derive(Clone)]
pub(in crate::ios_screen) struct Update {
    pub(in crate::ios_screen) snapshot: RecorderSnapshot,
    pub(in crate::ios_screen) report: Option<media_take::Result<Report>>,
}
pub(super) struct Shared {
    pub(super) prepared: PreparedTake,
    archive: Arc<Archive>,
    participant_name: String,
    pub(super) state: Mutex<State>,
    pub(super) stop: Arc<Mutex<Option<StoppedTake>>>,
    scope: Scope,
    pub(super) updates: watch::Sender<Update>,
    wake: Wake,
}
pub(in crate::ios_screen) struct Recorder(pub(super) Arc<Shared>);
impl Shared {
    pub(super) fn close(&self) {
        let changed = {
            let mut state = self.state.lock().unwrap();
            if state.close || state.ended {
                false
            } else {
                state.close = true;
                true
            }
        };
        if changed {
            self.scope.request_close();
            (self.wake)();
        }
    }
    pub(super) fn publish(&self, phase: RecorderPhase, take: &Take<impl Backend>) {
        let report = take.report.clone();
        {
            let mut state = self.state.lock().unwrap();
            state.close |= take.closing;
            state.ended |= report.is_some();
        }
        let source = take.status();
        let next = Update {
            snapshot: RecorderSnapshot {
                phase,
                // Proposed timing and a prepared store cannot qualify capture.
                source_ready: false,
                recording_id: Some(self.prepared.recording_id()),
                token: Some(self.prepared.token()),
                status: (phase != RecorderPhase::Prepared).then(|| {
                    localtake_native_core::recording::TakeStatus {
                        recording_id: self.prepared.recording_id(),
                        state: source.state,
                        sources: vec![source.clone()],
                    }
                }),
                reason: source.error.unwrap_or_default(),
                ..Default::default()
            },
            report,
        };
        self.updates.send_if_modified(|old| {
            if old.snapshot.phase == next.snapshot.phase
                && old.snapshot.status == next.snapshot.status
                && old.snapshot.reason == next.snapshot.reason
                && old.report.is_some() == next.report.is_some()
            {
                false
            } else {
                *old = next;
                true
            }
        });
    }
}
impl Recorder {
    pub(super) fn new<B: Backend>(take: &Take<B>, scope: Scope, wake: Wake) -> Self {
        let prepared = take.prepared.clone();
        let update = Update {
            snapshot: RecorderSnapshot {
                phase: RecorderPhase::Prepared,
                source_ready: false,
                recording_id: Some(prepared.recording_id()),
                token: Some(prepared.token()),
                reason: take.status().error.unwrap_or_default(),
                ..Default::default()
            },
            report: None,
        };
        Self(Arc::new(Shared {
            prepared,
            archive: take.archive.clone(),
            participant_name: take.spec.participant_name.clone(),
            state: Mutex::new(State {
                start: None,
                accepted: None,
                close: false,
                ended: false,
            }),
            stop: take.stop.clone(),
            scope,
            updates: watch::channel(update).0,
            wake,
        }))
    }
    /// Admission only; Main's progress confirms the actual start or failure.
    pub(in crate::ios_screen) fn start(&self, start: StartedTake) -> Result<()> {
        if start.prepared().token() != self.0.prepared.token()
            || start.prepared().origin() != self.0.prepared.origin()
        {
            return Err(Error::State);
        }
        {
            let mut state = self.0.state.lock().unwrap();
            if state.accepted.is_some() || state.close || state.ended {
                return Err(Error::State);
            }
            state.accepted = Some(start.clone());
            state.start = Some(start);
        }
        (self.0.wake)();
        Ok(())
    }
    pub(in crate::ios_screen) fn stop(&self, stop: StoppedTake) -> Result<()> {
        let valid = {
            let mut state = self.0.state.lock().unwrap();
            if state.close || state.ended {
                return Err(Error::State);
            }
            let valid = state.accepted.as_ref().is_some_and(|start| {
                start.prepared().token() == stop.started().prepared().token()
                    && start.prepared().origin() == stop.started().prepared().origin()
                    && start.local_start_ms() == stop.started().local_start_ms()
                    && start.server_start_ms() == stop.started().server_start_ms()
            });
            // Publish into the consumer's actual Stop cell before a room/Main
            // close can revoke admission and let the ordered consumer finish.
            *self.0.stop.lock().unwrap() = valid.then_some(stop);
            state.close = true;
            valid
        };
        self.0.scope.request_close();
        (self.0.wake)();
        if valid { Ok(()) } else { Err(Error::State) }
    }
    pub(in crate::ios_screen) fn request_close(&self) {
        self.0.close();
    }
    pub(in crate::ios_screen) fn updates(&self) -> watch::Receiver<Update> {
        self.0.updates.subscribe()
    }
    pub(in crate::ios_screen) async fn close(&self) -> media_take::Result<Report> {
        self.request_close();
        let mut updates = self.updates();
        loop {
            if let Some(report) = updates.borrow_and_update().report.clone() {
                return report;
            }
            updates
                .changed()
                .await
                .map_err(|_| media_take::Error::Thread)?;
        }
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.request_close();
    }
}
