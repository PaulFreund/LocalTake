//! One room-owned live-only microphone between takes. No writer/archive access.
//! Pause, preparation and shutdown signal both children before actual joins.
use super::{audio_source, live_audio, media_recorder::Spec};
use localtake_native_core::live_audio::Audio;
use std::{sync::Arc, time::Instant};
use tokio::sync::watch;

struct Preparation {
    observer: Arc<dyn audio_source::Observer>,
    ready: live_audio::Readiness,
    result: Option<Result<(), String>>,
}
pub(crate) struct IdleAudio {
    factory: Option<audio_source::LiveFactory>,
    source: Option<(audio_source::Source, watch::Receiver<audio_source::State>)>,
    worker: Option<live_audio::Worker>,
    preparing: Option<Preparation>,
    attempted: Option<u64>,
    release_error: Option<audio_source::Error>,
}
impl IdleAudio {
    pub(crate) fn new(specs: &[Spec]) -> Self {
        Self {
            factory: Self::factory(specs),
            source: None,
            worker: None,
            preparing: None,
            attempted: None,
            release_error: None,
        }
    }
    fn factory(specs: &[Spec]) -> Option<audio_source::LiveFactory> {
        // The chosen live microphone carries the only live factory.
        specs.iter().find_map(|s| match s {
            Spec::Audio {
                live_source: Some(live),
                ..
            } => Some(live.clone()),
            _ => None,
        })
    }
    pub(crate) fn reconfigure(&mut self, specs: &[Spec]) {
        debug_assert!(self.source.is_none() && self.worker.is_none() && self.preparing.is_none());
        self.factory = Self::factory(specs);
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
    pub(crate) async fn reconcile(
        &mut self,
        origin: Instant,
        audio: &Audio,
        idle: impl Fn() -> bool + Send,
    ) {
        let revision = audio.capture_revision();
        if self.source.is_some() && (!idle() || revision != self.attempted) {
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
        if self.factory.is_some() {
            if let Some(error) = self.release_error {
                audio.failed(revision.unwrap(), &error.to_string());
                return;
            }
        }
        let Some(factory) = &self.factory else {
            return;
        };
        match factory(origin) {
            Ok(source) => self.source = Some(source),
            Err(reason) => {
                self.block_reuse(reason);
                audio.failed(revision.unwrap(), &reason.to_string());
            }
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
        let revision = self.attempted.unwrap();
        if audio.capture_revision() != Some(revision) {
            return;
        }
        let state = *state.borrow_and_update();
        let result = match state {
            audio_source::State::Prepared(format) if self.worker.is_none() && channel_open => {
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
                        self.close().await;
                        return;
                    }
                }
            }
            audio_source::State::Ended(result) => {
                result.and_then(|_| Err(audio_source::Error::Unavailable))
            }
            _ if !channel_open => Err(audio_source::Error::Thread),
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
                #[cfg(all(target_os = "android", debug_assertions))]
                let bind_start = Instant::now();
                let result = source.start_live(preparation.observer);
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
                self.close().await;
            }
        }
    }
    pub(crate) fn request_close(&self) {
        if let Some((source, _)) = &self.source {
            source.request_close();
        }
        if let Some(worker) = &self.worker {
            worker.request_close();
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
        if let Some(worker) = &mut self.worker {
            worker.close().await;
        }
        self.source.take();
        self.worker.take();
        self.preparing.take();
    }
}
impl Drop for IdleAudio {
    fn drop(&mut self) {
        self.request_close();
        self.source.take();
        self.worker.take();
        self.preparing.take();
    }
}

#[cfg(test)]
#[path = "idle_audio_tests.rs"]
mod tests;
