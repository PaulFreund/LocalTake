//! Room-owned first-camera feed between takes. No original writer or take.
//! Explicit pause/prepare/shutdown retire observers before actual child joins.
use super::{live_camera, media_recorder::Spec, preview, video_source};
use localtake_native_core::live::Camera;
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// Automatic reopenings of an ended idle capture within RESTART_WINDOW.
const RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    live: Option<u64>,
    local: Option<u64>,
}
pub(crate) struct IdleVideo {
    factory: Option<video_source::LiveFactory>,
    label: String,
    preview: Option<preview::Hub>,
    source: Option<(video_source::Source, watch::Receiver<video_source::State>)>,
    worker: Option<live_camera::Worker>,
    attempted: Option<Request>,
    restarts: Vec<Instant>,
}
impl IdleVideo {
    pub(crate) fn new(specs: &[Spec], preview: Option<preview::Hub>) -> Self {
        // The chosen live camera (the generic spec with a live factory) first.
        let chosen = specs.iter().find_map(|s| match s {
            Spec::Video {
                live_source: Some(live),
                label,
                ..
            } => Some((Some(live.clone()), label.clone())),
            #[cfg(any(target_os = "ios", test))]
            Spec::IosCamera {
                live_source: Some(live),
                label,
                ..
            } => Some((Some(live.clone()), label.clone())),
            #[cfg(any(target_os = "macos", test))]
            Spec::MacCamera {
                live_source: Some(live),
                label,
                ..
            } => Some((Some(live.clone()), label.clone())),
            _ => None,
        });
        let (factory, label) = chosen
            .or_else(|| specs.iter().find_map(|s| match s {
                Spec::Video {
                    live_source, label, ..
                } => Some((live_source.clone(), label.clone())),
                #[cfg(any(target_os = "ios", test))]
                Spec::IosCamera {
                    live_source, label, ..
                } => Some((live_source.clone(), label.clone())),
                #[cfg(any(target_os = "macos", test))]
                Spec::MacCamera {
                    live_source, label, ..
                } => Some((live_source.clone(), label.clone())),
                _ => None,
            }))
            .unwrap_or_default();
        Self {
            factory,
            label,
            preview,
            source: None,
            worker: None,
            attempted: None,
            restarts: Vec::new(),
        }
    }
    fn request(&self, camera: &Camera) -> Option<Request> {
        let request = Request {
            live: camera.capture_revision(),
            local: self
                .preview
                .as_ref()
                .and_then(preview::Hub::capture_revision),
        };
        (request.live.is_some() || request.local.is_some()).then_some(request)
    }
    fn failed(&self, request: Request, camera: &Camera, reason: &str) {
        let reason = format!("Kameravorschau/Live vor oder nach Aufnahme: {reason}");
        if let Some(rev) = request.live {
            camera.failed(rev, &reason);
        }
        if let (Some(hub), Some(rev)) = (&self.preview, request.local) {
            hub.failed(rev, &reason);
        }
    }
    pub(crate) async fn reconcile(
        &mut self,
        origin: Instant,
        camera: &Camera,
        idle: impl Fn() -> bool + Send,
    ) {
        let request = self.request(camera);
        let failed = !camera.state().error.is_empty();
        // A broken live encoder must not stop a separately consented local view.
        if idle()
            && request == self.attempted
            && request.is_some_and(|r| r.local.is_some())
            && failed
        {
            if let Some(worker) = &mut self.worker {
                worker.close().await;
            }
            self.worker.take();
        }
        let request = self.request(camera);
        if self.source.is_some()
            && (!idle()
                || request != self.attempted
                || failed && request.is_some_and(|r| r.local.is_none()))
        {
            self.close().await;
        }
        // Consent, room shutdown and channel closure can change during a join.
        let request = self.request(camera);
        if !idle() || request.is_none() {
            self.attempted = None;
            return;
        }
        if self.attempted == request {
            return;
        }
        self.attempted = request;
        let request = request.unwrap();
        let Some(factory) = &self.factory else {
            self.failed(
                request,
                camera,
                &video_source::Error::Unavailable.to_string(),
            );
            return;
        };
        if request.live.is_some_and(|rev| !camera.preparing(rev)) {
            return;
        }
        match factory(origin) {
            Ok(source) => self.source = Some(source),
            Err(reason) => self.failed(request, camera, &reason.to_string()),
        }
    }
    pub(crate) async fn changed(&mut self) -> bool {
        match &mut self.source {
            Some((_, state)) => state.changed().await.is_ok(),
            None => std::future::pending().await,
        }
    }
    pub(crate) async fn advance(&mut self, camera: &Camera, channel_open: bool) {
        let request = self.attempted;
        if self.request(camera) != request {
            return;
        }
        let Some((source, state)) = &mut self.source else {
            return;
        };
        let request = request.unwrap();
        let state = *state.borrow_and_update();
        let result = match state {
            video_source::State::Prepared if self.worker.is_none() && channel_open => {
                let preview = self.preview.as_ref().map(|hub| {
                    (if let Some(rev) = request.local {
                        hub.idle_source(self.label.clone(), rev)
                    } else {
                        hub.live_source(self.label.clone(), camera.clone(), request.live.unwrap())
                    }) as std::sync::Arc<dyn video_source::Observer>
                });
                if let Some(revision) = request.live {
                    match live_camera::Worker::spawn(camera.clone(), source.settings()) {
                        Ok((worker, input)) => {
                            self.worker = Some(worker);
                            source.start_live(input.views_at_revision(revision, preview))
                        }
                        Err(reason) => {
                            camera.failed(revision, &reason);
                            if request.local.is_some() {
                                source.start_live(preview.unwrap())
                            } else {
                                Err(video_source::Error::Thread)
                            }
                        }
                    }
                } else {
                    source.start_live(preview.unwrap())
                }
            }
            video_source::State::Ended(result) => {
                result.and_then(|_| Err(video_source::Error::Unavailable))
            }
            _ if !channel_open => Err(video_source::Error::Thread),
            _ => Ok(()),
        };
        if let Err(reason) = result {
            let ended = matches!(state, video_source::State::Ended(_));
            self.close().await;
            // A capture that ended by itself (driver stall, capture-card
            // signal change) is reopened like a manual "Kamera aus/an", at
            // most RESTARTS times a minute; only then is the failure shown
            // (Paul, 02.12.). Takes do not use this idle owner.
            let now = Instant::now();
            self.restarts.retain(|at| now.duration_since(*at) < RESTART_WINDOW);
            if ended && channel_open && self.restarts.len() < RESTARTS && self.restart(request, camera) {
                self.restarts.push(now);
                self.attempted = None;
            } else {
                self.failed(request, camera, &reason.to_string());
            }
        }
    }
    /// New capture revisions for the same consent, so the next reconcile opens
    /// a fresh source. False when the request is no longer current.
    fn restart(&self, request: Request, camera: &Camera) -> bool {
        let mut restarted = false;
        if let Some(rev) = request.live {
            restarted |= camera.restart(rev);
        }
        if let (Some(hub), Some(rev)) = (&self.preview, request.local) {
            restarted |= hub.restart(rev);
        }
        restarted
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
            let _ = source.close().await;
        }
        if let Some(worker) = &mut self.worker {
            worker.close().await;
        }
        self.source.take();
        self.worker.take();
    }
}
impl Drop for IdleVideo {
    fn drop(&mut self) {
        self.request_close();
        self.source.take();
        self.worker.take();
    }
}

#[cfg(test)]
#[path = "idle_video_tests.rs"]
mod tests;
