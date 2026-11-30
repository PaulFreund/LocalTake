//! One bounded output request beside the existing input request. Only Rust
//! capabilities cross the reply; the native session owner stays on main.
use super::*;
use crate::playback;

pub(super) struct Request {
    id: u64,
    deadline: Instant,
    pub(super) phase: AtomicU8,
    reply: mpsc::SyncSender<Result<session::OutputAccess>>,
}
impl Request {
    pub(super) fn cancel(&self, error: audio_source::Error) {
        self.phase.store(CANCELLED, Ordering::Release);
        let _ = self.reply.try_send(Err(error));
    }
}
impl Client {
    fn cancel_output(&self, request: &Request, error: audio_source::Error) {
        {
            let state = self.wire.state();
            if let Some((id, access)) = &state.active_output {
                if *id == request.id {
                    access.retire();
                }
            }
            request.cancel(error);
        }
        let _ = self.wake();
    }
    fn prepare_output(&self, signal: &Arc<playback::Signal>) -> Result<()> {
        if thread::current().id() == self.wire.main {
            return Err(audio_source::Error::Session(session::Error::Platform(
                "synchroner Ausgabeauftrag am Hauptthread",
            )));
        }
        if signal.stopped() {
            return Err(interrupted());
        }
        self.wire.check()?;
        let (send, receive) = mpsc::sync_channel(1);
        let request = {
            let mut state = self.wire.state();
            if let Some(error) = state.failure() {
                return Err(error);
            }
            if state.pending_output.is_some() {
                return Err(audio_source::Error::Session(session::Error::Busy));
            }
            state.next = state
                .next
                .checked_add(1)
                .ok_or(audio_source::Error::State)?;
            let request = Arc::new(Request {
                id: state.next,
                deadline: Instant::now() + LIMIT,
                phase: AtomicU8::new(WAITING),
                reply: send,
            });
            state.pending_output = Some(request.clone());
            request
        };
        let result = (|| {
            self.wake()?;
            let access = loop {
                self.wire.check()?;
                if signal.stopped() {
                    return Err(interrupted());
                }
                let remaining = request.deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(audio_source::Error::Timeout);
                }
                match receive.recv_timeout(remaining.min(Duration::from_millis(10))) {
                    Ok(reply) => break reply?,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(audio_source::Error::Thread);
                    }
                }
            };
            self.wire.check()?;
            if signal.stopped() {
                return Err(interrupted());
            }
            if Instant::now() >= request.deadline {
                return Err(audio_source::Error::Timeout);
            }
            request
                .phase
                .compare_exchange(ANSWERED, CLAIMED, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| interrupted())?;
            access.check().map_err(audio_source::Error::Session)?;
            let client = self.clone();
            signal
                .bind_ios_session(access.notify_on_join(Arc::new(move || {
                    let _ = client.wake();
                })))
                .map_err(|_| audio_source::Error::Session(session::Error::Busy))?;
            request
                .phase
                .compare_exchange(CLAIMED, SETTLED, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| interrupted())?;
            self.wire.check()?;
            self.wake()?;
            Ok(())
        })();
        if let Err(error) = result {
            self.cancel_output(&request, error);
        }
        result
    }
    /// Invoked only by the existing playback worker, after explicit room/output
    /// consent. Provider construction and Output destruction stay on that worker.
    pub(crate) fn output_backend(&self, provider: playback::Backend) -> playback::Backend {
        let client = self.clone();
        Arc::new(move |signal| {
            client.prepare_output(&signal).map_err(
                |_| "iOS-Ausgabefreigabe nicht verfügbar. Ausgang bewusst erneut einschalten.",
            )?;
            if signal.stopped() {
                return Err("iOS-Ausgabeauftrag unterbrochen.");
            }
            provider(signal)
        })
    }
}
impl<B: session::Backend> Owner<B> {
    pub(super) fn service_output(&self) {
        if self.wire.check().is_err() {
            return;
        }
        let Some(request) = self.wire.state().pending_output.clone() else {
            return;
        };
        if Instant::now() >= request.deadline {
            request.cancel(audio_source::Error::Timeout);
        }
        if request
            .phase
            .compare_exchange(WAITING, PROCESSING, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let reply = self
            .sources
            .borrow_mut()
            .output_access()
            .map_err(audio_source::Error::Session);
        let mut state = self.wire.state();
        if let Ok(access) = &reply {
            state.active_output = Some((request.id, access.clone()));
        }
        if state.failure().is_some()
            || !self.wire.current()
            || Instant::now() >= request.deadline
            || request
                .phase
                .compare_exchange(PROCESSING, ANSWERED, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            if let Some((id, access)) = &state.active_output {
                if *id == request.id {
                    access.retire();
                }
            }
            request.cancel(state.failure().unwrap_or_else(interrupted));
        } else if request.reply.try_send(reply).is_err() {
            if let Some((id, access)) = &state.active_output {
                if *id == request.id {
                    access.retire();
                }
            }
            request.cancel(audio_source::Error::Thread);
        }
    }
}
