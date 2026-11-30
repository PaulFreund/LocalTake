//! One process joiner for the at-most64 live owner attempts. Per-owner handles
//! are never detached or joined on the source/main caller.
use super::{Error, Result, Shared};
use crate::macos_screen::retirement::joins::Thread;
use std::sync::{
    Arc, OnceLock,
    mpsc::{self, SyncSender, TrySendError},
};
pub(super) struct Job {
    pub(super) thread: Thread,
    pub(super) shared: Arc<Shared>,
}
pub(super) fn sender() -> Result<SyncSender<Job>> {
    static JOINER: OnceLock<Result<SyncSender<Job>>> = OnceLock::new();
    JOINER
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<Job>(super::super::MAX_GUARDS);
            std::thread::Builder::new()
                .name("localtake-mac-screen-codec-join".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let result = job.thread.join().unwrap_or(Err(Error::Worker));
                        job.shared.joined(result);
                    }
                })
                .map_err(|_| Error::Worker)?;
            Ok(tx)
        })
        .clone()
}
pub(super) fn enqueue(sender: &SyncSender<Job>, job: Job) {
    if let Err(error) = sender.try_send(job) {
        let job = match error {
            TrySendError::Full(job) | TrySendError::Disconnected(job) => job,
        };
        job.shared.lock().retained = true;
        job.shared.fail(Error::Worker);
        std::mem::forget(job);
    }
}
