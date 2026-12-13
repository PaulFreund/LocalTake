use super::{Scope, Spec, Take};

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
use super::{
    CloseError, IdleAudio, PreparedTake, Provider, Quality, RetiringLive, Slot, StoppedTake,
    audio_source, live_audio, live_camera, media_take, preview, video_source,
};
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
use tokio::sync::{oneshot, watch};

#[derive(Default)]
pub(super) struct Additions {
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pending: Option<Addition>,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    errors: Vec<(Spec, Option<String>)>,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    camera_gap: Option<CameraGap>,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
struct CameraGap {
    previous_id: Arc<str>,
    previous_slot: usize,
    since: Instant,
    failed: bool,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
fn recording_exclusive_camera(slot: &Slot) -> bool {
    slot.spec.single_camera_owner()
        && !slot.retired
        && !slot.removal_requested
        && slot.writer.as_ref().is_some_and(media_take::Updates::recording)
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
struct Addition {
    spec: Spec,
    cancel: watch::Sender<bool>,
    task: Pin<Box<dyn Future<Output = Outcome> + Send>>,
    camera: Option<CameraHandover>,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
enum CameraHandover {
    Preparing {
        ready: oneshot::Receiver<()>,
        allow_open: oneshot::Sender<()>,
    },
    Retiring(oneshot::Sender<()>),
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
struct CameraOpening {
    ready: oneshot::Sender<()>,
    allowed: oneshot::Receiver<()>,
}

pub(super) enum Outcome {
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    CameraWriterReady,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    Registered(Provider, media_take::PendingTrack),
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    Failed(CloseError),
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    Cancelled,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
pub(super) enum Replacement {
    RecordOnly,
    SharedAudio,
    Audio(
        Arc<DeferredObserver<dyn audio_source::Observer>>,
        super::super::audio_worker::Settings,
    ),
    Video(
        Arc<DeferredObserver<dyn video_source::Observer>>,
        super::Settings,
    ),
}

/// A producer fixes its observer before starting. Install the replacement
/// live feed after the original writer has accepted real media.
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
pub(super) struct DeferredObserver<T: ?Sized> {
    state: Mutex<ObserverState<T>>,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
enum ObserverState<T: ?Sized> {
    Pending,
    Active(Arc<T>),
    Closed,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl<T: ?Sized> DeferredObserver<T> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(ObserverState::Pending),
        })
    }
    fn activate(&self, observer: Arc<T>) -> bool {
        let mut state = self.state.lock().unwrap();
        if !matches!(*state, ObserverState::Pending) {
            return false;
        }
        *state = ObserverState::Active(observer);
        true
    }
    fn current(&self) -> Option<Arc<T>> {
        match &*self.state.try_lock().ok()? {
            ObserverState::Active(observer) => Some(observer.clone()),
            _ => None,
        }
    }
    fn retire(&self) -> Option<Arc<T>> {
        let mut state = self.state.lock().unwrap();
        match std::mem::replace(&mut *state, ObserverState::Closed) {
            ObserverState::Active(observer) => Some(observer),
            _ => None,
        }
    }
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl audio_source::Observer for DeferredObserver<dyn audio_source::Observer> {
    fn samples(
        &self,
        settings: super::super::audio_worker::Settings,
        absolute: u64,
        values: &[f32],
    ) {
        if let Some(observer) = self.current() {
            observer.samples(settings, absolute, values);
        }
    }
    fn close(&self) {
        if let Some(observer) = self.retire() {
            observer.close();
        }
    }
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl video_source::Observer for DeferredObserver<dyn video_source::Observer> {
    fn frame(
        &self,
        settings: super::Settings,
        color: video_source::Color,
        at_us: u64,
        bytes: &[u8],
    ) {
        if let Some(observer) = self.current() {
            observer.frame(settings, color, at_us, bytes);
        }
    }
    fn close(&self) {
        if let Some(observer) = self.retire() {
            observer.close();
        }
    }
}

impl Additions {
    pub(super) async fn changed(&mut self) -> Outcome {
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        if let Some(addition) = &mut self.pending {
            if let Some(CameraHandover::Preparing { ready, .. }) = &mut addition.camera {
                tokio::select! {
                    result = ready => {
                        if result.is_ok() {
                            return Outcome::CameraWriterReady;
                        }
                        // The writer failed or was cancelled before asking to open.
                        addition.camera = None;
                    }
                    outcome = addition.task.as_mut() => return outcome,
                }
            }
            return addition.task.as_mut().await;
        }
        std::future::pending().await
    }

    pub(super) fn cancel(&self) {
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        if let Some(addition) = &self.pending {
            addition.cancel.send_replace(true);
        }
    }

    pub(super) fn reason(&self) -> impl Iterator<Item = String> + '_ {
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        return self
            .errors
            .iter()
            .filter_map(|(spec, error)| Some(format!("{}: {}", spec.label(), error.as_ref()?)))
            .chain(self.camera_gap.iter().map(|gap| {
                format!(
                    "Kamera fehlt seit {} s. Vorige Kamera im Kameramenü prüfen.",
                    gap.since.elapsed().as_secs()
                )
            }))
            .chain(self.pending.iter().filter_map(|addition| {
                (!*addition.cancel.borrow())
                    .then(|| format!("{} wird vorbereitet …", addition.spec.label()))
            }));
        #[cfg(not(any(windows, target_os = "macos", target_os = "android", target_os = "ios")))]
        std::iter::empty::<String>()
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(super) fn previous_camera_id(&self) -> Option<Arc<str>> {
        self.camera_gap.as_ref().map(|gap| gap.previous_id.clone())
    }

    pub(super) fn camera_gap_since(&self) -> Option<std::time::Instant> {
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        return self.camera_gap.as_ref().map(|gap| gap.since);
        #[cfg(not(any(windows, target_os = "macos", target_os = "android", target_os = "ios")))]
        None
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn remember_error(&mut self, spec: Spec, error: Option<String>) {
        if spec.single_camera_owner()
            && let Some(gap) = &mut self.camera_gap
        {
            gap.failed = true;
        }
        self.errors.push((spec, error));
    }
}

impl Take {
    pub(super) fn queue_addition(&mut self, desired: &[Spec], scope: &Scope) -> bool {
        #[cfg(not(any(windows, target_os = "macos", target_os = "android", target_os = "ios")))]
        {
            let _ = (desired, scope);
            false
        }
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        {
            if !self.recording || self.closing.is_some() {
                return false;
            }
            let before = self.additions.errors.len();
            self.additions.errors.retain(|(previous, _)| {
                desired
                    .iter()
                    .any(|spec| spec.same_device_request(previous))
            });
            let mut errors_changed = self.additions.errors.len() != before;
            if let Some(addition) = &self.additions.pending {
                if !desired
                    .iter()
                    .any(|spec| spec.same_device_choice(&addition.spec))
                {
                    return !addition.cancel.send_replace(true) || errors_changed;
                }
                return self.allow_camera_open() || errors_changed;
            }
            let (Some(worker), Some(archive), Some(plan), Some(quality)) =
                (&self.worker, &scope.archive, &self.plan, self.quality)
            else {
                return errors_changed;
            };
            for spec in desired {
                if !spec.is_device()
                    || self.slots.iter().chain(&self.unprepared).any(|slot| {
                        (slot.provider.is_some() || slot.removal_pending)
                            && (slot.spec.same_device_choice(spec) || slot.spec.same_endpoint(spec))
                    })
                    || self
                        .additions
                        .errors
                        .iter()
                        .any(|(failed, _)| spec.same_device_request(failed))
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
                        let previous = self
                            .slots
                            .iter()
                            .filter(|slot| slot.spec.same_device_slot(spec))
                            .count();
                        let label = if previous == 0 {
                            spec.label().to_owned()
                        } else {
                            format!("{} ({})", spec.label(), previous + 1)
                        };
                        let (camera, opening) = if spec.single_camera_owner() {
                            let (ready_tx, ready) = oneshot::channel();
                            let (allow_open, allowed) = oneshot::channel();
                            (
                                Some(CameraHandover::Preparing { ready, allow_open }),
                                Some(CameraOpening {
                                    ready: ready_tx,
                                    allowed,
                                }),
                            )
                        } else {
                            (None, None)
                        };
                        let task = Box::pin(prepare_device(
                            spec.clone(),
                            label,
                            setup,
                            plan.clone(),
                            quality,
                            scope.audio.state().allowed,
                            cancelled,
                            opening,
                        ));
                        self.additions.pending = Some(Addition {
                            spec: spec.clone(),
                            cancel,
                            task,
                            camera,
                        });
                        return true;
                    }
                    Err(error) => {
                        self.additions.remember_error(spec.clone(), Some(error));
                        errors_changed = true;
                    }
                }
            }
            errors_changed
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn retire_camera_for_replacement(&mut self, in_recording: bool) {
        let addition = self.additions.pending.as_mut().unwrap();
        let Some(CameraHandover::Preparing { allow_open, .. }) = addition.camera.take() else {
            return;
        };
        if !in_recording || *addition.cancel.borrow() {
            return;
        }
        addition.camera = Some(CameraHandover::Retiring(allow_open));
        let at = Instant::now();
        for index in 0..self.slots.len() {
            let slot = &self.slots[index];
            if let Some(camera) = slot.spec.device_id().filter(|device| device.single_camera_owner)
                && slot.provider.is_some()
            {
                let previous_id = camera.id.clone();
                if self.request_device_close(index, at) && self.additions.camera_gap.is_none() {
                    self.additions.camera_gap = Some(CameraGap {
                        previous_id,
                        previous_slot: index,
                        since: at,
                        failed: false,
                    });
                }
            }
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn allow_camera_open(&mut self) -> bool {
        let addition = self.additions.pending.as_mut().unwrap();
        if !matches!(addition.camera, Some(CameraHandover::Retiring(_)))
            || *addition.cancel.borrow()
            || self.slots.iter().any(|slot| {
                slot.spec.single_camera_owner() && (slot.provider.is_some() || slot.removal_pending)
            })
        {
            return false;
        }
        let Some(CameraHandover::Retiring(allow_open)) = addition.camera.take() else {
            unreachable!()
        };
        let _ = allow_open.send(());
        true
    }

    pub(super) fn complete_addition(&mut self, outcome: Outcome, scope: Option<&Scope>) {
        #[cfg(not(any(windows, target_os = "macos", target_os = "android", target_os = "ios")))]
        {
            let _ = scope;
            match outcome {}
        }
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        {
            if matches!(outcome, Outcome::CameraWriterReady) {
                self.retire_camera_for_replacement(scope.is_some());
                return;
            }
            let addition = self
                .additions
                .pending
                .take()
                .expect("completion owns a pending device");
            match outcome {
                Outcome::CameraWriterReady => unreachable!(),
                Outcome::Failed(error) => {
                    if let Some(blocker) = error.audio_blocker() {
                        self.audio_release_error.get_or_insert(blocker);
                    }
                    self.additions
                        .remember_error(addition.spec, Some(error.message()));
                }
                Outcome::Cancelled => {}
                Outcome::Registered(provider, track) => {
                    let replacing = self.slots.iter().any(|slot| {
                        slot.spec.same_device_slot(&addition.spec)
                            && !slot.removal_requested
                            && slot.provider.is_some()
                    });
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
                        removal_pending: false,
                        replacement: replacing.then_some(Replacement::RecordOnly),
                        error: None,
                    });
                    let result = if let Some(scope) = scope.filter(|_| !*addition.cancel.borrow()) {
                        let view = if replacing {
                            self.defer_replacement(index)
                        } else {
                            self.bind_added_views(index, scope)
                        };
                        view.and_then(|()| {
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

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(super) fn reject_device(&mut self, index: usize) {
        // The adopted slot already reports this error. Keep its exact request
        // here so an explicit retry can proceed after the device joins.
        self.additions
            .remember_error(self.slots[index].spec.clone(), None);
    }

    pub(super) fn advance_replacement(&mut self, index: usize, desired: &[Spec], scope: &Scope) {
        #[cfg(not(any(windows, target_os = "macos", target_os = "android", target_os = "ios")))]
        let _ = (index, desired, scope);
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        {
            if recording_exclusive_camera(&self.slots[index]) {
                self.close_camera_gap();
            }
            let slot = &self.slots[index];
            if slot.replacement.is_none()
                || !slot
                    .writer
                    .as_ref()
                    .is_some_and(media_take::Updates::recording)
            {
                return;
            }
            let at = Instant::now();
            if !desired
                .iter()
                .any(|spec| slot.spec.same_device_choice(spec))
            {
                self.request_device_close(index, at);
                return;
            }
            let spec = slot.spec.clone();
            for previous in 0..index {
                if self.slots[previous].spec.same_device_slot(&spec) {
                    self.request_device_close(previous, at);
                }
            }
            let replacement = self.slots[index].replacement.take().unwrap();
            self.activate_replacement(index, replacement, scope);
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn close_camera_gap(&mut self) {
        if let Some(gap) = self.additions.camera_gap.take()
            && let Some(worker) = &mut self.worker
        {
            worker.record_camera_gap(gap.previous_slot, gap.since.elapsed());
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(super) fn finish_camera_gap(&mut self, stop: Option<&StoppedTake>) -> Option<&'static str> {
        let gap = self.additions.camera_gap.take()?;
        let worker = self.worker.as_mut()?;
        let duration = stop.map_or_else(
            || gap.since.elapsed(),
            |stop| {
                let origin = stop.started().prepared().origin();
                let since_ms = gap.since.saturating_duration_since(origin).as_secs_f64() * 1000.;
                Duration::from_secs_f64((stop.local_stop_ms() - since_ms).max(0.) / 1000.)
            },
        );
        if duration.is_zero() {
            return None;
        }
        worker.record_camera_gap(gap.previous_slot, duration);
        // Match the recording-window tolerance for a pending handover. An
        // opening error is conclusive as soon as the old camera has stopped.
        let tolerance_ms = worker.tracks[gap.previous_slot]
            .frame_rate
            .map_or(250., |fps| (2000. / fps).max(250.));
        if (gap.failed || duration.as_secs_f64() * 1000. > tolerance_ms)
            && !self.slots.iter().any(recording_exclusive_camera)
        {
            let reason = "Kamera bis zum Stopp ausgefallen.";
            worker.record_issue(reason.into());
            return Some(reason);
        }
        None
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn defer_replacement(&mut self, index: usize) -> Result<(), String> {
        let slot = &mut self.slots[index];
        match slot.provider.as_ref().unwrap() {
            Provider::Audio(source, state) if slot.spec.live_choice() => {
                let audio_source::State::Prepared(format) = *state.borrow() else {
                    return Err("Mikrofonformat vor Livebindung nicht vorbereitet.".into());
                };
                let observer = DeferredObserver::<dyn audio_source::Observer>::new();
                source
                    .observe(observer.clone())
                    .map_err(|error| error.to_string())?;
                slot.replacement = Some(Replacement::Audio(observer, format.settings()));
            }
            Provider::SharedAudio(_, Some(_)) => {
                slot.replacement = Some(Replacement::SharedAudio);
            }
            Provider::Video(source, _) if slot.spec.live_choice() => {
                let observer = DeferredObserver::<dyn video_source::Observer>::new();
                source
                    .observe(observer.clone())
                    .map_err(|error| error.to_string())?;
                slot.replacement = Some(Replacement::Video(observer, source.settings()));
            }
            Provider::Video(source, _) => {
                source
                    .observe(Arc::new(preview::side::Sink::new(slot.spec.label().into())))
                    .map_err(|error| error.to_string())?;
            }
            _ => {}
        }
        Ok(())
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn activate_replacement(&mut self, index: usize, replacement: Replacement, scope: &Scope) {
        let slot = &mut self.slots[index];
        match replacement {
            Replacement::SharedAudio => {
                if let Some(Provider::SharedAudio(_, Some(owner))) = &mut slot.provider {
                    slot.sends_live = owner.attach_live(&scope.audio);
                }
            }
            Replacement::Audio(observer, settings)
                if self.live_audio.is_none() && scope.audio.state().allowed =>
            {
                match live_audio::Worker::spawn(scope.audio.clone(), settings) {
                    Ok((worker, input)) => {
                        if observer.activate(Arc::new(input)) {
                            self.live_audio = Some(worker);
                            slot.sends_live = true;
                        } else {
                            worker.request_close();
                            self.retiring_live.push(RetiringLive::Audio(worker));
                        }
                    }
                    Err(error) => {
                        if let Some(revision) = scope.audio.capture_revision() {
                            scope.audio.failed(revision, &error);
                        }
                    }
                }
            }
            Replacement::Video(observer, settings) => {
                let preview = self.preview.as_ref().map(|hub| {
                    hub.source(slot.spec.label().into()) as Arc<dyn video_source::Observer>
                });
                let (mut worker, mut live) = (None, None);
                if self.live.is_none() && scope.camera.state().allowed {
                    match live_camera::Worker::spawn(scope.camera.clone(), settings) {
                        Ok((owner, input)) => {
                            worker = Some(owner);
                            live = Some(input);
                        }
                        Err(error) => {
                            if let Some(revision) = scope.camera.capture_revision() {
                                scope.camera.failed(revision, &error);
                            }
                        }
                    }
                }
                if observer.activate(Arc::new(live_camera::Views { preview, live })) {
                    if let Some(worker) = worker {
                        self.live = Some(worker);
                        slot.sends_live = true;
                    }
                } else if let Some(worker) = worker {
                    worker.request_close();
                    self.retiring_live.push(RetiringLive::Camera(worker));
                }
            }
            _ => {}
        }
    }

    pub(super) async fn finish_addition(&mut self) {
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        while self.additions.pending.is_some() {
            let result = self.additions.changed().await;
            self.complete_addition(result, None);
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn bind_added_views(&mut self, index: usize, scope: &Scope) -> Result<(), String> {
        let slot = &mut self.slots[index];
        let chosen = slot.spec.live_choice();
        match slot.provider.as_mut().unwrap() {
            Provider::SharedAudio(_, Some(owner)) => {
                slot.sends_live = owner.attach_live(&scope.audio);
            }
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

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
#[derive(Default)]
struct Candidate {
    // The owners stay here on a cancelled readiness check. The provider
    // retires before the provisional writer on both async cleanup and Drop.
    provider: Option<Provider>,
    microphone: Option<Box<IdleAudio>>,
    track: Option<media_take::PendingTrack>,
}

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
async fn prepare_device(
    spec: Spec,
    label: String,
    setup: media_take::TrackPreparation,
    plan: PreparedTake,
    quality: Quality,
    allow_live_audio: bool,
    mut cancelled: watch::Receiver<bool>,
    opening: Option<CameraOpening>,
) -> Outcome {
    let mut device = Candidate::default();
    let prepared = tokio::select! { biased;
        _ = cancelled.wait_for(|requested| *requested) => Ok(false),
        ready = device.prepare(spec, label, &setup, plan, quality, allow_live_audio, opening) => ready.map(|()| true),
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

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl Candidate {
    async fn prepare(
        &mut self,
        spec: Spec,
        label: String,
        setup: &media_take::TrackPreparation,
        plan: PreparedTake,
        quality: Quality,
        allow_live_audio: bool,
        opening: Option<CameraOpening>,
    ) -> Result<(), CloseError> {
        let (track_spec, open_video) = match spec {
            spec @ Spec::Audio { live_source: Some(_), .. } if allow_live_audio => {
                let microphone = self
                    .microphone
                    .insert(Box::new(IdleAudio::new(std::slice::from_ref(&spec))));
                let original = microphone
                    .prepare_original(&plan)
                    .await
                    .map_err(CloseError::Audio)?;
                let settings = original.format().settings();
                self.provider = Some(Provider::SharedAudio(original, self.microphone.take()));
                (media_take::TrackSpec::Audio { label, settings }, None)
            }
            Spec::Audio { source, .. } => {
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
                source, settings, ..
            } => {
                let settings = settings(quality);
                (
                    media_take::TrackSpec::Video { label, settings },
                    Some((source, settings)),
                )
            }
            #[cfg(any(target_os = "ios", test))]
            Spec::IosCamera {
                source,
                settings,
                orientation,
                #[cfg(test)]
                codec,
                ..
            } => {
                let settings = settings(quality);
                (
                    media_take::TrackSpec::IosCamera {
                        label,
                        settings,
                        orientation,
                        #[cfg(test)]
                        codec,
                    },
                    Some((source, settings)),
                )
            }
            #[cfg(any(target_os = "macos", test))]
            Spec::MacCamera {
                source,
                settings,
                #[cfg(test)]
                codec,
                ..
            } => {
                let settings = settings(quality);
                (
                    media_take::TrackSpec::MacCamera {
                        label,
                        settings,
                        #[cfg(test)]
                        codec,
                    },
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
            if let Some(opening) = opening {
                let closed = || CloseError::Other("Kamerafreigabe beendet.".into());
                opening.ready.send(()).map_err(|_| closed())?;
                opening.allowed.await.map_err(|_| closed())?;
            }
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
        if let Some(microphone) = &self.microphone {
            microphone.request_close();
        }
        if let Some(track) = &self.track {
            track.request_close();
        }
        let result = match &mut self.provider {
            Some(provider) => provider.close().await,
            None => Ok(()),
        };
        let result = if let Some(microphone) = &mut self.microphone {
            microphone.close().await;
            microphone
                .reuse_error()
                .map_or(result, |error| Err(CloseError::Audio(error)))
        } else {
            result
        };
        if let Some(track) = &mut self.track {
            track.close().await;
        }
        result
    }
}
