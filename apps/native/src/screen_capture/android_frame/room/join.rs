//! The producer retains SDK retirement, and this owner retains its actual join.
use super::*;
use std::thread::JoinHandle;
pub(super) struct Owned {
    pub(super) shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<Completion>>>,
    joined: (Mutex<Option<Completion>>, Condvar),
    joining: tokio::sync::Mutex<Option<tokio::task::JoinHandle<Completion>>>,
    #[cfg(test)]
    pub(super) join_jobs: std::sync::atomic::AtomicUsize,
}
impl Owned {
    pub(super) fn spawn(
        owner: owner::Owner,
        consent: Option<Consent>,
        shared: Arc<Shared>,
    ) -> Result<Self> {
        let context = shared.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-android-screen-original".into())
            .spawn(move || worker::run(owner, consent, context))
            .map_err(|_| Error::Thread)?;
        Ok(Self {
            shared,
            thread: Mutex::new(Some(thread)),
            joined: (Mutex::new(None), Condvar::new()),
            joining: tokio::sync::Mutex::new(None),
            #[cfg(test)]
            join_jobs: std::sync::atomic::AtomicUsize::new(0),
        })
    }
    pub(super) fn completion(&self) -> Option<Completion> {
        *self.joined.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn join(&self) -> Completion {
        let thread = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(thread) = thread {
            self.join_thread(thread)
        } else {
            let mut joined = self.joined.0.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(completion) = *joined {
                    return completion;
                }
                joined = self
                    .joined
                    .1
                    .wait(joined)
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
    }
    pub(super) fn poll_join(&self) -> Option<Completion> {
        if let Some(done) = self.completion() {
            return Some(done);
        }
        let thread = {
            let mut slot = self.thread.lock().unwrap_or_else(|e| e.into_inner());
            if !slot.as_ref().is_some_and(JoinHandle::is_finished) {
                return None;
            }
            slot.take().unwrap()
        };
        Some(self.join_thread(thread))
    }
    fn join_thread(&self, thread: JoinHandle<Completion>) -> Completion {
        let mut completion = thread.join().unwrap_or(Completion {
            end: Err(Error::Thread),
            owner: None,
            actual_producer_thread_joined: false,
        });
        completion.actual_producer_thread_joined = true;
        if completion.end.is_err() {
            self.shared.fail_writer();
        }
        *self.joined.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(completion);
        self.joined.1.notify_all();
        completion
    }
    pub(super) async fn join_async(self: Arc<Self>) -> Result<Completion> {
        // Retain one task across canceled waiters. Awaiting &mut JoinHandle
        // leaves the handle in this slot; retries never create a second job.
        let mut joining = self.joining.lock().await;
        if let Some(done) = self.completion() {
            return Ok(done);
        }
        if joining.is_none() {
            let owned = self.clone();
            *joining = Some(tokio::task::spawn_blocking(move || {
                #[cfg(test)]
                owned
                    .join_jobs
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                owned.join()
            }));
        }
        let done = joining.as_mut().unwrap().await.map_err(|_| Error::Thread);
        joining.take();
        done
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        self.shared.cancel();
        self.join();
    }
}
