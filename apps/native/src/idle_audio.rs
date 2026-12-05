//! The room owns the live input and encoder. A take can reserve the running
//! input's validated PCM without moving either room owner.
use super::{
    audio_source::{self, Observer},
    live_audio,
    media_recorder::Spec,
};
use localtake_native_core::{PreparedTake, live_audio::Audio};
use std::{sync::Arc, time::Instant};
use tokio::sync::watch;

#[path = "idle_audio/capture.rs"]
pub(crate) mod capture;
use capture::{Feed, Original};

struct Preparation {
    observer: Arc<dyn audio_source::Observer>,
    ready: live_audio::Readiness,
    result: Option<Result<(), String>>,
}
pub(crate) struct IdleAudio {
    selection: Option<Spec>,
    source: Option<(audio_source::Source, watch::Receiver<audio_source::State>)>,
    feed: Arc<Feed>,
    format: Option<audio_source::Format>,
    worker: Option<live_audio::Worker>,
    preparing: Option<Preparation>,
    attempted: Option<u64>,
    release_error: Option<audio_source::Error>,
}
impl IdleAudio {
    pub(crate) fn new(specs: &[Spec]) -> Self {
        Self {
            selection: Self::selection(specs).cloned(),
            source: None,
            feed: Arc::default(),
            format: None,
            worker: None,
            preparing: None,
            attempted: None,
            release_error: None,
        }
    }
    fn selection(specs: &[Spec]) -> Option<&Spec> {
        // The chosen live microphone carries the only live factory.
        specs.iter().find(|spec| {
            matches!(spec, Spec::Audio { live_source: Some(_), .. })
        })
    }
    pub(crate) fn same_selection(left: &[Spec], right: &[Spec]) -> bool {
        Self::same_choice(Self::selection(left), Self::selection(right))
    }
    fn same_choice(left: Option<&Spec>, right: Option<&Spec>) -> bool {
        match (left, right) {
            (Some(left), Some(right)) => left.same_live_microphone(right),
            (None, None) => true,
            _ => false,
        }
    }
    pub(crate) fn matches_selection(&self, specs: &[Spec]) -> bool {
        Self::same_choice(self.selection.as_ref(), Self::selection(specs))
    }
    pub(crate) fn reconfigure(&mut self, specs: &[Spec]) {
        debug_assert!(self.source.is_none() && self.worker.is_none() && self.preparing.is_none());
        self.selection = Self::selection(specs).cloned();
        self.attempted = None;
        // A choice change cannot acknowledge native disposal or clear this.
    }
    pub(crate) fn block_reuse(&mut self, error: audio_source::Error) {
        if error.blocks_reuse() {
            self.release_error.get_or_insert(error);
        }
    }
    pub(crate) fn reuse_error(&self) -> Option<audio_source::Error> {
        self.release_error
    }
    pub(crate) fn reserve_original(
        &self,
        specs: &[Spec],
        plan: &PreparedTake,
        audio: &Audio,
    ) -> Option<(usize, capture::Original)> {
        let revision = audio.capture_revision()?;
        if self.attempted != Some(revision) || !audio.state().active {
            return None;
        }
        let current = self.selection.as_ref()?;
        let index = specs
            .iter()
            .position(|spec| current.same_live_microphone(spec))?;
        Some((index, self.reserve(plan)?))
    }
    fn reserve(&self, plan: &PreparedTake) -> Option<Original> {
        let (source, state) = self.source.as_ref()?;
        self.feed
            .reserve(plan, self.format?, state.clone(), source.original_mute())
    }
    fn open(&mut self, origin: Instant) -> audio_source::Result<()> {
        let Some(Spec::Audio { live_source: Some(factory), .. }) = &self.selection else {
            return Err(audio_source::Error::State);
        };
        let source = factory(origin)?;
        self.feed = Arc::default();
        self.format = None;
        self.source = Some(source);
        Ok(())
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) async fn prepare_original(
        &mut self,
        plan: &PreparedTake,
    ) -> audio_source::Result<Original> {
        use audio_source::{Error, State};
        self.open(plan.origin())?;
        let (source, state) = self.source.as_mut().unwrap();
        let prepared = *state
            .wait_for(|s| matches!(s, State::Prepared(_) | State::Ended(_)))
            .await
            .map_err(|_| Error::Thread)?;
        let format = match prepared {
            State::Prepared(format) => format,
            State::Ended(result) => return Err(result.err().unwrap_or(Error::Unavailable)),
            _ => unreachable!(),
        };
        self.format = Some(format);
        // The authorized original can capture while the replacement's live
        // observer is still detached. The WAV reservation starts separately.
        source.start_live(self.feed.clone())?;
        let running = *state
            .wait_for(|s| matches!(s, State::Running | State::Ended(_)))
            .await
            .map_err(|_| Error::Thread)?;
        if let State::Ended(result) = running {
            return Err(result.err().unwrap_or(Error::Unavailable));
        }
        self.reserve(plan).ok_or(Error::Unavailable)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn attach_live(&mut self, audio: &Audio) -> bool {
        if !audio.state().allowed {
            return false;
        }
        let revision = audio.capture_revision();
        let settings = self
            .format
            .expect("prepared microphone has a format")
            .settings();
        match live_audio::Worker::spawn(audio.clone(), settings) {
            Ok((worker, input)) => {
                self.feed.set_live(Some(Arc::new(input)));
                self.worker = Some(worker);
                self.attempted = revision;
                true
            }
            Err(error) => {
                if let Some(revision) = revision {
                    audio.failed(revision, &error);
                }
                false
            }
        }
    }
    pub(crate) fn can_keep_live(&self, specs: &[Spec]) -> bool {
        self.worker.is_some()
            && self.matches_selection(specs)
            && self
                .source
                .as_ref()
                .is_some_and(|(_, state)| *state.borrow() == audio_source::State::Running)
    }
    pub(crate) fn keep_live_at(&mut self, revision: u64) {
        self.attempted = Some(revision);
    }
    pub(crate) async fn reconcile(
        &mut self,
        origin: Instant,
        audio: &Audio,
        idle: impl Fn() -> bool + Send,
    ) {
        let revision = audio.capture_revision();
        if self.feed.reserved() {
            if self.attempted != revision {
                self.close_live().await;
                self.attempted = audio.capture_revision();
                self.advance(audio, true).await;
            }
            return;
        }
        // A paused input can survive while the original is attached. Close
        // the provider when the reservation ends, even if both revisions are None.
        if self.source.is_some() && (!idle() || revision.is_none() || revision != self.attempted) {
            self.close().await;
        }
        // The user can change consent while an OS/provider join is pending.
        // Never reopen from the revision observed before that await.
        let revision = audio.capture_revision();
        if !idle() || revision.is_none() {
            self.attempted = None;
            return;
        }
        if self.attempted == revision {
            return;
        }
        self.attempted = revision;
        if self.selection.is_some() {
            if let Some(error) = self.release_error {
                audio.failed(revision.unwrap(), &error.to_string());
                return;
            }
        }
        if self.selection.is_none() {
            return;
        }
        if let Err(reason) = self.open(origin) {
            self.block_reuse(reason);
            audio.failed(revision.unwrap(), &reason.to_string());
        }
    }
    pub(crate) async fn changed(&mut self) -> bool {
        match &mut self.source {
            Some((_, state)) => {
                if let Some(preparation) = &mut self.preparing {
                    if preparation.result.is_none() {
                        return tokio::select! {
                            changed = state.changed() => changed.is_ok(),
                            ready = &mut preparation.ready => {
                                preparation.result = Some(ready.unwrap_or_else(|_| {
                                    Err("Live-Audiovorbereitung vorzeitig beendet.".into())
                                }));
                                true
                            }
                        };
                    }
                }
                state.changed().await.is_ok()
            }
            None => std::future::pending().await,
        }
    }
    pub(crate) async fn advance(&mut self, audio: &Audio, channel_open: bool) {
        #[cfg(all(target_os = "android", debug_assertions))]
        let entered = Instant::now();
        let Some((source, state)) = &mut self.source else {
            return;
        };
        let state_value = *state.borrow_and_update();
        if let audio_source::State::Ended(result) = state_value {
            if let Some(revision) = self.attempted {
                let error = result.err().unwrap_or(audio_source::Error::Unavailable);
                audio.failed(revision, &format!("Live-Audio: {error}"));
            }
            self.close().await;
            return;
        }
        let Some(revision) = self
            .attempted
            .filter(|revision| audio.capture_revision() == Some(*revision))
        else {
            return;
        };
        if let audio_source::State::Prepared(format) = state_value {
            self.format = Some(format);
        }
        let result = match (self.format, channel_open) {
            (Some(format), true) if self.worker.is_none() => {
                #[cfg(all(target_os = "android", debug_assertions))]
                let prepared_age_ns = source.prepared_age_at(entered).map(|d| d.as_nanos());
                #[cfg(all(target_os = "android", debug_assertions))]
                let preamble_ns = entered.elapsed().as_nanos();
                #[cfg(all(target_os = "android", debug_assertions))]
                let worker_start = Instant::now();
                match live_audio::Worker::spawn_prepared(audio.clone(), format.settings(), revision)
                {
                    Ok((worker, observer, ready)) => {
                        self.worker = Some(worker);
                        self.preparing = Some(Preparation {
                            observer,
                            ready,
                            result: None,
                        });
                        #[cfg(all(target_os = "android", debug_assertions))]
                        super::android_platform::audio_diagnostic(&format!(
                            "live pending prepared_age_ns={prepared_age_ns:?} preamble_ns={preamble_ns} worker_ns={}",
                            worker_start.elapsed().as_nanos()
                        ));
                        Ok(())
                    }
                    Err(reason) => {
                        audio.failed(revision, &reason);
                        self.close_after_live_error().await;
                        return;
                    }
                }
            }
            (_, false) => Err(audio_source::Error::Thread),
            _ => Ok(()),
        };
        if let Err(reason) = result {
            audio.failed(revision, &format!("Live-Audio: {reason}"));
            // No automatic reopen loop. A fresh pause/resume is required.
            self.close().await;
            return;
        }
        if self
            .preparing
            .as_ref()
            .is_some_and(|preparation| preparation.result.is_some())
        {
            let preparation = self.preparing.take().unwrap();
            let result = preparation.result.unwrap().and_then(|_| {
                // The ready event is consumed in the room loop, not awaited
                // inside preparation. Recheck consent after the actual wait.
                if audio.capture_revision() != Some(revision) {
                    return Ok(());
                }
                self.feed.set_live(Some(preparation.observer));
                #[cfg(all(target_os = "android", debug_assertions))]
                let bind_start = Instant::now();
                let result = if state_value == audio_source::State::Running {
                    Ok(())
                } else {
                    source.start_live(self.feed.clone())
                };
                #[cfg(all(target_os = "android", debug_assertions))]
                super::android_platform::audio_diagnostic(&format!(
                    "live armed bind_ns={} accepted={}",
                    bind_start.elapsed().as_nanos(),
                    result.is_ok()
                ));
                result.map_err(|error| format!("Live-Audio: {error}"))
            });
            if let Err(reason) = result {
                audio.failed(revision, &reason);
                self.close_after_live_error().await;
            }
        }
    }
    pub(crate) fn request_close(&self) {
        if let Some((source, _)) = &self.source {
            source.request_close();
        }
        self.request_live_close();
    }
    pub(crate) fn request_live_close(&self) {
        if let Some(worker) = &self.worker {
            worker.request_close();
        }
    }
    async fn close_live(&mut self) {
        self.feed.set_live(None);
        if let Some(worker) = &mut self.worker {
            worker.close().await;
        }
        self.worker.take();
        self.preparing.take();
    }
    async fn close_after_live_error(&mut self) {
        if self.feed.reserved() {
            self.close_live().await;
        } else {
            self.close().await;
        }
    }
    pub(crate) async fn close(&mut self) {
        self.request_close();
        if let Some((source, _)) = &mut self.source {
            // Even a provider error is returned only after its actual join.
            if let Err(error) = source.close().await {
                if error.blocks_reuse() {
                    self.release_error.get_or_insert(error);
                }
            }
        }
        self.feed.close();
        self.close_live().await;
        self.source.take();
        self.format = None;
    }
}
impl Drop for IdleAudio {
    fn drop(&mut self) {
        self.request_close();
        self.source.take();
        self.feed.close();
        self.worker.take();
        self.preparing.take();
    }
}

#[cfg(test)]
#[path = "idle_audio_tests.rs"]
mod tests;
