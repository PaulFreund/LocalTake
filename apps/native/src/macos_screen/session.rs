//! Private main-owned composition of the existing capture and codec owners.
//! No scheduler, picker, UI action or automatic source activation is installed.
use super::{
    Error, Result,
    live::{Input, Stats, Worker},
    source::{Control, Driver, Source},
    stream::{Plan, Progress},
};
use crate::video_encoder::Settings;
use localtake_native_core::live::Screen;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    Requested,
    ConsentChanged,
    Source,
    Encoder,
    Start,
}
#[derive(Default)]
struct State {
    started: bool,
    reason: Option<Reason>,
    start_error: Option<Error>,
}
/// Observations of the two independent owners, not an atomic media snapshot.
/// Both component results remain visible even if both fail independently.
#[derive(Clone, Debug)]
pub(crate) struct Status {
    pub(crate) source: Progress,
    pub(crate) encoder: Progress,
    pub(crate) reason: Option<Reason>,
    pub(crate) start_error: Option<Error>,
    pub(crate) stats: Stats,
    pub(crate) source_dropped: u64,
    pub(crate) source_worker_joined: bool,
    started: bool,
}
impl Status {
    pub(crate) fn progress(&self) -> Progress {
        if let (Progress::Ended(source), Progress::Ended(encoder)) = (self.source, self.encoder) {
            // Deterministic source-first summary; neither component error is
            // overwritten. This does not infer chronology between threads.
            return Progress::Ended(
                source
                    .and(encoder)
                    .and(self.start_error.map_or(Ok(()), Err)),
            );
        }
        if let Progress::Retained(error) = self.source {
            return Progress::Retained(error);
        }
        if let Progress::Retained(error) = self.encoder {
            return Progress::Retained(error);
        }
        if self.reason.is_some() || closing(self.source) || closing(self.encoder) {
            Progress::Closing
        } else if !self.started {
            Progress::Prepared
        } else if self.source == Progress::Running && self.encoder == Progress::Running {
            Progress::Running
        } else {
            Progress::Starting
        }
    }
}
fn closing(progress: Progress) -> bool {
    matches!(
        progress,
        Progress::Closing | Progress::Retained(_) | Progress::Ended(_)
    )
}
/// Only Rust controls and the exact consent token are shared. A stale handle
/// closes its own source and publisher ID, never Screen.failed/set_enabled.
#[derive(Clone)]
pub(crate) struct Handle {
    source: Control,
    input: Input,
    screen: Screen,
    revision: u64,
    state: Arc<Mutex<State>>,
}
impl Handle {
    fn close(&self, reason: Reason) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reason
            .get_or_insert(reason);
        // Close publication immediately, before waiting for a capture callback
        // or main SDK progress. No SDK operation or join runs in either call.
        self.input.request_close();
        self.source.stop();
    }
    pub(crate) fn stop(&self) {
        self.close(Reason::Requested);
    }
    /// May request shutdown from another thread; it cannot service SDK work or
    /// transfer the owners' join handles. Main must keep driving Session.
    pub(crate) fn progress(&self) -> Status {
        let source = self.source.progress();
        let encoder = self.input.progress();
        if self.screen.capture_revision() != Some(self.revision) {
            self.close(Reason::ConsentChanged);
        } else if closing(source) {
            self.close(Reason::Source);
        } else if closing(encoder) {
            self.close(Reason::Encoder);
        }
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Status {
            source: self.source.progress(),
            encoder: self.input.progress(),
            reason: state.reason,
            start_error: state.start_error,
            stats: self.input.stats(),
            source_dropped: self.source.dropped(),
            source_worker_joined: self.source.worker_joined(),
            started: state.started,
        }
    }
}
pub(crate) struct Session<D: Driver> {
    source: Source<D>,
    worker: Worker,
    handle: Handle,
}
impl<D: Driver> Session<D> {
    pub(super) fn preview(&self) -> super::source::preview::Preview {
        self.source.control().preview()
    }
    fn compose(
        source: Source<D>,
        worker: Worker,
        input: Input,
        screen: Screen,
        revision: u64,
    ) -> Result<Self> {
        if screen.capture_revision() != Some(revision) {
            return Err(Error::State);
        }
        Ok(Self {
            handle: Handle {
                source: source.control(),
                input,
                screen,
                revision,
                state: Arc::new(Mutex::new(State::default())),
            },
            source,
            worker,
        })
    }
    #[cfg(test)]
    pub(crate) fn prepare_with<S, F>(
        create: impl FnOnce() -> Result<D>,
        screen: Screen,
        plan: Plan,
        settings: Settings,
        origin: Instant,
        budgets: &[std::sync::atomic::AtomicUsize; 2],
        factory: F,
    ) -> Result<Self>
    where
        S: crate::video_encoder::macos::Session + 'static,
        F: FnMut() -> Result<crate::video_encoder::macos::screen::Screen<S>> + Send + 'static,
    {
        let revision = screen.capture_revision().ok_or(Error::State)?;
        let source = Source::prepare_with(create, plan, settings, origin, &budgets[0])?;
        let (worker, input) =
            Worker::spawn_with(screen.clone(), settings, origin, &budgets[1], factory)?;
        Self::compose(source, worker, input, screen, revision)
    }
    pub(crate) fn handle(&self) -> Handle {
        self.handle.clone()
    }
    /// Explicit private start. A queued start is not an SDK-start confirmation.
    pub(crate) fn start(&mut self) -> Result<()> {
        let mut state = self.handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.started || state.reason.is_some() {
            return Err(Error::State);
        }
        let result = if self.handle.screen.capture_revision() != Some(self.handle.revision) {
            Err(Error::State)
        } else {
            self.handle
                .source
                .start(Arc::new(self.handle.input.clone()))
        };
        match result {
            Ok(()) => {
                state.started = true;
                Ok(())
            }
            Err(error) => {
                state.start_error = Some(error);
                state.reason = Some(Reason::Start);
                drop(state);
                self.handle.close(Reason::Start);
                Err(error)
            }
        }
    }
    /// Must be called on main throughout preparation/start/stop, even if one
    /// worker already ended. It never joins either thread on the caller.
    pub(crate) fn progress(&mut self) -> Status {
        self.worker.progress();
        self.handle.progress(); // asynchronous codec/consent failure stops capture
        self.source.progress(); // actual main SDK/selection retirement + source reaper
        self.handle.progress(); // source failure closes the codec on this same tick
        self.worker.progress(); // transfer an actually finished encoder handle
        self.handle.progress()
    }
    pub(crate) fn stop(&mut self) -> Status {
        self.handle.stop();
        self.progress()
    }
}
impl<D: Driver> Drop for Session<D> {
    fn drop(&mut self) {
        self.handle.stop();
        // Field drops keep each actual owner/handle in its existing retirement
        // path. An uncertain SDK completion is retained, never marked Ended.
    }
}
#[cfg(target_os = "macos")]
impl Session<super::stream::Capture> {
    pub(crate) fn prepare(
        selection: super::Selection,
        screen: Screen,
        plan: Plan,
        settings: Settings,
        origin: Instant,
        main: objc2::MainThreadMarker,
    ) -> Result<Self> {
        let revision = screen.capture_revision().ok_or(Error::State)?;
        let source = Source::prepare(selection, plan, settings, origin, main)?;
        let (worker, input) = Worker::spawn(screen.clone(), settings, origin)?;
        Self::compose(source, worker, input, screen, revision)
    }
}
