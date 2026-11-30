//! One process joiner, bounded by the same 64 admitted source attempts. Main
//! never joins a blocked sink/worker or drops its unique join permission.
use super::{Context, Error, Result};
use crate::macos_screen::retirement::joins::Thread;
use std::sync::{
    Arc, OnceLock,
    mpsc::{self, SyncSender, TrySendError},
};
pub(super) struct Job {
    pub(super) thread: Thread,
    pub(super) context: Arc<Context>,
}
pub(super) fn sender() -> Result<SyncSender<Job>> {
    static JOINER: OnceLock<Result<SyncSender<Job>>> = OnceLock::new();
    JOINER
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<Job>(super::super::MAX_GUARDS);
            std::thread::Builder::new()
                .name("localtake-mac-screen-join".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let result = job.thread.join().unwrap_or(Err(Error::Worker));
                        job.context.joined(result);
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
        job.context.lock().join_retained = true;
        job.context.fail(Error::Worker);
        // Impossible fullness under the process admission bound. If that or
        // an unavailable joiner is observed, retain exactly this job; no join
        // or completed state is invented. The same process bound still holds.
        std::mem::forget(job);
    }
}
