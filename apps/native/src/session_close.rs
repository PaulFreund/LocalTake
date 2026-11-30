//! UI-owned shutdown barrier. Sending Stop is not proof that a native worker,
//! its sources, or its volatile selection clones have retired.
use std::thread::JoinHandle;
use tokio::sync::oneshot;

type Worker = JoinHandle<std::io::Result<()>>;
type Retirement = Box<dyn FnMut() -> Result<(), String>>;

#[derive(Clone, Default, Debug)]
pub(crate) struct Evidence {
    pub attached: bool,
    pub close_requested: bool,
    pub stop_sent: bool,
    pub worker_joined: bool,
    pub selections_retired: bool,
    pub retirement_attempts: u64,
    pub worker_error: Option<String>,
    pub retirement_error: Option<String>,
}

pub(crate) struct SessionClose {
    worker: Option<Worker>,
    stop: Option<oneshot::Sender<()>>,
    retire: Option<Retirement>,
    cancel: Option<Box<dyn FnOnce()>>,
    evidence: Evidence,
}
impl SessionClose {
    pub(crate) fn new(
        stop: oneshot::Sender<()>,
        retire: impl FnMut() -> Result<(), String> + 'static,
    ) -> Self {
        Self {
            worker: None,
            stop: Some(stop),
            retire: Some(Box::new(retire)),
            cancel: None,
            evidence: Evidence::default(),
        }
    }
    /// Standalone screen-picker/preview windows have no session worker.
    #[allow(dead_code)]
    pub(crate) fn without_session() -> Self {
        Self {
            worker: None,
            stop: None,
            retire: None,
            cancel: None,
            evidence: Evidence {
                attached: true,
                worker_joined: true,
                selections_retired: true,
                ..Evidence::default()
            },
        }
    }
    pub(crate) fn attach(&mut self, worker: Worker) {
        assert!(!self.evidence.attached && self.worker.is_none());
        self.evidence.attached = true;
        self.worker = Some(worker);
    }
    /// Main-thread setup only. Cancel bounded factory waits before sending Stop
    /// or entering the worker join barrier; this hook never performs a join.
    pub(crate) fn cancel_before_stop(&mut self, cancel: impl FnOnce() + 'static) {
        assert!(!self.evidence.close_requested && self.cancel.is_none());
        self.cancel = Some(Box::new(cancel));
    }
    /// Setup failed before any worker was spawned/attached. This is distinct
    /// from an early close request, which must keep waiting for attachment.
    pub(crate) fn cancel_before_attach(&mut self) {
        assert!(!self.evidence.attached && self.worker.is_none());
        self.evidence.attached = true;
        self.evidence.worker_joined = true;
    }
    pub(crate) fn request(&mut self) {
        self.evidence.close_requested = true;
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        if let Some(stop) = self.stop.take() {
            // A dropped receiver still requires the actual worker join.
            self.evidence.stop_sent = stop.send(()).is_ok();
        }
    }
    /// Only join a finished thread here, so the normal UI keeps pumping while
    /// COM/capture/Recorder owners finish on their actual worker threads.
    pub(crate) fn poll(&mut self) -> bool {
        if !self.evidence.close_requested || !self.evidence.attached {
            return false;
        }
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            self.join_worker();
        }
        if !self.evidence.worker_joined {
            return false;
        }
        if !self.evidence.selections_retired {
            self.evidence.retirement_attempts += 1;
            match self.retire.as_mut().expect("retirement owner")() {
                Ok(()) => {
                    self.retire.take();
                    self.evidence.selections_retired = true;
                    self.evidence.retirement_error = None;
                }
                Err(error) => self.evidence.retirement_error = Some(error),
            }
        }
        self.evidence.selections_retired
    }
    fn join_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.evidence.worker_error = match worker.join() {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error.to_string()),
                Err(_) => Some("Native session thread failed".into()),
            };
            self.evidence.worker_joined = true;
        }
    }
    pub(crate) fn evidence(&self) -> Evidence {
        self.evidence.clone()
    }
    pub(crate) fn result(&self) -> Result<(), String> {
        if !self.evidence.selections_retired {
            return Err("Native Session oder Quellenfreigabe noch nicht beendet.".into());
        }
        self.evidence.worker_error.clone().map_or(Ok(()), Err)
    }
}
impl Drop for SessionClose {
    fn drop(&mut self) {
        self.request();
        // ScreenUi normally reaches poll=true while pumping, and also pumps in
        // its exceptional-exit fallback before this final ownership fallback.
        self.join_worker();
    }
}

#[cfg(test)]
#[path = "../../../tests/windows-session-close/owner_tests.rs"]
mod tests;
