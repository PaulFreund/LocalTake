//! One optional bounded tap on the already qualified original conversion.
//! Callback failure closes this tap, never the durable input or SDK source.
use super::super::{Context, Control, Error, LiveFrame, ObserverStatus, Progress, Result, Sink};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex},
};
struct State {
    sink: Option<Arc<dyn Sink>>,
    active: bool,
    closing: bool,
    closed: bool,
    error: Option<Error>,
}
pub(in crate::macos_screen::source) struct Shared(Mutex<State>);
impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn close(&self, error: Option<Error>) {
        let sink = {
            let mut state = self.lock();
            if state.closed {
                return;
            }
            state.error = state.error.or(error);
            state.closing = true;
            if state.active || state.closed {
                None
            } else {
                state.sink.take()
            }
        };
        if let Some(sink) = sink {
            // No source or observer mutex spans arbitrary callback code.
            let result = catch_unwind(AssertUnwindSafe(move || sink.close()));
            let mut state = self.lock();
            if result.is_err() {
                state.error.get_or_insert(Error::Worker);
            }
            state.closed = true;
        }
    }
    fn frame(&self, at: u64, frame: &LiveFrame<'_>) {
        let sink = {
            let mut state = self.lock();
            if state.closing || state.closed {
                return;
            }
            // There is one original consumer; a re-entrant close can only
            // defer retirement of its one already admitted callback.
            if state.active {
                return;
            }
            let Some(sink) = state.sink.clone() else {
                return;
            };
            state.active = true;
            sink
        };
        let result = catch_unwind(AssertUnwindSafe(move || sink.frame(at, frame)))
            .unwrap_or(Err(Error::Worker));
        if let Err(error) = result {
            self.close(Some(error));
        }
        let closing = {
            let mut state = self.lock();
            state.active = false;
            state.closing
        };
        if closing {
            self.close(None);
        }
    }
    fn status(&self) -> ObserverStatus {
        let state = self.lock();
        if state.closed {
            ObserverStatus::Closed(state.error.map_or(Ok(()), Err))
        } else if state.closing {
            ObserverStatus::Closing
        } else {
            ObserverStatus::Open
        }
    }
}
/// A successful registration is single-use for this source. Dropping it closes
/// only the observer; caller still owns the actual live Worker and its join.
pub(crate) struct Observer(Arc<Shared>);
impl Observer {
    pub(crate) fn request_close(&self) {
        self.0.close(None);
    }
    pub(crate) fn status(&self) -> ObserverStatus {
        self.0.status()
    }
}
impl Drop for Observer {
    fn drop(&mut self) {
        self.request_close();
    }
}
impl Control {
    pub(crate) fn observe_original(&self, sink: Arc<dyn Sink>) -> Result<super::super::Observer> {
        let c = &self.0;
        let mut gate = c.lock();
        if c.recording.is_none()
            || c.gate.is_poisoned()
            || c.reader.progress() != Progress::Prepared
            || gate.started
            || gate.stopped
            || gate.fault.is_some()
            || gate.joined.is_some()
            || gate.original.observer.is_some()
        {
            return Err(Error::State);
        }
        let shared = Arc::new(Shared(Mutex::new(State {
            sink: Some(sink),
            active: false,
            closing: false,
            closed: false,
            error: None,
        })));
        gate.original.observer = Some(shared.clone());
        Ok(Observer(shared))
    }
}
pub(super) fn frame(c: &Context, at: u64, frame: &LiveFrame<'_>) {
    let observer = c.lock().original.observer.clone();
    if let Some(observer) = observer {
        observer.frame(at, frame);
    }
}
pub(super) fn finish(c: &Context, error: Option<Error>) {
    let observer = c.lock().original.observer.clone();
    if let Some(observer) = observer {
        observer.close(error);
    }
}
