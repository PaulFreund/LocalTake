use super::{Scope, Spec, Take};

#[cfg(windows)]
use super::{
    CloseError, PreparedTake, Provider, Quality, Slot, audio_source, live_audio, live_camera,
    media_take, preview, video_source,
};
#[cfg(windows)]
use std::{future::Future, pin::Pin, sync::Arc};
#[cfg(windows)]
use tokio::sync::watch;

#[derive(Default)]
pub(super) struct Additions {
    #[cfg(windows)]
    pending: Option<Addition>,
    #[cfg(windows)]
    errors: Vec<(String, String)>,
}

#[cfg(windows)]
struct Addition {
    spec: Spec,
    cancel: watch::Sender<bool>,
    task: Pin<Box<dyn Future<Output = Outcome> + Send>>,
}

pub(super) enum Outcome {
    #[cfg(windows)]
    Registered(Provider, media_take::PendingTrack),
    #[cfg(windows)]
    Failed(CloseError),
    #[cfg(windows)]
    Cancelled,
}

impl Additions {
    pub(super) async fn changed(&mut self) -> Outcome {
        #[cfg(windows)]
        if let Some(addition) = &mut self.pending {
            return addition.task.as_mut().await;
        }
        std::future::pending().await
    }

    pub(super) fn cancel(&self) {
        #[cfg(windows)]
        if let Some(addition) = &self.pending {
            addition.cancel.send_replace(true);
        }
    }

    pub(super) fn reason(&self) -> impl Iterator<Item = String> + '_ {
        #[cfg(windows)]
        return self
            .errors
            .iter()
            .map(|(label, error)| format!("{label}: {error}"))
            .chain(self.pending.iter().filter_map(|addition| {
                (!*addition.cancel.borrow())
                    .then(|| format!("{} wird vorbereitet …", addition.spec.label()))
            }));
        #[cfg(not(windows))]
        std::iter::empty::<String>()
    }
}

impl Take {
    pub(super) fn queue_addition(&mut self, desired: &[Spec], scope: &Scope) -> bool {
        #[cfg(not(windows))]
        {
            let _ = (desired, scope);
            false
        }
        #[cfg(windows)]
        {
            if !self.recording || self.closing.is_some() {
                return false;
            }
            let before = self.additions.errors.len();
            self.additions
                .errors
                .retain(|(label, _)| desired.iter().any(|spec| spec.label() == label));
            let mut errors_changed = self.additions.errors.len() != before;
            if let Some(addition) = &self.additions.pending {
                if !desired
                    .iter()
                    .any(|spec| spec.same_device_slot(&addition.spec))
                {
                    return !addition.cancel.send_replace(true) || errors_changed;
                }
                return errors_changed;
            }
            let (Some(worker), Some(archive), Some(plan), Some(quality)) =
                (&self.worker, &scope.archive, &self.plan, self.quality)
            else {
                return errors_changed;
            };
            for spec in desired {
                if !spec.is_device()
                    || self
                        .slots
                        .iter()
                        .any(|slot| slot.spec.same_device_slot(spec))
                    || self
                        .additions
                        .errors
                        .iter()
                        .any(|(label, _)| label == spec.label())
                {
                    continue;
                }
                let setup = match self.audio_release_error {
                    Some(error) if matches!(spec, Spec::Audio { .. }) => Err(error.to_string()),
                    _ => worker
                        .track_preparation(archive.clone())
                        .map_err(|error| error.to_string()),
                };
                match setup {
                    Ok(setup) => {
                        let (cancel, cancelled) = watch::channel(false);
                        let task = Box::pin(prepare_device(
                            spec.clone(),
                            setup,
                            plan.clone(),
                            quality,
                            cancelled,
                        ));
                        self.additions.pending = Some(Addition {
                            spec: spec.clone(),
                            cancel,
                            task,
                        });
                        return true;
                    }
                    Err(error) => {
                        self.additions.errors.push((spec.label().into(), error));
                        errors_changed = true;
                    }
                }
            }
            errors_changed
        }
    }

    pub(super) fn complete_addition(&mut self, outcome: Outcome, scope: Option<&Scope>) {
        #[cfg(not(windows))]
        {
            let _ = scope;
            match outcome {}
        }
        #[cfg(windows)]
        {
            let addition = self
                .additions
                .pending
                .take()
                .expect("completion owns a pending device");
            match outcome {
                Outcome::Failed(error) => {
                    if let Some(blocker) = error.audio_blocker() {
                        self.audio_release_error.get_or_insert(blocker);
                    }
                    self.additions
                        .errors
                        .push((addition.spec.label().into(), error.message()));
                }
                Outcome::Cancelled => {}
                Outcome::Registered(provider, track) => {
                    let worker = self
                        .worker
                        .as_mut()
                        .expect("registered track belongs to the active writer");
                    let (index, input, updates) = worker.adopt_track(track);
                    self.slots.push(Slot {
                        spec: addition.spec,
                        provider: Some(provider),
                        writer: Some(updates),
                        sends_live: false,
                        retired: false,
                        removal_requested: false,
                        error: None,
                    });
                    let result = if let Some(scope) = scope.filter(|_| !*addition.cancel.borrow()) {
                        self.bind_added_views(index, scope).and_then(|()| {
                            let start = self
                                .worker
                                .as_mut()
                                .unwrap()
                                .start_added_track(index)
                                .map_err(|error| error.to_string())?;
                            self.slots[index]
                                .provider
                                .as_ref()
                                .unwrap()
                                .start(start, input)
                        })
                    } else {
                        Err("Auswahl vor dem Start der neuen Spur beendet.".into())
                    };
                    if let Err(error) = result {
                        self.retire(index, error);
                    }
                }
            }
        }
    }

    pub(super) async fn finish_addition(&mut self) {
        #[cfg(windows)]
        if self.additions.pending.is_some() {
            let result = self.additions.changed().await;
            self.complete_addition(result, None);
        }
    }

    #[cfg(windows)]
    fn bind_added_views(&mut self, index: usize, scope: &Scope) -> Result<(), String> {
        let slot = &mut self.slots[index];
        let chosen = slot.spec.live_choice();
        match slot.provider.as_ref().unwrap() {
            Provider::Audio(source, state)
                if chosen && self.live_audio.is_none() && scope.audio.state().allowed =>
            {
                let audio_source::State::Prepared(format) = *state.borrow() else {
                    return Err("Mikrofonformat vor Livebindung nicht vorbereitet.".into());
                };
                match live_audio::Worker::spawn(scope.audio.clone(), format.settings()) {
                    Ok((worker, input)) => {
                        self.live_audio = Some(worker);
                        slot.sends_live = true;
                        source
                            .observe(Arc::new(input))
                            .map_err(|error| error.to_string())?;
                    }
                    Err(error) => {
                        if let Some(revision) = scope.audio.capture_revision() {
                            scope.audio.failed(revision, &error);
                        }
                    }
                }
            }
            Provider::Video(source, _) if chosen && self.live.is_none() => {
                let preview = self.preview.as_ref().map(|hub| {
                    hub.source(slot.spec.label().into()) as Arc<dyn video_source::Observer>
                });
                let mut live = None;
                if scope.camera.state().allowed {
                    match live_camera::Worker::spawn(scope.camera.clone(), source.settings()) {
                        Ok((worker, input)) => {
                            self.live = Some(worker);
                            slot.sends_live = true;
                            live = Some(input);
                        }
                        Err(error) => {
                            if let Some(revision) = scope.camera.capture_revision() {
                                scope.camera.failed(revision, &error);
                            }
                        }
                    }
                }
                if preview.is_some() || live.is_some() {
                    source
                        .observe(Arc::new(live_camera::Views { preview, live }))
                        .map_err(|error| error.to_string())?;
                }
            }
            Provider::Video(source, _) => {
                let _ =
                    source.observe(Arc::new(preview::side::Sink::new(slot.spec.label().into())));
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(windows)]
#[derive(Default)]
struct Candidate {
    // Both owners stay here on a cancelled readiness check. The provider
    // retires before the provisional writer on both async cleanup and Drop.
    provider: Option<Provider>,
    track: Option<media_take::PendingTrack>,
}

#[cfg(windows)]
async fn prepare_device(
    spec: Spec,
    setup: media_take::TrackPreparation,
    plan: PreparedTake,
    quality: Quality,
    mut cancelled: watch::Receiver<bool>,
) -> Outcome {
    let mut device = Candidate::default();
    let prepared = tokio::select! { biased;
        _ = cancelled.wait_for(|requested| *requested) => Ok(false),
        ready = device.prepare(spec, &setup, plan, quality) => ready.map(|()| true),
    };
    let admitted = match prepared {
        Ok(true) => setup
            .registration
            .add(device.track.as_ref().unwrap().track.clone(), cancelled)
            .await
            .map_err(|error| CloseError::Other(error.to_string())),
        other => other,
    };
    if matches!(admitted, Ok(true)) {
        return Outcome::Registered(
            device.provider.take().unwrap(),
            device.track.take().unwrap(),
        );
    }
    let release = device.close().await;
    match (admitted, release) {
        (_, Err(error)) => Outcome::Failed(error),
        (Err(error), Ok(())) => Outcome::Failed(error),
        (Ok(_), Ok(())) => Outcome::Cancelled,
    }
}

#[cfg(windows)]
impl Candidate {
    async fn prepare(
        &mut self,
        spec: Spec,
        setup: &media_take::TrackPreparation,
        plan: PreparedTake,
        quality: Quality,
    ) -> Result<(), CloseError> {
        let (track_spec, open_video) = match spec {
            Spec::Audio { source, label, .. } => {
                let (source, updates) = source(plan.clone()).map_err(CloseError::Audio)?;
                self.provider = Some(Provider::Audio(source, updates));
                self.provider_ready().await?;
                let Some(Provider::Audio(_, updates)) = &self.provider else {
                    unreachable!()
                };
                let audio_source::State::Prepared(format) = *updates.borrow() else {
                    return Err(CloseError::Other(
                        "Mikrofonformat nicht vorbereitet.".into(),
                    ));
                };
                (
                    media_take::TrackSpec::Audio {
                        label,
                        settings: format.settings(),
                    },
                    None,
                )
            }
            Spec::Video {
                source,
                label,
                settings,
                ..
            } => {
                let settings = settings(quality);
                (
                    media_take::TrackSpec::Video { label, settings },
                    Some((source, settings)),
                )
            }
            _ => {
                return Err(CloseError::Other(
                    "Aufnahmequelle kann nicht hinzugefügt werden.".into(),
                ));
            }
        };
        self.track = Some(
            setup
                .spawn(track_spec)
                .map_err(|e| CloseError::Other(e.to_string()))?,
        );
        let track = self.track.as_mut().unwrap();
        track
            .ready()
            .await
            .map_err(|e| CloseError::Other(e.to_string()))?;
        if let Some((source, settings)) = open_video {
            let media_take::Input::Video(input) = track.input.clone() else {
                unreachable!()
            };
            let (source, updates) =
                source(plan, settings, input).map_err(|e| CloseError::Other(e.to_string()))?;
            self.provider = Some(Provider::Video(source, updates));
            self.provider_ready().await?;
        }
        Ok(())
    }

    async fn provider_ready(&mut self) -> Result<(), CloseError> {
        let provider = self.provider.as_mut().unwrap();
        loop {
            if provider.prepared() {
                return Ok(());
            }
            if let Some(error) = provider.ended() {
                return Err(CloseError::Other(error));
            }
            if !provider.changed().await {
                return Err(CloseError::Other(
                    "Aufnahmequelle vor der Vorbereitung beendet.".into(),
                ));
            }
        }
    }

    async fn close(&mut self) -> Result<(), CloseError> {
        if let Some(provider) = &self.provider {
            provider.request_close();
        }
        if let Some(track) = &self.track {
            track.request_close();
        }
        let result = match &mut self.provider {
            Some(provider) => provider.close().await,
            None => Ok(()),
        };
        if let Some(track) = &mut self.track {
            track.close().await;
        }
        result
    }
}
