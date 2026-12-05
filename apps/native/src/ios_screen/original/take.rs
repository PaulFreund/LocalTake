//! Private partial-only take, sharing the ordinary recording finalizer.
//! Main polls real joins; no native source/codec/UI route or clock is enabled.
use super::{
    archive::{self, Output, Store},
    owner::Owner,
    scope::{Finalization, Scope},
    segments::Draft,
    worker::Consumer,
};
use crate::{
    ios_screen::{
        Backend, Error, Permit, Phase, Result, Wake,
        frames::{Plan, ordered::Frame},
    },
    media_take::{self, End, Finalizer},
    video_encoder::{
        Time,
        macos::{Session, ios_screen::original::Encoder},
    },
    video_worker::{Binding, Spec},
};
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    originals::{Archive, CaptureWindow, Recording, Report, SourceState, SourceStatus, Track},
};
use std::{
    cell::Cell,
    sync::{Arc, Mutex},
};

pub(in crate::ios_screen) mod main;
pub(in crate::ios_screen) mod recorder;
#[cfg(target_os = "ios")]
mod sck;

pub(in crate::ios_screen) struct Take<B: Backend> {
    prepared: PreparedTake,
    spec: Spec,
    archive: Arc<Archive>,
    binding: Binding,
    finalizer: Option<Finalizer>,
    owner: Option<Owner<B>>,
    finalization: Option<Finalization>,
    close_requested: Cell<bool>,
    phase: Option<Phase>,
    started: Option<StartedTake>,
    stop: Arc<Mutex<Option<StoppedTake>>>,
    output: Arc<Mutex<Option<Output>>>,
    closing: bool,
    submitted: bool,
    issues: Vec<String>,
    report: Option<media_take::Result<Report>>,
}
impl<B: Backend> Take<B> {
    /// Only prepares private draft metadata/files. This never opens the SDK.
    pub(in crate::ios_screen) async fn prepare(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
    ) -> media_take::Result<Self> {
        Self::prepare_using(archive, prepared, spec, Finalizer::spawn).await
    }
    #[cfg(test)]
    pub(in crate::ios_screen) async fn prepare_test(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        progress: impl FnMut(media_take::FinalizerStage) + Send + 'static,
    ) -> media_take::Result<Self> {
        Self::prepare_using(archive, prepared, spec, move |a, r, t| {
            Finalizer::spawn_test(a, r, t, progress)
        })
        .await
    }
    async fn prepare_using(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        create: impl FnOnce(
            Arc<Archive>,
            Recording,
            Vec<Track>,
        ) -> media_take::Result<(
            Finalizer,
            tokio::sync::oneshot::Receiver<media_take::Result<()>>,
        )>,
    ) -> media_take::Result<Self> {
        let (take, ready) = Self::begin_prepare(archive, prepared, spec, None, create)?;
        ready.await.map_err(|_| media_take::Error::Thread)??;
        Ok(take)
    }
    /// Main retains the reservation and Take before the first asynchronous
    /// file-preparation notification. Its owner must pump through a real join.
    pub(in crate::ios_screen) fn prepare_bound(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        scope: Scope,
    ) -> media_take::Result<(Self, tokio::sync::oneshot::Receiver<media_take::Result<()>>)> {
        Self::begin_prepare(archive, prepared, spec, Some(scope), Finalizer::spawn)
    }
    #[cfg(test)]
    pub(in crate::ios_screen) fn prepare_bound_test(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        scope: Scope,
        progress: impl FnMut(media_take::FinalizerStage) + Send + 'static,
    ) -> media_take::Result<(Self, tokio::sync::oneshot::Receiver<media_take::Result<()>>)> {
        Self::begin_prepare(archive, prepared, spec, Some(scope), move |a, r, t| {
            Finalizer::spawn_test(a, r, t, progress)
        })
    }
    fn begin_prepare(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        scope: Option<Scope>,
        create: impl FnOnce(
            Arc<Archive>,
            Recording,
            Vec<Track>,
        ) -> media_take::Result<(
            Finalizer,
            tokio::sync::oneshot::Receiver<media_take::Result<()>>,
        )>,
    ) -> media_take::Result<(Self, tokio::sync::oneshot::Receiver<media_take::Result<()>>)> {
        if spec.participant_name.trim().is_empty()
            || spec.participant_name.encode_utf16().count() > 60
            || spec.label.trim().is_empty()
            || spec.label.encode_utf16().count() > 120
        {
            return Err(media_take::Error::Input);
        }
        let (recording, track) =
            archive::metadata(&prepared, &spec).map_err(media_take::Error::Video)?;
        let finalization = scope
            .map(|scope| {
                if scope.origin() != prepared.origin() {
                    return Err(media_take::Error::State);
                }
                scope
                    .retain_preparation()
                    .map_err(finalizer_error_from_scope)
            })
            .transpose()?;
        let (finalizer, ready) =
            match create(archive.clone(), recording.clone(), vec![track.clone()]) {
                Ok(created) => created,
                Err(error) => {
                    if let Some(held) = finalization {
                        held.retire_unstarted(Err(finalizer_error(&error)));
                        held.finish(Err(finalizer_error(&error)));
                    }
                    return Err(error);
                }
            };
        // Own the finalizer before awaiting, including preparation cancellation.
        let take = Self {
            prepared,
            spec,
            archive,
            binding: Binding { recording, track },
            finalizer: Some(finalizer),
            owner: None,
            finalization,
            close_requested: Cell::new(false),
            phase: None,
            started: None,
            stop: Arc::new(Mutex::new(None)),
            output: Arc::new(Mutex::new(None)),
            closing: false,
            submitted: false,
            issues: Vec::new(),
            report: None,
        };
        Ok((take, ready))
    }
    pub(in crate::ios_screen) fn recording(&self) -> &Recording {
        &self.binding.recording
    }
    pub(in crate::ios_screen) fn track(&self) -> &Track {
        &self.binding.track
    }
    pub(in crate::ios_screen) fn phase(&self) -> Option<Phase> {
        self.phase
    }

    /// Explicit proposed intervals only. Neither this callback nor successful
    /// file finalization qualifies the ReplayKit acquisition/room relation.
    pub(in crate::ios_screen) fn start<S: Session + 'static>(
        &mut self,
        start: StartedTake,
        scope: &Scope,
        raw: Plan,
        backend: impl FnOnce(&Permit) -> Result<B>,
        wake: Wake,
        codec: impl FnOnce() -> Result<Encoder<S>> + Send + 'static,
        proposed: impl FnMut(&Frame) -> Result<Time> + Send + 'static,
    ) -> Result<()> {
        if self.closing
            || self.started.is_some()
            || self.owner.is_some()
            || start.prepared().token() != self.prepared.token()
            || start.prepared().origin() != self.prepared.origin()
            || scope.origin() != self.prepared.origin()
        {
            return Err(Error::State);
        }
        let (archive, prepared, spec, binding, stop, output, cs) = (
            self.archive.clone(),
            self.prepared.clone(),
            Spec {
                participant_name: self.spec.participant_name.clone(),
                label: self.spec.label.clone(),
                settings: self.spec.settings,
            },
            self.binding.clone(),
            self.stop.clone(),
            self.output.clone(),
            start.clone(),
        );
        let mut owner = Owner::start_prepared_take(
            scope,
            self.finalization.as_ref(),
            raw,
            &self.prepared,
            self.spec.settings,
            backend,
            wake,
            move |input| {
                let draft = Draft::new(input, cs, codec()?)?;
                let store =
                    Store::spawn(archive, prepared, spec, binding).map_err(|_| Error::Platform)?;
                Ok(Bound {
                    draft,
                    store,
                    stop,
                    output,
                    proposed,
                })
            },
        )?;
        if self.finalization.is_none() {
            self.finalization = Some(owner.retain_finalizer());
        }
        self.phase = Some(Phase::Starting);
        self.owner = Some(owner);
        self.started = Some(start);
        Ok(())
    }
    /// Publish Stop before closing admission; the consumer reads this after
    /// its ordered port drains. An invalid/missing Stop still closes safely.
    pub(in crate::ios_screen) fn request_close(&mut self, stop: Option<StoppedTake>) -> Result<()> {
        if self.closing {
            return Ok(());
        }
        let valid = stop.filter(|e| {
            self.started.as_ref().is_some_and(|s| {
                s.prepared().token() == e.started().prepared().token()
                    && s.local_start_ms() == e.started().local_start_ms()
                    && s.server_start_ms() == e.started().server_start_ms()
            })
        });
        let good = valid.is_some();
        *self.stop.lock().unwrap() = valid;
        self.closing = true;
        if !good {
            self.issues
                .push("iOS-Screen-Entwurf ohne gültigen gemeinsamen Stop beendet.".into());
        }
        if let Some(owner) = &self.owner {
            owner.lease().request_close();
        } else if let Some(finalization) = &self.finalization {
            let retired = match self.phase {
                Some(Phase::Ended(result)) => result,
                _ => Ok(()),
            };
            finalization.retire_unstarted(retired);
        }
        if good { Ok(()) } else { Err(Error::State) }
    }
    fn ended_source(&self) -> SourceStatus {
        let output = self.output.lock().unwrap();
        let mut source = output.as_ref().map_or_else(
            || Output::default().source(self.track()),
            |o| o.source(self.track()),
        );
        if let Some(Phase::Ended(Err(error))) = self.phase {
            source.error = Some(format!(
                "{} {}",
                source.error.as_deref().unwrap_or_default(),
                crate::ios_screen::normal::message(error)
            ));
        }
        source
    }
    pub(in crate::ios_screen) fn status(&self) -> SourceStatus {
        let mut source = self.ended_source();
        if let Some(Err(error)) = &self.report {
            source.error = Some(format!(
                "{} {error}",
                source.error.as_deref().unwrap_or_default()
            ));
        }
        if self.report.is_none() {
            // A mailbox output is not a consumer/SDK join. Never publish its
            // terminal status while the joint owner still holds the room.
            source.state = if self.closing
                || matches!(self.phase, Some(Phase::Closing | Phase::Retained(_)))
            {
                SourceState::Finalizing
            } else {
                SourceState::Recording
            };
        }
        source
    }
    /// Called by Main's existing owner pump. No running thread is joined here.
    pub(in crate::ios_screen) fn poll(&mut self) -> Option<media_take::Result<Report>> {
        if let Some(report) = &self.report {
            return Some(report.clone());
        }
        if self.close_requested.get() && !self.closing {
            let _ = self.request_close(None);
        }
        if let Some(owner) = &mut self.owner {
            let phase = owner.poll();
            self.phase = Some(phase);
            if !matches!(phase, Phase::Ended(_)) {
                return None;
            }
            // Owner::Ended follows the actual consumer join and SDK retirement.
            // Keep the actual owner/permit and the room rendezvous through the
            // independent finalizer thread's real join.
            if !self.closing {
                let _ = self.request_close(None);
            }
        } else if !self.closing {
            return None;
        }
        let finalizer = self.finalizer.as_ref()?;
        if !self.submitted {
            let source = self.ended_source();
            let mut issues = self.issues.clone();
            if let Some(error) = &source.error {
                issues.push(error.clone());
            }
            let timing = self.stop.lock().unwrap().as_ref().map(|e| CaptureWindow {
                start_ms: e.started().local_start_ms(),
                stop_ms: e.local_stop_ms(),
            });
            finalizer.request(End {
                sources: vec![source],
                timing,
                track_windows: vec![],
                issues,
            });
            self.submitted = true;
        }
        self.report = self.finalizer.as_mut().unwrap().poll_join();
        if let Some(report) = &self.report {
            if let Some(finalization) = self.finalization.take() {
                finalization.finish(report.as_ref().map(|_| ()).map_err(finalizer_error));
            }
            self.owner.take();
        }
        self.report.clone()
    }
}
impl<B: Backend> Drop for Take<B> {
    fn drop(&mut self) {
        let _ = self.request_close(None);
        let _ = self.poll();
        if self.report.is_none() {
            // Exceptional loss of Main ownership: retain the bounded finalizer
            // and its capture lease. Never publish completion without real joins
            // or block Main on an outstanding SDK/storage operation.
            if let Some(finalizer) = self.finalizer.take() {
                std::mem::forget(finalizer);
            }
            if let Some(owner) = self.owner.take() {
                std::mem::forget(owner);
            }
        }
        // The existing joint Owner's Drop retains its own unconfirmed handles.
    }
}

fn finalizer_error(error: &media_take::Error) -> Error {
    match error {
        media_take::Error::Thread => Error::Thread,
        _ => Error::Platform,
    }
}
fn finalizer_error_from_scope(error: Error) -> media_take::Error {
    match error {
        Error::Thread => media_take::Error::Thread,
        _ => media_take::Error::State,
    }
}

struct Bound<S: Session, P> {
    // Field destruction also drops the codec before joining the storage thread.
    draft: Draft<S>,
    store: Store,
    stop: Arc<Mutex<Option<StoppedTake>>>,
    output: Arc<Mutex<Option<Output>>>,
    proposed: P,
}
impl<S: Session, P: FnMut(&Frame) -> Result<Time>> Consumer for Bound<S, P> {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        let proposed = (self.proposed)(frame)?;
        self.draft.frame(frame, proposed, &mut |s| {
            self.store.push(s).map_err(|_| Error::Platform)
        })
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        let stop = self.stop.lock().unwrap().clone();
        let proposed = self.draft.finish(input, stop.as_ref(), &mut |s| {
            self.store.push(s).map_err(|_| Error::Platform)
        });
        // Always drain/join storage, even when input/Stop/codec failed.
        let stored = self.store.close();
        let good = stored.as_ref().is_ok_and(|o| o.error.is_none());
        *self.output.lock().unwrap() = stored.ok();
        proposed.and_then(|_| if good { Ok(()) } else { Err(Error::Platform) })
    }
}

#[cfg(test)]
mod tests;
