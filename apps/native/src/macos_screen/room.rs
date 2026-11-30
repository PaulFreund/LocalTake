//! One original take crosses to the existing main Controller as Rust data only.
//! The room waits on source joins; Main separately retains any live worker.
mod lease;
use super::{
    Error, Result, Retirement,
    live::{Input as LiveInput, Worker},
    source::{Control, Driver, Observer, ObserverStatus, Source as Capture},
    stream::{Progress, original::OriginalConsent},
};
use crate::{video_encoder::Settings, video_worker};
pub(crate) use lease::Lease;
use localtake_native_core::{PreparedTake, StartedTake, StoppedTake, live::Screen};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::watch;

pub(crate) struct Binding {
    pub(crate) plan: PreparedTake,
    pub(crate) input: video_worker::Input,
    screen: Screen,
    #[cfg(test)]
    live_factory: Option<crate::video_encoder::macos::screen::session_fixture::Factory>,
}
struct State {
    opened: bool,
    cancelled: bool,
    binding: Option<Binding>,
    control: Option<Control>,
    #[cfg(test)]
    after_publish: Option<Box<dyn FnOnce() + Send>>,
}
struct Shared {
    settings: Settings,
    origin: Instant,
    revision: u64,
    state: Mutex<State>,
    updates: watch::Sender<Progress>,
    live: watch::Sender<Option<Progress>>,
    retired: watch::Sender<bool>,
    predecessor: watch::Sender<Option<Result<()>>>,
}
impl Shared {
    fn publish(&self, progress: Progress) {
        self.updates.send_if_modified(|old| {
            if *old == progress {
                false
            } else {
                *old = progress;
                true
            }
        });
    }
    fn cancel(&self) {
        let control = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.cancelled = true;
            state.control.clone()
        };
        if let Some(control) = control {
            control.stop();
        }
    }
}
/// One explicit picker/original permission, one writer binding, one take.
/// Cloning the route cannot open another capture or rearm a consumed take.
#[derive(Clone)]
pub(crate) struct Channel(Arc<Shared>);
impl Channel {
    pub(super) fn preview(&self) -> Option<super::source::preview::Preview> {
        let state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.cancelled {
            return None;
        }
        state.control.as_ref().map(Control::preview)
    }
    pub(super) fn new(settings: Settings, origin: Instant, consent: &OriginalConsent) -> Self {
        let (updates, _) = watch::channel(Progress::Starting);
        let (live, _) = watch::channel(None);
        let (retired, _) = watch::channel(false);
        let (predecessor, _) = watch::channel(None);
        Self(Arc::new(Shared {
            settings,
            origin,
            revision: consent.revision(),
            state: Mutex::new(State {
                opened: false,
                cancelled: false,
                binding: None,
                control: None,
                #[cfg(test)]
                after_publish: None,
            }),
            updates,
            live,
            retired,
            predecessor,
        }))
    }
    pub(crate) fn revision(&self) -> u64 {
        self.0.revision
    }
    pub(crate) fn live_progress(&self) -> Option<Progress> {
        *self.0.live.borrow()
    }
    pub(crate) fn predecessor(&self) -> Option<Result<()>> {
        *self.0.predecessor.borrow()
    }
    pub(super) fn predecessor_ended(&self, result: Result<()>) {
        self.0.predecessor.send_replace(Some(result));
    }
    pub(super) fn source_ended(&self) -> bool {
        matches!(*self.0.updates.borrow(), Progress::Ended(_))
    }
    pub(crate) fn request_close(&self) {
        self.0.cancel();
    }
    pub(crate) fn available(&self, origin: Instant) -> Result<()> {
        if origin != self.0.origin {
            return Err(Error::Time);
        }
        if !self.ready() {
            return Err(Error::State);
        }
        Ok(())
    }
    pub(crate) fn ready(&self) -> bool {
        let state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        !state.opened && !state.cancelled
    }
    pub(crate) fn closed(&self) -> bool {
        *self.0.retired.borrow()
    }
    pub(super) fn retired(&self) {
        self.0.retired.send_replace(true);
    }
    /// Room ownership includes the optional live worker as well as the source.
    /// A pending picker is acknowledged only after Main releases its selection.
    pub(crate) async fn close_room(&self) -> Result<()> {
        self.request_close();
        let source = Source(self.0.clone()).close().await;
        self.0
            .retired
            .subscribe()
            .wait_for(|r| *r)
            .await
            .map_err(|_| Error::Worker)?;
        let mut live = self.0.live.subscribe();
        loop {
            let current = *live.borrow_and_update();
            match current {
                None => return source,
                Some(Progress::Ended(result)) => return source.and(result),
                _ => live.changed().await.map_err(|_| Error::Worker)?,
            }
        }
    }
    pub(crate) fn validate(&self, plan: &PreparedTake, settings: Settings) -> Result<()> {
        self.available(plan.origin())?;
        if settings != self.0.settings {
            return Err(Error::Format);
        }
        Ok(())
    }
    pub(crate) fn open(
        &self,
        plan: PreparedTake,
        settings: Settings,
        input: video_worker::Input,
        screen: Screen,
    ) -> Result<(Source, watch::Receiver<Progress>)> {
        self.validate(&plan, settings)?;
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.opened || state.cancelled {
            return Err(Error::State);
        }
        state.opened = true;
        state.binding = Some(Binding {
            plan,
            input,
            screen,
            #[cfg(test)]
            live_factory: None,
        });
        Ok((Source(self.0.clone()), self.0.updates.subscribe()))
    }
    pub(super) fn cancelled(&self) -> bool {
        self.0
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancelled
    }
    pub(super) fn cancel(&self) {
        self.0.cancel();
    }
    pub(super) fn take_binding(&self) -> Option<Binding> {
        self.0
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .binding
            .take()
    }
    pub(super) fn reject(&self, error: Error) {
        self.0.cancel();
        if let Some(binding) = self.take_binding() {
            binding.input.fail(video_worker::Error::Interrupted);
        }
        // Only called after Main has released a selection with no Source owner.
        self.0.publish(Progress::Ended(Err(error)));
    }
    #[cfg(test)]
    pub(in crate::macos_screen) fn bound_for_test(&self) -> bool {
        self.0.state.lock().unwrap().binding.is_some()
    }
    #[cfg(test)]
    pub(in crate::macos_screen) fn live_factory(
        &self,
        factory: crate::video_encoder::macos::screen::session_fixture::Factory,
    ) {
        self.0
            .state
            .lock()
            .unwrap()
            .binding
            .as_mut()
            .unwrap()
            .live_factory = Some(factory);
    }
    #[cfg(test)]
    pub(in crate::macos_screen) fn control_for_test(&self) -> Control {
        self.0.state.lock().unwrap().control.clone().unwrap()
    }
    #[cfg(test)]
    pub(in crate::macos_screen) fn after_publish_for_test(
        &self,
        hook: impl FnOnce() + Send + 'static,
    ) {
        let mut state = self.0.state.lock().unwrap();
        assert!(state.after_publish.is_none());
        state.after_publish = Some(Box::new(hook));
    }
}
/// The asynchronous recorder owns this lease, never Selection/Capture.
pub(crate) struct Source(Arc<Shared>);
impl Source {
    fn control(&self) -> Result<Control> {
        let state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.cancelled {
            #[cfg(test)]
            eprintln!(
                "screen room source control rejected: opened={} cancelled={} progress={:?} retired={} predecessor={:?}",
                state.opened,
                state.cancelled,
                *self.0.updates.borrow(),
                *self.0.retired.borrow(),
                *self.0.predecessor.borrow()
            );
            return Err(Error::State);
        }
        state.control.clone().ok_or(Error::State)
    }
    pub(crate) fn start(&self, start: StartedTake) -> Result<()> {
        self.control()?.start_original(start)
    }
    pub(crate) fn finish(&self, stop: StoppedTake) -> Result<()> {
        self.control()?.stop_original(stop)
    }
    pub(crate) fn request_close(&self) {
        self.0.cancel();
    }
    pub(crate) async fn close(&self) -> Result<()> {
        let mut updates = self.0.updates.subscribe();
        loop {
            if let Progress::Ended(result) = *updates.borrow_and_update() {
                return result;
            }
            updates.changed().await.map_err(|_| Error::Worker)?;
        }
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.request_close();
    }
}
pub(super) struct Main<D: Driver> {
    source: Capture<D>,
    channel: Channel,
    live: Option<Live>,
}
struct Live {
    worker: Worker,
    input: LiveInput,
    observer: Option<Observer>,
    screen: Screen,
    revision: u64,
    error: Option<Error>,
}
impl<D: Driver> Main<D> {
    pub(super) fn new(
        source: Capture<D>,
        channel: Channel,
        binding: Binding,
        retirement: &Retirement,
    ) -> Self {
        let mut live = None;
        if let Some(revision) = binding.screen.capture_revision() {
            #[cfg(test)]
            let spawned = binding.live_factory.map(|factory| {
                Worker::spawn_observed(
                    binding.screen.clone(),
                    channel.0.settings,
                    channel.0.origin,
                    &std::sync::atomic::AtomicUsize::new(0),
                    move || factory.create(),
                    retirement,
                )
            });
            #[cfg(not(test))]
            let spawned = Some(Worker::spawn(
                binding.screen.clone(),
                channel.0.settings,
                channel.0.origin,
            ));
            match spawned {
                Some(Ok((worker, input))) => {
                    let (observer, error) =
                        match source.control().observe_original(Arc::new(input.clone())) {
                            Ok(observer) => (Some(observer), None),
                            Err(error) => {
                                input.request_close();
                                (None, Some(error))
                            }
                        };
                    channel.0.live.send_replace(Some(input.progress()));
                    live = Some(Live {
                        worker,
                        input,
                        observer,
                        screen: binding.screen.clone(),
                        revision,
                        error,
                    });
                }
                Some(Err(error)) => {
                    channel
                        .0
                        .live
                        .send_replace(Some(Progress::Ended(Err(error))));
                }
                None => {}
            }
        }
        #[cfg(not(test))]
        let _ = retirement;
        let control = source.control();
        let cancelled = {
            let mut state = channel.0.state.lock().unwrap_or_else(|e| e.into_inner());
            state.control = Some(control.clone());
            state.cancelled
        };
        if cancelled {
            control.stop();
        }
        channel.0.publish(control.progress());
        Self {
            source,
            channel,
            live,
        }
    }
    pub(super) fn status(&self) -> Progress {
        let source = self.source.control().progress();
        let live = self.live.as_ref().map(|live| match live.input.progress() {
            Progress::Ended(result) => Progress::Ended(result.and(live.error.map_or(Ok(()), Err))),
            progress => progress,
        });
        Self::combined(source, live)
    }
    fn combined(source: Progress, live: Option<Progress>) -> Progress {
        if let Some(live) = live {
            if let Progress::Retained(error) = live {
                return Progress::Retained(error);
            }
            if matches!(source, Progress::Ended(_)) && !matches!(live, Progress::Ended(_)) {
                return Progress::Closing;
            }
        }
        if let Progress::Ended(result) = source {
            return Progress::Ended(result.and(match live {
                Some(Progress::Ended(result)) => result,
                _ => Ok(()),
            }));
        }
        source
    }
    pub(super) fn progress(&mut self) -> Progress {
        if self.channel.cancelled() {
            self.source.control().stop();
        }
        if let Some(live) = &mut self.live {
            let progress = live.worker.progress();
            if live.screen.capture_revision() != Some(live.revision) {
                if let Some(observer) = &live.observer {
                    observer.request_close();
                }
                live.input.request_close();
            }
            if matches!(
                progress,
                Progress::Closing | Progress::Retained(_) | Progress::Ended(_)
            ) {
                if let Some(observer) = &live.observer {
                    observer.request_close();
                }
            }
            if live
                .observer
                .as_ref()
                .is_none_or(|o| matches!(o.status(), ObserverStatus::Closed(_)))
            {
                live.input.request_close();
            }
        }
        let source = self.source.progress();
        // This source result certifies its actual SDK retirement and source OS
        // join only. The take still waits on video/store/finalizer outcomes.
        self.channel.0.publish(source);
        let live = if let Some(live) = &mut self.live {
            if matches!(
                source,
                Progress::Closing | Progress::Retained(_) | Progress::Ended(_)
            ) {
                if let Some(observer) = &live.observer {
                    observer.request_close();
                }
                live.input.request_close();
            }
            let progress = live.worker.progress();
            let progress = match progress {
                Progress::Ended(result) => {
                    Progress::Ended(result.and(live.error.map_or(Ok(()), Err)))
                }
                progress => progress,
            };
            self.channel.0.live.send_if_modified(|old| {
                if *old == Some(progress) {
                    false
                } else {
                    *old = Some(progress);
                    true
                }
            });
            Some(progress)
        } else {
            None
        };
        #[cfg(test)]
        {
            let hook = self.channel.0.state.lock().unwrap().after_publish.take();
            if let Some(hook) = hook {
                hook();
            }
        }
        // Retire only from the snapshots just published to room waiters.
        // A join racing publication must keep Main until its next tick.
        Self::combined(source, live)
    }
}
impl<D: Driver> Drop for Main<D> {
    fn drop(&mut self) {
        self.channel.0.cancel();
        // Existing Source/Worker field drops retain actual native retirement.
        // No synthetic Ended is published when Main stops servicing this owner.
    }
}
