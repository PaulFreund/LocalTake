//! Shared owner for one offline file operation. The actor admits one enum arm;
//! profile/archive and a saved real join survive cancellation of async waits.
use crate::{
    Snapshot, Store,
    export_session::Summary,
    originals::{Archive, OriginalError, Result, WebArchiveFileCheck, WebArchiveOriginalCheck},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{oneshot, watch};

pub(crate) struct Owned<T: Clone + Send + 'static> {
    cancel: Arc<AtomicBool>,
    done: oneshot::Receiver<()>,
    thread: Option<std::thread::JoinHandle<Result<T>>>,
    joining: Option<tokio::task::JoinHandle<Result<T>>>,
    result: Option<Result<T>>,
}
impl<T: Clone + Send + 'static> Owned<T> {
    pub(crate) fn spawn(
        archive: Arc<Archive>,
        profile: Arc<Store>,
        run: impl FnOnce(&Archive, &AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        Self::spawn_owned(archive, profile, move |archive, _, cancelled| {
            run(archive, cancelled)
        })
    }
    /// Profile metadata has the same real-thread ownership as archive work.
    /// Additional identity/archive leases remain explicit owned guards.
    pub(crate) fn spawn_profile<G: Send + 'static>(
        profile: Arc<Store>,
        guards: G,
        run: impl FnOnce(&Store, &AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        Self::spawn_owned(guards, profile, move |_, profile, cancelled| {
            run(profile, cancelled)
        })
    }
    fn spawn_owned<G: Send + 'static>(
        guards: G,
        profile: Arc<Store>,
        run: impl FnOnce(&G, &Store, &AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let (done, ready) = oneshot::channel();
        let thread = std::thread::Builder::new()
            .name("localtake-file".into())
            .spawn(move || {
                struct Done(Option<oneshot::Sender<()>>);
                impl Drop for Done {
                    fn drop(&mut self) {
                        if let Some(tx) = self.0.take() {
                            let _ = tx.send(());
                        }
                    }
                }
                let _done = Done(Some(done));
                run(&guards, &profile, &stopped)
            })
            .map_err(|_| OriginalError::Storage)?;
        Ok(Self {
            cancel,
            done: ready,
            thread: Some(thread),
            joining: None,
            result: None,
        })
    }
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub(crate) async fn wait(&mut self) -> Result<T> {
        if let Some(result) = &self.result {
            return result.clone();
        }
        if self.joining.is_none() {
            let _ = (&mut self.done).await;
            let thread = self.thread.take().ok_or(OriginalError::Storage)?;
            self.joining = Some(tokio::task::spawn_blocking(move || {
                thread.join().unwrap_or(Err(OriginalError::Storage))
            }));
        }
        let result = self
            .joining
            .as_mut()
            .ok_or(OriginalError::Storage)?
            .await
            .unwrap_or(Err(OriginalError::Storage));
        self.joining.take();
        self.result = Some(result.clone());
        result
    }
}
impl<T: Clone + Send + 'static> Drop for Owned<T> {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
pub(crate) enum Job {
    Export(Owned<Summary>),
    WebCheck(Owned<WebArchiveFileCheck>),
    WebOriginalCheck(Owned<WebArchiveOriginalCheck>),
    OriginalRepair(Owned<crate::OriginalRepairResult>),
}
pub(crate) enum Outcome {
    Export(Result<Summary>),
    WebCheck(Result<WebArchiveFileCheck>),
    WebOriginalCheck(Result<WebArchiveOriginalCheck>),
    OriginalRepair(Result<crate::OriginalRepairResult>),
}
impl Job {
    pub(crate) fn cancel(&self, state: &watch::Sender<Snapshot>) {
        match self {
            Self::Export(j) => {
                j.cancel();
                state.send_modify(|s| s.export.cancel());
            }
            Self::WebCheck(j) => {
                j.cancel();
                state.send_modify(|s| s.web_archive_check.cancel());
            }
            Self::WebOriginalCheck(j) => {
                j.cancel();
                state.send_modify(|s| s.web_original_check.cancel());
            }
            Self::OriginalRepair(j) => {
                j.cancel();
                state.send_modify(|s| s.original_repair.cancel());
            }
        }
    }
    pub(crate) async fn wait(&mut self) -> Outcome {
        match self {
            Self::Export(j) => Outcome::Export(j.wait().await),
            Self::WebCheck(j) => Outcome::WebCheck(j.wait().await),
            Self::WebOriginalCheck(j) => Outcome::WebOriginalCheck(j.wait().await),
            Self::OriginalRepair(j) => Outcome::OriginalRepair(j.wait().await),
        }
    }
}
impl Outcome {
    pub(crate) fn publish(self, state: &watch::Sender<Snapshot>) {
        match self {
            Self::Export(r) => state.send_modify(|s| s.export.finish(r)),
            Self::WebCheck(r) => state.send_modify(|s| s.web_archive_check.finish(r)),
            Self::WebOriginalCheck(r) => state.send_modify(|s| s.web_original_check.finish(r)),
            Self::OriginalRepair(r) => state.send_modify(|s| s.original_repair.finish(r)),
        }
    }
}
