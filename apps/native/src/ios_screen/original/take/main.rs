//! The existing Main service owns this private draft through the finalizer join.
//! No normal UI action, source readiness or native constructor is registered.
use super::*;
use crate::ios_screen::original::owner::MainOwner;

use localtake_native_core::recording::Phase as RecorderPhase;
type Start<B> = Box<dyn FnOnce(&mut Take<B>, StartedTake, &Scope) -> Result<()>>;
struct Bridge<B: Backend> {
    scope: Scope,
    start: Option<Start<B>>,
    shared: Arc<recorder::Shared>,
}
pub(in crate::ios_screen) struct Main<B: Backend>(Take<B>, Option<Bridge<B>>);
impl<B: Backend> Take<B> {
    /// Only an actually started, room-bound draft may enter the Main service.
    pub(in crate::ios_screen) fn into_main(self) -> Main<B> {
        assert!(self.owner.is_some() && self.finalization.is_some());
        Main(self, None)
    }
    /// The caller keeps the Take on rejection and must finish its finalizer.
    /// The opener stays on Main, including non-Send SDK/factory captures.
    pub(in crate::ios_screen) fn connect_main(
        mut self,
        scope: Scope,
        wake: Wake,
        start: impl FnOnce(&mut Take<B>, StartedTake, &Scope) -> Result<()> + 'static,
    ) -> std::result::Result<(Main<B>, recorder::Recorder), (Error, Self)> {
        if self.closing
            || self.owner.is_some()
            || self.started.is_some()
            || scope.origin() != self.prepared.origin()
        {
            return Err((Error::State, self));
        }
        if let Some(held) = &self.finalization {
            if !held.belongs_to(&scope) || scope.preparation_current().is_err() {
                return Err((Error::State, self));
            }
        } else {
            let held = match scope.retain_preparation() {
                Ok(held) => held,
                Err(error) => return Err((error, self)),
            };
            self.finalization = Some(held);
        }
        let recorder = recorder::Recorder::new(&self, scope.clone(), wake);
        let bridge = Bridge {
            scope,
            start: Some(Box::new(start)),
            shared: recorder.0.clone(),
        };
        Ok((Main(self, Some(bridge)), recorder))
    }
}
impl<B: Backend> MainOwner for Main<B> {
    fn request_close(&self) {
        // Main is the sole poller. Revoke input immediately; the next poll
        // records an unplanned Stop without replacing any valid shared Stop.
        if let Some(bridge) = &self.1 {
            bridge.shared.close();
        } else {
            self.0.close_requested.set(true);
        }
        if let Some(owner) = &self.0.owner {
            owner.lease().request_close();
        }
    }
    fn poll(&mut self) -> Phase {
        if let Some(bridge) = &mut self.1 {
            if self.0.started.is_none() && !self.0.closing {
                if let Err(error) = bridge.scope.preparation_current() {
                    if error != Error::State {
                        self.0.phase = Some(Phase::Ended(Err(error)));
                    }
                    bridge.shared.close();
                }
            }
            let (start, close) = {
                let mut state = bridge.shared.state.lock().unwrap();
                (state.start.take(), state.close)
            };
            // A Stop, dropped recorder or room close before Main dispatch
            // must never open an SDK after cancellation.
            if !close && let Some(start) = start {
                let opened =
                    bridge.start.take().expect("one Start only")(&mut self.0, start, &bridge.scope);
                if let Err(error) = opened {
                    self.0.phase = Some(Phase::Ended(Err(error)));
                    bridge.shared.close();
                }
            }
            if bridge.shared.state.lock().unwrap().close && !self.0.closing {
                bridge.start.take();
                let stop = bridge.shared.stop.lock().unwrap().clone();
                let _ = self.0.request_close(stop);
            }
        }
        let report = self.0.poll();
        let phase = self.0.phase.unwrap_or(if self.0.closing {
            Phase::Ended(Ok(()))
        } else {
            Phase::Starting
        });
        if let Some(bridge) = &self.1 {
            let progress = if report.is_some() {
                RecorderPhase::Finished
            } else if self.0.closing {
                RecorderPhase::Finalizing
            } else if self.0.started.is_some() {
                RecorderPhase::Recording
            } else {
                RecorderPhase::Prepared
            };
            bridge.shared.publish(progress, &self.0);
        }
        match report {
            Some(report) => {
                let retired = match phase {
                    Phase::Ended(result) => result,
                    _ => Err(Error::State),
                };
                Phase::Ended(retired.and(report.as_ref().map(|_| ()).map_err(finalizer_error)))
            }
            // SDK/consumer retirement is below this Main completion boundary.
            None if matches!(phase, Phase::Ended(_)) => Phase::Closing,
            None => phase,
        }
    }
}
