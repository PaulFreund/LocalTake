//! Recording-wide writer ownership. Each track has its own bounded worker and
//! clock; only this owner publishes completion after every actual worker join.
//! Callers must retire/join capture producers before closing the take.
use super::{audio_worker as audio, video_encoder, video_worker as video};
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    originals::{
        Archive, CaptureWindow, Completion, Kind, MeasuredClock, OriginalError, Recording, Report,
        SourceState, SourceStatus, Track, TrackWindow,
    },
};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{oneshot, watch};
use uuid::Uuid;

pub(crate) const MAX_TRACKS: usize = 8;
const RESUMED_GAP: &str = "Die lokale Aufnahme wurde durch einen Programmneustart unterbrochen.";

fn bounded_completion_text(text: &str, utf16_limit: usize) -> String {
    text.chars()
        .scan(utf16_limit, |remaining, character| {
            *remaining = remaining.checked_sub(character.len_utf16())?;
            Some(character)
        })
        .collect()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    State,
    Thread,
    Video(video::Error),
    Audio(audio::Error),
    Archive(OriginalError),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => f.write_str("Aufnahmespuren oder Aufnahmeplan ungültig."),
            Self::State => f.write_str("Aufnahme ist nicht für diesen Auftrag bereit."),
            Self::Thread => {
                f.write_str("Aufnahmeeigentümer konnte nicht bestätigt beendet werden.")
            }
            Self::Video(e) => e.fmt(f),
            Self::Audio(e) => e.fmt(f),
            Self::Archive(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<OriginalError> for Error {
    fn from(value: OriginalError) -> Self {
        Self::Archive(value)
    }
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Clone)]
pub(crate) enum TrackSpec {
    Video {
        label: String,
        settings: video_encoder::Settings,
    },
    /// Explicit ordered iOS original; never inferred from camera labels.
    #[cfg(any(target_os = "ios", test))]
    IosCamera {
        label: String,
        settings: video_encoder::Settings,
        orientation: crate::video_source::ios::orientation::Orientation,
        #[cfg(test)]
        codec: Option<video::codec::Synthetic>,
    },
    /// Private ordered AVFoundation original; never inferred from a label.
    #[cfg(any(target_os = "macos", test))]
    MacCamera {
        label: String,
        settings: video_encoder::Settings,
        #[cfg(test)]
        codec: Option<video::codec::Synthetic>,
    },
    #[cfg(any(target_os = "macos", test))]
    MacScreen {
        label: String,
        settings: video_encoder::Settings,
        revision: u64,
        #[cfg(test)]
        codec: Option<video_encoder::macos::screen::session_fixture::Factory>,
    },
    /// Distinct original identity. This does not consent to/open OS capture.
    #[cfg(any(target_os = "android", test))]
    AndroidScreen {
        label: String,
        settings: video_encoder::Settings,
        revision: u64,
        #[cfg(test)]
        codec: Option<video::codec::Synthetic>,
    },
    #[cfg(windows)]
    Screen {
        label: String,
        settings: video_encoder::Settings,
    },
    Audio {
        label: String,
        settings: audio::Settings,
    },
}
#[derive(Clone)]
pub(crate) enum Input {
    Video(video::Input),
    /// The actual original source alone queues Start and, after its OS join,
    /// Done/Stop. A multitrack broadcast must not duplicate these messages.
    #[cfg(any(target_os = "macos", test))]
    MacScreen(video::Input),
    #[cfg(any(target_os = "android", test))]
    AndroidScreen(video::Input),
    Audio(audio::Input),
}
impl Input {
    fn start(&self, start: StartedTake) -> Result<()> {
        match self {
            Self::Video(i) => i.start(start).map_err(Error::Video),
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(_) => Ok(()),
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(_) => Ok(()),
            Self::Audio(i) => i.start(start).map_err(Error::Audio),
        }
    }
    fn stop(&self, stop: StoppedTake) -> Result<()> {
        match self {
            Self::Video(i) => i.stop(stop).map_err(Error::Video),
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(_) => Ok(()),
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(_) => Ok(()),
            Self::Audio(i) => i.stop(stop).map_err(Error::Audio),
        }
    }
}
enum Worker {
    Video(video::Worker, watch::Receiver<video::Status>),
    Audio(audio::Worker, watch::Receiver<audio::Status>),
}
pub(crate) enum Updates {
    Video(watch::Receiver<video::Status>),
    Audio(watch::Receiver<audio::Status>),
}
impl Updates {
    pub(crate) async fn changed(&mut self) -> bool {
        match self {
            Self::Video(s) => s.changed().await.is_ok(),
            Self::Audio(s) => s.changed().await.is_ok(),
        }
    }
    pub(crate) fn prepared(&self) -> bool {
        match self {
            Self::Video(s) => s.borrow().state == video::State::Prepared,
            Self::Audio(s) => s.borrow().state == audio::State::Prepared,
        }
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn recording(&self) -> bool {
        match self {
            Self::Audio(updates) => updates.borrow().state == audio::State::Recording,
            Self::Video(updates) => updates.borrow().state == video::State::Recording,
        }
    }
    pub(crate) fn ended(&self) -> Option<String> {
        match self {
            Self::Video(s) => {
                let s = s.borrow();
                matches!(
                    s.state,
                    video::State::Saved | video::State::Partial | video::State::Failed
                )
                .then(|| {
                    s.error
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Videowriter vorzeitig beendet.".into())
                })
            }
            Self::Audio(s) => {
                let s = s.borrow();
                matches!(
                    s.state,
                    audio::State::Saved | audio::State::Partial | audio::State::Failed
                )
                .then(|| {
                    s.error
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Audiowriter vorzeitig beendet.".into())
                })
            }
        }
    }
}
async fn wait_video_prepared(updates: &mut watch::Receiver<video::Status>) -> Result<()> {
    // Finalizing is cleanup in progress. Its failure may not be published yet;
    // returning State here loses the codec cause that the final status retains.
    let status = updates
        .wait_for(|s| !matches!(s.state, video::State::Preparing | video::State::Finalizing))
        .await
        .map_err(|_| Error::Thread)?;
    if status.state == video::State::Prepared {
        Ok(())
    } else {
        Err(status.error.map(Error::Video).unwrap_or(Error::State))
    }
}
impl Worker {
    fn updates(&self) -> Updates {
        match self {
            Self::Audio(_, updates) => Updates::Audio(updates.clone()),
            Self::Video(_, updates) => Updates::Video(updates.clone()),
        }
    }
    async fn prepared(&mut self) -> Result<()> {
        match self {
            Self::Video(_, s) => wait_video_prepared(s).await?,
            Self::Audio(_, s) => {
                s.wait_for(|s| s.state != audio::State::Preparing)
                    .await
                    .map_err(|_| Error::Thread)?;
                if s.borrow().state != audio::State::Prepared {
                    return Err(s.borrow().error.map(Error::Audio).unwrap_or(Error::State));
                }
            }
        }
        Ok(())
    }
    fn request_close(&self) {
        match self {
            Self::Video(w, _) => w.request_close(),
            Self::Audio(w, _) => w.request_close(),
        }
    }
    async fn close(&mut self) -> Result<SourceStatus> {
        match self {
            Self::Video(w, _) => w
                .close()
                .await
                .map_err(Error::Video)?
                .source
                .ok_or(Error::State),
            Self::Audio(w, _) => Ok(w.close().await.map_err(Error::Audio)?.source),
        }
    }
    fn close_blocking(&mut self) -> Result<SourceStatus> {
        match self {
            Self::Video(w, _) => w
                .close_blocking()
                .map_err(Error::Video)?
                .source
                .ok_or(Error::State),
            Self::Audio(w, _) => Ok(w.close_blocking().map_err(Error::Audio)?.source),
        }
    }
}
#[derive(Clone)]
pub(crate) struct End {
    pub(crate) sources: Vec<SourceStatus>,
    pub(crate) timing: Option<CaptureWindow>,
    pub(crate) track_windows: Vec<TrackWindow>,
    pub(crate) issues: Vec<String>,
}
#[derive(Default)]
struct Requests {
    end: Option<End>,
    clock: Option<(PreparedTake, MeasuredClock)>,
    start_resume: Option<oneshot::Sender<Result<()>>>,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    addition: Option<TrackAddition>,
    closing: bool,
}
enum Request {
    StartResume(oneshot::Sender<Result<()>>),
    Clock(PreparedTake, MeasuredClock),
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    Add(TrackAddition),
    End(End),
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
struct TrackAddition {
    track: Track,
    cancelled: watch::Receiver<bool>,
    reply: oneshot::Sender<Result<bool>>,
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
#[derive(Clone)]
pub(crate) struct TrackRegistration(Arc<(Mutex<Requests>, Condvar)>);
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl TrackRegistration {
    pub(crate) async fn add(&self, track: Track, cancelled: watch::Receiver<bool>) -> Result<bool> {
        let (reply, result) = oneshot::channel();
        let (mailbox, wake) = self.0.as_ref();
        {
            let mut slot = mailbox.lock().unwrap();
            if slot.closing || slot.addition.is_some() {
                return Err(Error::State);
            }
            slot.addition = Some(TrackAddition { track, cancelled, reply });
            wake.notify_one();
        }
        result.await.map_err(|_| Error::Thread)?
    }
}
pub(crate) struct Finalizer {
    request: Arc<(Mutex<Requests>, Condvar)>,
    thread: Option<JoinHandle<Result<Report>>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<Option<Result<Report>>>, Condvar)>,
}
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FinalizerStage {
    BeforeClock,
    AfterClock,
    BeforeFinish,
    BeforeReturn,
}
impl Finalizer {
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn spawn(
        archive: Arc<Archive>,
        recording: Recording,
        tracks: Vec<Track>,
    ) -> Result<(Self, oneshot::Receiver<Result<()>>)> {
        Self::spawn_inner(
            archive,
            recording,
            tracks,
            false,
            |_| (),
            #[cfg(test)]
            |_| {},
        )
    }
    fn spawn_capture(
        archive: Arc<Archive>,
        recording: Recording,
        tracks: Vec<Track>,
        resumed: bool,
    ) -> Result<(Self, oneshot::Receiver<Result<Recording>>)> {
        Self::spawn_inner(
            archive,
            recording,
            tracks,
            resumed,
            Recording::clone,
            #[cfg(test)]
            |_| {},
        )
    }
    #[cfg(test)]
    pub(crate) fn spawn_test(
        archive: Arc<Archive>,
        recording: Recording,
        tracks: Vec<Track>,
        progress: impl FnMut(FinalizerStage) + Send + 'static,
    ) -> Result<(Self, oneshot::Receiver<Result<()>>)> {
        Self::spawn_inner(archive, recording, tracks, false, |_| (), progress)
    }
    fn spawn_inner<T: Send + 'static>(
        archive: Arc<Archive>,
        recording: Recording,
        tracks: Vec<Track>,
        resumed: bool,
        prepared_value: impl FnOnce(&Recording) -> T + Send + 'static,
        #[cfg(test)] mut progress: impl FnMut(FinalizerStage) + Send + 'static,
    ) -> Result<(Self, oneshot::Receiver<Result<T>>)> {
        let (ready, prepared) = oneshot::channel();
        let request = Arc::new((Mutex::new(Requests::default()), Condvar::new()));
        let mailbox = request.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-take-owner".into())
            .spawn(move || {
                let mut recording = recording;
                #[cfg_attr(not(any(windows, target_os = "macos", target_os = "android", target_os = "ios")), allow(unused_mut))]
                let mut tracks = tracks;
                let mut predecessor_count = 0;
                let prepare = (|| -> Result<_> {
                    if resumed {
                        archive.check_writable()?;
                        let pending = archive.prepare_resume_capture(&recording, &tracks)?;
                        recording = pending.recording().clone();
                        predecessor_count = recording.track_ids.len() - tracks.len();
                        return Ok((None, Some(pending)));
                    }
                    let lease = archive.capture_lease(&recording)?;
                    archive.check_writable()?;
                    for track in &tracks {
                        archive.prepare(&recording, track)?;
                    }
                    Ok((Some(lease), None))
                })();
                let (mut lease, mut pending_resume) = match prepare {
                    Ok(prepared) => {
                        let _ = ready.send(Ok(prepared_value(&recording)));
                        prepared
                    }
                    Err(e) => {
                        let _ = ready.send(Err(e));
                        return Err(e);
                    }
                };
                let mut clock_issue = None;
                let mut end =
                    loop {
                        let request = {
                            let mut slot = mailbox.0.lock().unwrap();
                            loop {
                                if let Some(reply) = slot.start_resume.take() {
                                    break Request::StartResume(reply);
                                }
                                #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
                                if let Some(addition) = slot.addition.take() {
                                    break Request::Add(addition);
                                }
                                // Drain the one accepted snapshot before completion.
                                if let Some((plan, sample)) = slot.clock.take() {
                                    break Request::Clock(plan, sample);
                                }
                                if let Some(end) = slot.end.take() {
                                    break Request::End(end);
                                }
                                slot = mailbox.1.wait(slot).unwrap();
                            }
                        };
                        match request {
                            Request::End(end) => break end,
                            Request::StartResume(reply) => {
                                if reply.is_closed() {
                                    continue;
                                }
                                let result = pending_resume
                                    .take()
                                    .ok_or(Error::State)
                                    .and_then(|pending| pending.start().map_err(Error::Archive))
                                    .map(|(_, active)| lease = Some(active));
                                let _ = reply.send(result);
                            }
                            #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
                            Request::Add(TrackAddition { track, cancelled, reply }) => {
                                if *cancelled.borrow() {
                                    let _ = reply.send(Ok(false));
                                    continue;
                                }
                                let mut result = archive.append_capture_track(&recording, &track);
                                if result == Err(OriginalError::Storage) {
                                    result = archive.append_capture_track(&recording, &track);
                                }
                                let result = result.map(|next| {
                                    recording = next;
                                    tracks.push(track);
                                    true
                                });
                                let _ = reply.send(result.map_err(Error::Archive));
                            }
                            Request::Clock(plan, sample) => {
                                #[cfg(test)]
                                progress(FinalizerStage::BeforeClock);
                                for track in &tracks {
                                    let result = sample
                                        .for_track(&plan, track)
                                        .ok_or(Error::State)
                                        .and_then(|(mapping, observation)| {
                                            archive
                                                .observe_clock(
                                                    &recording,
                                                    track,
                                                    &mapping,
                                                    &observation,
                                                )
                                                .map_err(Error::Archive)
                                        });
                                    if let Err(error) = result {
                                        clock_issue.get_or_insert_with(|| {
                                            format!(
                                        "Periodische Zeitabbildung nicht gespeichert: {error}"
                                    ).chars().take(500).collect::<String>()
                                        });
                                    }
                                }
                                #[cfg(test)]
                                progress(FinalizerStage::AfterClock);
                            }
                        }
                    };
                if let Some(issue) = clock_issue {
                    end.issues.push(issue);
                }
                if resumed {
                    let previous =
                        archive.scan(recording.recording_id, recording.participant_id)?;
                    // Closing a cancelled preparation preserves the open
                    // archive so a fresh room authorization can try again.
                    if lease.is_none() {
                        return Ok(previous);
                    }
                    end.sources.extend(interrupted_sources(
                        &previous,
                        &recording.track_ids[..predecessor_count],
                    ));
                    end.issues.push(RESUMED_GAP.into());
                    // Track clocks belong to different process origins. Keep
                    // all media metadata without claiming a common local window.
                    end.timing = None;
                    end.track_windows.clear();
                }
                // Child writers have joined. Until this point even the idle gaps
                // between segments remain protected against external completion.
                #[cfg(test)]
                progress(FinalizerStage::BeforeFinish);
                drop(lease);
                let time = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| Error::State)?;
                let finished_at = chrono::DateTime::<chrono::Utc>::from_timestamp(
                    time.as_secs() as i64,
                    time.subsec_nanos(),
                )
                .ok_or(Error::State)?
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
                let report = archive
                    .finish_with_track_windows(
                        &recording,
                        &Completion {
                            format_version: 1,
                            recording_id: recording.recording_id,
                            participant_id: recording.participant_id,
                            finished_at,
                            sources: end.sources,
                            issues: end.issues,
                            timing: end.timing,
                        },
                        &end.track_windows,
                    )
                    .map_err(Error::Archive);
                #[cfg(test)]
                progress(FinalizerStage::BeforeReturn);
                report
            })
            .map_err(|_| Error::Thread)?;
        Ok((
            Self {
                request,
                thread: Some(thread),
                joining: None,
                joined: Arc::new((Mutex::new(None), Condvar::new())),
            },
            prepared,
        ))
    }
    pub(crate) fn request(&self, end: End) {
        let mut slot = self.request.0.lock().unwrap();
        if !slot.closing {
            slot.closing = true;
            slot.end = Some(end);
            self.request.1.notify_one();
        }
    }
    async fn start_resume(&self) -> Result<()> {
        let (reply, result) = oneshot::channel();
        {
            let mut slot = self.request.0.lock().unwrap();
            if slot.closing || slot.start_resume.is_some() {
                return Err(Error::State);
            }
            slot.start_resume = Some(reply);
            self.request.1.notify_one();
        }
        result.await.map_err(|_| Error::Thread)?
    }
    fn observe_clock(&self, plan: &PreparedTake, sample: MeasuredClock) -> bool {
        if !sample.matches_plan(plan) {
            return false;
        }
        let mut slot = self.request.0.lock().unwrap();
        if slot.closing {
            return false;
        }
        // Coalesce a slow writer to the latest snapshot, never grow a queue.
        slot.clock = Some((plan.clone(), sample));
        self.request.1.notify_one();
        true
    }
    /// Main may observe completion without joining a running file worker.
    /// The private iOS draft take uses the same finalizer after its joint owner.
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn poll_join(&mut self) -> Option<Result<Report>> {
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            let result = self
                .thread
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err(Error::Thread));
            *self.joined.0.lock().unwrap() = Some(result);
            self.joined.1.notify_all();
        }
        self.joined.0.lock().unwrap().clone()
    }
    async fn join(&mut self) -> Result<Report> {
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                *joined.0.lock().unwrap() = Some(thread.join().unwrap_or(Err(Error::Thread)));
                joined.1.notify_all();
            }));
        }
        if let Some(joining) = &mut self.joining {
            joining.await.map_err(|_| Error::Thread)?;
            self.joining.take();
        }
        self.joined.0.lock().unwrap().clone().ok_or(Error::Thread)?
    }
    fn join_blocking(&mut self) -> Result<Report> {
        if let Some(thread) = self.thread.take() {
            *self.joined.0.lock().unwrap() = Some(thread.join().unwrap_or(Err(Error::Thread)));
            self.joined.1.notify_all();
        }
        let mut joined = self.joined.0.lock().unwrap();
        while joined.is_none() {
            joined = self.joined.1.wait(joined).unwrap();
        }
        joined.clone().ok_or(Error::Thread)?
    }
}
pub(crate) struct Take {
    plan: PreparedTake,
    pub(crate) recording: Recording,
    pub(crate) tracks: Vec<Track>,
    workers: Vec<Worker>,
    inputs: Vec<Input>,
    finalizer: Finalizer,
    started: Option<StartedTake>,
    closing: bool,
    timing: Option<CaptureWindow>,
    source_timing: Vec<SourceTiming>,
    issues: Vec<String>,
    failures: Vec<Option<String>>,
    final_sources: Option<Vec<SourceStatus>>,
    predecessor_count: usize,
}
#[derive(Clone, Default)]
struct SourceTiming {
    start: Option<StartedTake>,
    stop_ms: Option<f64>,
    camera_gap: Option<Duration>,
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
pub(crate) struct PendingTrack {
    pub(crate) track: Track,
    pub(crate) input: Input,
    worker: Worker,
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl PendingTrack {
    pub(crate) async fn ready(&mut self) -> Result<()> {
        self.worker.prepared().await
    }
    pub(crate) fn request_close(&self) {
        self.worker.request_close();
    }
    pub(crate) async fn close(&mut self) {
        let _ = self.worker.close().await;
    }
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
pub(crate) struct TrackPreparation {
    archive: Arc<Archive>,
    plan: PreparedTake,
    recording: Recording,
    pub(crate) registration: TrackRegistration,
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
impl TrackPreparation {
    pub(crate) fn spawn(&self, spec: TrackSpec) -> Result<PendingTrack> {
        let binding = |track: &Track| {
            let mut recording = self.recording.clone();
            recording.track_ids.push(track.track_id);
            video::Binding { recording, track: track.clone() }
        };
        let (track, worker, input) = match spec {
            TrackSpec::Audio { label, settings } => {
                let track = settings.track(&self.plan, label).map_err(Error::Audio)?;
                let (worker, input, updates) = audio::Worker::spawn_pending_track(
                    self.archive.clone(), self.plan.clone(), settings, binding(&track),
                ).map_err(Error::Audio)?;
                (track, Worker::Audio(worker, updates), Input::Audio(input))
            }
            TrackSpec::Video { label, settings } => {
                let spec = video::Spec {
                    participant_name: self.recording.participant_name.clone(), label, settings,
                };
                let (_, track) = video::metadata(&self.plan, &spec);
                let (worker, input, updates) = video::Worker::spawn_pending_track(
                    self.archive.clone(), self.plan.clone(), spec, binding(&track),
                ).map_err(Error::Video)?;
                (track, Worker::Video(worker, updates), Input::Video(input))
            }
            #[cfg(any(target_os = "ios", test))]
            TrackSpec::IosCamera {
                label,
                settings,
                orientation,
                #[cfg(test)]
                codec,
            } => {
                let spec = video::Spec {
                    participant_name: self.recording.participant_name.clone(),
                    label,
                    settings,
                };
                let (_, track) = video::ios_camera::metadata_oriented(&self.plan, &spec, orientation);
                let (worker, input, updates) = video::Worker::spawn_pending_ios_camera_track(
                    self.archive.clone(),
                    self.plan.clone(),
                    spec,
                    binding(&track),
                    #[cfg(test)]
                    codec,
                )
                .map_err(Error::Video)?;
                (track, Worker::Video(worker, updates), Input::Video(input))
            }
            #[cfg(any(target_os = "macos", test))]
            TrackSpec::MacCamera {
                label,
                settings,
                #[cfg(test)]
                codec,
            } => {
                let spec = video::Spec {
                    participant_name: self.recording.participant_name.clone(),
                    label,
                    settings,
                };
                let (_, track) = video::macos_camera_metadata(&self.plan, &spec);
                let (worker, input, updates) = video::Worker::spawn_pending_macos_camera_track(
                    self.archive.clone(),
                    self.plan.clone(),
                    spec,
                    binding(&track),
                    #[cfg(test)]
                    codec,
                )
                .map_err(Error::Video)?;
                (track, Worker::Video(worker, updates), Input::Video(input))
            }
            _ => return Err(Error::Input),
        };
        Ok(PendingTrack { track, input, worker })
    }
}
impl Take {
    pub(crate) async fn prepare(
        archive: Arc<Archive>,
        plan: PreparedTake,
        name: String,
        specs: Vec<TrackSpec>,
    ) -> Result<Self> {
        if specs.is_empty()
            || specs.len() > MAX_TRACKS
            || name.trim().is_empty()
            || name.encode_utf16().count() > 60
        {
            return Err(Error::Input);
        }
        let mut tracks = Vec::new();
        for spec in &specs {
            let track = match spec {
                #[cfg(any(target_os = "ios", test))]
                TrackSpec::IosCamera {
                    label,
                    settings,
                    orientation,
                    ..
                } => {
                    orientation.validate(*settings).map_err(|_| Error::Input)?;
                    settings
                        .frame_bytes()
                        .map_err(|e| Error::Video(video::Error::Encoder(e)))?;
                    if label.trim().is_empty() || label.encode_utf16().count() > 120 {
                        return Err(Error::Input);
                    }
                    video::ios_camera::metadata_oriented(
                        &plan,
                        &video::Spec {
                            participant_name: name.clone(),
                            label: label.clone(),
                            settings: *settings,
                        },
                        *orientation,
                    )
                    .1
                }
                #[cfg(any(target_os = "macos", test))]
                TrackSpec::MacScreen {
                    label,
                    settings,
                    revision,
                    ..
                } => {
                    if label.trim().is_empty() || label.encode_utf16().count() > 120 {
                        return Err(Error::Input);
                    }
                    video::macos_screen::metadata(
                        &plan,
                        &video::Spec {
                            participant_name: name.clone(),
                            label: label.clone(),
                            settings: *settings,
                        },
                        *revision,
                    )
                    .map_err(Error::Video)?
                    .1
                }
                #[cfg(any(target_os = "android", test))]
                TrackSpec::AndroidScreen {
                    label,
                    settings,
                    revision,
                    ..
                } => {
                    video::android_screen::metadata(
                        &plan,
                        &video::Spec {
                            participant_name: name.clone(),
                            label: label.clone(),
                            settings: *settings,
                        },
                        *revision,
                    )
                    .map_err(Error::Video)?
                    .1
                }
                #[cfg(any(target_os = "macos", test))]
                TrackSpec::MacCamera {
                    label, settings, ..
                } => {
                    settings
                        .frame_bytes()
                        .map_err(|e| Error::Video(video::Error::Encoder(e)))?;
                    if label.trim().is_empty() || label.encode_utf16().count() > 120 {
                        return Err(Error::Input);
                    }
                    video::macos_camera_metadata(
                        &plan,
                        &video::Spec {
                            participant_name: name.clone(),
                            label: label.clone(),
                            settings: *settings,
                        },
                    )
                    .1
                }
                #[cfg(windows)]
                TrackSpec::Screen { label, settings } => {
                    video::screen_metadata(
                        &plan,
                        &video::Spec {
                            participant_name: name.clone(),
                            label: label.clone(),
                            settings: *settings,
                        },
                    )
                    .map_err(Error::Video)?
                    .1
                }
                TrackSpec::Video { label, settings } => {
                    settings
                        .frame_bytes()
                        .map_err(|e| Error::Video(video::Error::Encoder(e)))?;
                    if label.trim().is_empty() || label.encode_utf16().count() > 120 {
                        return Err(Error::Input);
                    }
                    video::metadata(
                        &plan,
                        &video::Spec {
                            participant_name: name.clone(),
                            label: label.clone(),
                            settings: *settings,
                        },
                    )
                    .1
                }
                TrackSpec::Audio { label, settings } => {
                    settings.track(&plan, label.clone()).map_err(Error::Audio)?
                }
            };
            tracks.push(track);
        }
        let recording = Recording {
            format_version: 1,
            recording_id: plan.recording_id(),
            participant_id: plan.participant_id(),
            participant_name: name.clone(),
            created_at: plan.created_at().into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            track_ids: tracks.iter().map(|t| t.track_id).collect(),
            track_windows: Vec::new(),
            room_id: Some(plan.room_id()),
            session_name: None,
            session_started_at: None,
            purpose: Some("recording".into()),
        };
        let (finalizer, prepared) = Finalizer::spawn_capture(
            archive.clone(),
            recording.clone(),
            tracks.clone(),
            plan.resumed(),
        )?;
        // Construct before awaiting: cancelling preparation still closes/joins
        // every actual owner instead of dropping a bare thread handle.
        let mut take = Self {
            plan: plan.clone(),
            recording,
            tracks,
            workers: Vec::new(),
            inputs: Vec::new(),
            finalizer,
            started: None,
            closing: false,
            timing: None,
            source_timing: vec![SourceTiming::default(); specs.len()],
            issues: Vec::new(),
            failures: vec![None; specs.len()],
            final_sources: None,
            predecessor_count: 0,
        };
        take.recording = prepared.await.map_err(|_| Error::Thread)??;
        take.predecessor_count = take.recording.track_ids.len() - take.tracks.len();
        for (spec, track) in specs.into_iter().zip(take.tracks.iter().cloned()) {
            let binding = video::Binding {
                recording: take.recording.clone(),
                track,
            };
            match spec {
                #[cfg(any(target_os = "android", test))]
                TrackSpec::AndroidScreen {
                    label,
                    settings,
                    revision,
                    #[cfg(test)]
                    codec,
                } => {
                    let spec = video::Spec {
                        participant_name: name.clone(),
                        label,
                        settings,
                    };
                    #[cfg(test)]
                    let spawned = match codec {
                        Some(codec) => video::Worker::spawn_test_android_screen_track(
                            archive.clone(),
                            plan.clone(),
                            spec,
                            binding,
                            revision,
                            codec,
                        ),
                        None => {
                            #[cfg(target_os = "android")]
                            {
                                video::Worker::spawn_android_screen_track(
                                    archive.clone(),
                                    plan.clone(),
                                    spec,
                                    binding,
                                    revision,
                                )
                            }
                            #[cfg(not(target_os = "android"))]
                            {
                                Err(video::Error::Input)
                            }
                        }
                    };
                    #[cfg(not(test))]
                    let spawned = video::Worker::spawn_android_screen_track(
                        archive.clone(),
                        plan.clone(),
                        spec,
                        binding,
                        revision,
                    );
                    let (worker, input, updates) = spawned.map_err(Error::Video)?;
                    take.workers.push(Worker::Video(worker, updates));
                    take.inputs.push(Input::AndroidScreen(input));
                }
                #[cfg(any(target_os = "ios", test))]
                TrackSpec::IosCamera {
                    label,
                    settings,
                    orientation: _,
                    #[cfg(test)]
                    codec,
                } => {
                    let spec = video::Spec {
                        participant_name: name.clone(),
                        label,
                        settings,
                    };
                    #[cfg(test)]
                    let spawned = match codec {
                        Some(codec) => video::Worker::spawn_synthetic_ios_camera_track(
                            archive.clone(),
                            plan.clone(),
                            spec,
                            binding,
                            codec,
                        ),
                        None => video::Worker::spawn_ios_camera_track(
                            archive.clone(),
                            plan.clone(),
                            spec,
                            binding,
                        ),
                    };
                    #[cfg(not(test))]
                    let spawned = video::Worker::spawn_ios_camera_track(
                        archive.clone(),
                        plan.clone(),
                        spec,
                        binding,
                    );
                    let (worker, input, updates) = spawned.map_err(Error::Video)?;
                    take.workers.push(Worker::Video(worker, updates));
                    take.inputs.push(Input::Video(input));
                }
                #[cfg(any(target_os = "macos", test))]
                TrackSpec::MacScreen {
                    label,
                    settings,
                    revision,
                    #[cfg(test)]
                    codec,
                } => {
                    let spec = video::Spec {
                        participant_name: name.clone(),
                        label,
                        settings,
                    };
                    #[cfg(test)]
                    let spawned = match codec {
                        Some(codec) => video::Worker::spawn_test_macos_screen_track(
                            archive.clone(),
                            plan.clone(),
                            spec,
                            binding,
                            revision,
                            codec,
                        ),
                        None => {
                            #[cfg(target_os = "macos")]
                            {
                                video::Worker::spawn_macos_screen_track(
                                    archive.clone(),
                                    plan.clone(),
                                    spec,
                                    binding,
                                    revision,
                                )
                            }
                            #[cfg(not(target_os = "macos"))]
                            {
                                Err(video::Error::Input)
                            }
                        }
                    };
                    #[cfg(not(test))]
                    let spawned = video::Worker::spawn_macos_screen_track(
                        archive.clone(),
                        plan.clone(),
                        spec,
                        binding,
                        revision,
                    );
                    let (worker, input, updates) = spawned.map_err(Error::Video)?;
                    take.workers.push(Worker::Video(worker, updates));
                    take.inputs.push(Input::MacScreen(input));
                }
                #[cfg(any(target_os = "macos", test))]
                TrackSpec::MacCamera {
                    label,
                    settings,
                    #[cfg(test)]
                    codec,
                } => {
                    let spec = video::Spec {
                        participant_name: name.clone(),
                        label,
                        settings,
                    };
                    #[cfg(test)]
                    let spawned = match codec {
                        Some(codec) => video::Worker::spawn_synthetic_macos_camera_track(
                            archive.clone(),
                            plan.clone(),
                            spec,
                            binding,
                            codec,
                        ),
                        None => video::Worker::spawn_macos_camera_track(
                            archive.clone(),
                            plan.clone(),
                            spec,
                            binding,
                        ),
                    };
                    #[cfg(not(test))]
                    let spawned = video::Worker::spawn_macos_camera_track(
                        archive.clone(),
                        plan.clone(),
                        spec,
                        binding,
                    );
                    let (worker, input, updates) = spawned.map_err(Error::Video)?;
                    take.workers.push(Worker::Video(worker, updates));
                    take.inputs.push(Input::Video(input));
                }
                #[cfg(windows)]
                TrackSpec::Screen { label, settings } => {
                    let (w, i, s) = video::Worker::spawn_screen_track(
                        archive.clone(),
                        plan.clone(),
                        video::Spec {
                            participant_name: name.clone(),
                            label,
                            settings,
                        },
                        binding,
                    )
                    .map_err(Error::Video)?;
                    take.workers.push(Worker::Video(w, s));
                    take.inputs.push(Input::Video(i));
                }
                TrackSpec::Video { label, settings } => {
                    let (w, i, s) = video::Worker::spawn_track(
                        archive.clone(),
                        plan.clone(),
                        video::Spec {
                            participant_name: name.clone(),
                            label,
                            settings,
                        },
                        binding,
                    )
                    .map_err(Error::Video)?;
                    take.workers.push(Worker::Video(w, s));
                    take.inputs.push(Input::Video(i));
                }
                TrackSpec::Audio { settings, .. } => {
                    let (w, i, s) =
                        audio::Worker::spawn(archive.clone(), plan.clone(), settings, binding)
                            .map_err(Error::Audio)?;
                    take.workers.push(Worker::Audio(w, s));
                    take.inputs.push(Input::Audio(i));
                }
            }
        }
        let mut first_error = None;
        for index in 0..take.workers.len() {
            if let Err(error) = take.workers[index].prepared().await {
                take.source_failed(index, error.to_string());
                first_error.get_or_insert(error);
            }
        }
        if take.failures.iter().all(Option::is_some) {
            return Err(first_error.unwrap_or(Error::State));
        }
        Ok(take)
    }
    pub(crate) fn inputs(&self) -> Vec<Input> {
        self.inputs.clone()
    }
    pub(crate) fn updates(&self) -> Vec<Updates> {
        self.workers.iter().map(Worker::updates).collect()
    }
    pub(crate) fn source_failure(&self, index: usize) -> Option<&str> {
        self.failures
            .get(index)
            .and_then(|reason| reason.as_deref())
    }
    pub(crate) fn record_issue(&mut self, issue: String) {
        self.issues.push(bounded_completion_text(&issue, 500));
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn record_camera_gap(&mut self, index: usize, duration: Duration) {
        self.source_timing[index].camera_gap = Some(duration);
    }
    pub(crate) fn source_failed(&mut self, index: usize, reason: String) {
        if self.closing || index >= self.failures.len() {
            return;
        }
        self.failures[index].get_or_insert_with(|| reason.chars().take(512).collect());
        match &self.inputs[index] {
            Input::Video(i) => i.fail(video::Error::Interrupted),
            #[cfg(any(target_os = "macos", test))]
            Input::MacScreen(i) => i.fail(video::Error::Interrupted),
            #[cfg(any(target_os = "android", test))]
            Input::AndroidScreen(i) => i.fail(video::Error::Interrupted),
            Input::Audio(i) => i.fail(audio::Error::Interrupted),
        }
    }
    pub(crate) fn statuses(&self) -> Vec<SourceStatus> {
        if let Some(sources) = &self.final_sources {
            return sources.clone();
        }
        self.workers
            .iter()
            .zip(&self.tracks)
            .enumerate()
            .map(|(index, (worker, track))| {
                let (state, saved, captured, bytes, segments, error) = match worker {
                    Worker::Video(_, s) => {
                        let s = s.borrow();
                        (
                            match s.state {
                                video::State::Saved => SourceState::Saved,
                                video::State::Partial => SourceState::Partial,
                                video::State::Failed => SourceState::Failed,
                                video::State::Finalizing => SourceState::Finalizing,
                                _ => SourceState::Recording,
                            },
                            s.saved_us as f64 / 1e6,
                            s.captured_us as f64 / 1e6,
                            s.bytes,
                            s.segments,
                            s.error.map(|e| e.to_string()),
                        )
                    }
                    Worker::Audio(_, s) => {
                        let s = s.borrow();
                        (
                            match s.state {
                                audio::State::Saved => SourceState::Saved,
                                audio::State::Partial => SourceState::Partial,
                                audio::State::Failed => SourceState::Failed,
                                audio::State::Finalizing => SourceState::Finalizing,
                                _ => SourceState::Recording,
                            },
                            s.saved_us as f64 / 1e6,
                            s.samples as f64 / f64::from(track.sample_rate.unwrap()),
                            s.bytes,
                            s.segments,
                            s.error.map(|e| e.to_string()),
                        )
                    }
                };
                self.annotate(
                    index,
                    SourceStatus {
                        track_id: track.track_id,
                        label: track.label.clone(),
                        kind: track.kind,
                        state,
                        saved_seconds: saved,
                        captured_seconds: captured,
                        bytes,
                        segments,
                        error,
                        warning: None,
                    },
                )
            })
            .collect()
    }
    fn annotate(&self, index: usize, mut source: SourceStatus) -> SourceStatus {
        if let Some(reason) = &self.failures[index] {
            source.state = if source.segments > 0 {
                SourceState::Partial
            } else {
                SourceState::Failed
            };
            source.error = Some(reason.clone());
        }
        if let Some(duration) = self.source_timing[index].camera_gap {
            // Each camera must cover its own requested window. The planned
            // handover between those windows is recorded with the old track.
            let mut warning = format!(
                "Kameraspur beim Quellenwechsel {:.1} s unterbrochen.",
                duration.as_secs_f64()
            );
            if let Some(existing) = source.warning.as_deref() {
                warning.push(' ');
                warning.push_str(existing);
            }
            source.warning = Some(bounded_completion_text(&warning, 300));
        }
        source
    }
    pub(crate) fn video_updates(&self, index: usize) -> Option<watch::Receiver<video::Status>> {
        match self.workers.get(index) {
            Some(Worker::Video(_, updates)) => Some(updates.clone()),
            _ => None,
        }
    }
    fn check_start(&self, start: &StartedTake, resumed: bool) -> Result<()> {
        if self.closing
            || self.started.is_some()
            || start.prepared().token() != self.plan.token()
            || self.plan.resumed() != resumed
            || self.failures.iter().all(Option::is_some)
        {
            return Err(Error::State);
        }
        Ok(())
    }
    pub(crate) fn start(&mut self, start: StartedTake) -> Result<()> {
        self.check_start(&start, false)?;
        self.arm_inputs(start)
    }
    pub(crate) async fn resume(&mut self, start: StartedTake) -> Result<()> {
        self.check_start(&start, true)?;
        self.finalizer.start_resume().await?;
        self.arm_inputs(start)
    }
    fn arm_inputs(&mut self, start: StartedTake) -> Result<()> {
        self.started = Some(start.clone());
        let mut armed = false;
        let mut first_error = None;
        for index in 0..self.inputs.len() {
            if self.failures[index].is_some() {
                continue;
            }
            match self.inputs[index].start(start.clone()) {
                Ok(()) => armed = true,
                Err(error) => {
                    self.source_failed(index, error.to_string());
                    first_error.get_or_insert(error);
                }
            }
        }
        if armed {
            Ok(())
        } else {
            Err(first_error.unwrap_or(Error::State))
        }
    }
    pub(crate) fn observe_clock(&self, sample: MeasuredClock) -> bool {
        if self.closing
            || self
                .started
                .as_ref()
                .is_none_or(|start| sample.local_ms() < start.local_start_ms())
        {
            return false;
        }
        self.finalizer.observe_clock(&self.plan, sample)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn track_preparation(&self, archive: Arc<Archive>) -> Result<TrackPreparation> {
        if self.closing || self.started.is_none() {
            return Err(Error::State);
        }
        if self.recording.track_ids.len() >= localtake_native_core::originals::MAX_RECORDING_TRACKS
        {
            return Err(Error::Archive(OriginalError::Limit));
        }
        Ok(TrackPreparation {
            archive,
            plan: self.plan.clone(),
            recording: self.recording.clone(),
            registration: TrackRegistration(self.finalizer.request.clone()),
        })
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn adopt_track(&mut self, pending: PendingTrack) -> (usize, Input, Updates) {
        let index = self.tracks.len();
        let updates = pending.worker.updates();
        self.recording.track_ids.push(pending.track.track_id);
        self.tracks.push(pending.track);
        self.workers.push(pending.worker);
        self.inputs.push(pending.input.clone());
        self.source_timing.push(SourceTiming::default());
        self.failures.push(None);
        (index, pending.input, updates)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn start_added_track(&mut self, index: usize) -> Result<StartedTake> {
        let group = self.started.as_ref().ok_or(Error::State)?;
        let start = group.start_source_at(std::time::Instant::now()).map_err(|_| Error::State)?;
        self.inputs[index].start(start.clone())?;
        self.source_timing[index].start = Some(start.clone());
        Ok(start)
    }
    fn source_start(&self, index: usize) -> Option<&StartedTake> {
        self.source_timing.get(index)?.start.as_ref().or(self.started.as_ref())
    }
    pub(crate) fn group_stop_for_source(&self, index: usize, stop: &StoppedTake) -> Result<StoppedTake> {
        if !Self::matches_stop(self.started.as_ref(), stop) {
            return Err(Error::State);
        }
        stop.for_source(self.source_start(index).ok_or(Error::State)?)
            .map_err(|_| Error::State)
    }
    pub(crate) fn source_cutoff(&self, index: usize, at: std::time::Instant) -> Result<StoppedTake> {
        self.source_start(index)
            .ok_or(Error::State)?
            .stop_source_at(at)
            .map_err(|_| Error::State)
    }
    pub(crate) fn stop_source(&mut self, index: usize, stop: StoppedTake) -> Result<()> {
        if self.closing || !Self::matches_stop(self.source_start(index), &stop) {
            return Err(Error::State);
        }
        let timing = self.source_timing.get_mut(index).ok_or(Error::Input)?;
        if timing.stop_ms.is_none() {
            let end = stop.local_stop_ms();
            self.inputs[index].stop(stop)?;
            timing.stop_ms = Some(end);
            self.workers[index].request_close();
        }
        Ok(())
    }
    fn matches_stop(start: Option<&StartedTake>, stop: &StoppedTake) -> bool {
        start.is_some_and(|s| {
            s.prepared().token() == stop.started().prepared().token()
                && s.local_start_ms() == stop.started().local_start_ms()
                && s.server_start_ms() == stop.started().server_start_ms()
        })
    }
    fn window_for(&self, index: usize, mut window: CaptureWindow) -> CaptureWindow {
        let timing = &self.source_timing[index];
        if let Some(stop) = timing.stop_ms {
            window.stop_ms = stop.clamp(window.start_ms, window.stop_ms);
        }
        if let Some(start) = &timing.start {
            let first_frame_us = match (&self.workers[index], self.tracks[index].kind) {
                (Worker::Video(_, updates), Kind::Video) => updates.borrow().first_frame_us,
                _ => None,
            };
            let start_ms = start.local_start_ms();
            // A camera added during recording can take time to supply its
            // first usable image. A sample after the cutoff cannot establish
            // coverage for this window. The start plan owns the Stop identity.
            let coverage_start = first_frame_us
                .map(|us| us as f64 / 1000.)
                .filter(|first| *first < window.stop_ms)
                .unwrap_or(start_ms)
                .max(start_ms);
            window.start_ms = coverage_start.clamp(window.start_ms, window.stop_ms);
        }
        window
    }
    fn begin_close(&mut self, stop: Option<StoppedTake>) {
        if self.closing {
            return;
        }
        self.closing = true;
        let valid = stop.filter(|stop| Self::matches_stop(self.started.as_ref(), stop));
        if let Some(stop) = valid {
            self.timing = Some(CaptureWindow {
                start_ms: stop.started().local_start_ms(),
                stop_ms: stop.local_stop_ms(),
            });
            for (index, input) in self.inputs.iter().enumerate() {
                let timing = &self.source_timing[index];
                if timing.stop_ms.is_none() && self.failures[index].is_none() {
                    let source_stop = self.group_stop_for_source(index, &stop);
                    if let Err(error) = source_stop.and_then(|stop| input.stop(stop)) {
                        self.issues.push(error.to_string());
                    }
                }
            }
        } else {
            self.issues
                .push("Aufnahme ohne gültigen gemeinsamen Stop beendet.".into());
        }
        for worker in &self.workers {
            worker.request_close();
        }
    }
    pub(crate) fn request_close(&mut self, stop: Option<StoppedTake>) {
        self.begin_close(stop);
    }
    fn failed(&self, index: usize, error: Error) -> SourceStatus {
        let track = &self.tracks[index];
        SourceStatus {
            track_id: track.track_id,
            label: track.label.clone(),
            kind: track.kind,
            state: SourceState::Failed,
            saved_seconds: 0.,
            captured_seconds: 0.,
            bytes: 0,
            segments: 0,
            error: Some(error.to_string()),
            warning: None,
        }
    }
    fn end(&self, mut sources: Vec<SourceStatus>) -> End {
        while sources.len() < self.tracks.len() {
            sources.push(self.failed(sources.len(), Error::State));
        }
        sources = sources
            .into_iter()
            .enumerate()
            .map(|(index, s)| self.annotate(index, s))
            .collect();
        let mut issues = self.issues.clone();
        for source in &sources {
            if let Some(error) = &source.error {
                issues.push(error.clone());
            }
        }
        let mut track_windows = Vec::new();
        if let Some(window) = self.timing {
            for (index, track) in self.tracks.iter().enumerate() {
                let timing = &self.source_timing[index];
                if timing.start.is_some() || timing.stop_ms.is_some() {
                    let window = self.window_for(index, window);
                    track_windows.push(TrackWindow {
                        track_id: track.track_id,
                        start_ms: window.start_ms,
                        stop_ms: window.stop_ms,
                    });
                }
            }
        }
        End {
            sources,
            timing: self.timing,
            track_windows,
            issues,
        }
    }
    pub(crate) async fn close(&mut self, stop: Option<StoppedTake>) -> Result<Report> {
        self.begin_close(stop);
        let mut sources = Vec::new();
        for index in 0..self.workers.len() {
            let result = self.workers[index].close().await;
            sources.push(result.unwrap_or_else(|e| self.failed(index, e)));
        }
        let end = self.end(sources);
        self.final_sources = Some(end.sources.clone());
        self.finalizer.request(end);
        let report = self.finalizer.join().await?;
        // Worker Saved means an orderly writer stop. The fresh report also
        // checks actual media coverage; never call a late/short track complete
        // in the UI just because its writer accepted a valid shared Stop.
        if let Some(window) = self.timing {
            let windows = (0..self.tracks.len())
                .map(|index| self.window_for(index, window))
                .collect::<Vec<_>>();
            for (source, window) in self.final_sources.as_mut().unwrap().iter_mut().zip(windows)
            {
                if source.state != SourceState::Saved {
                    continue;
                }
                let tracks = report
                    .tracks
                    .iter()
                    .filter(|t| t.track_id == source.track_id)
                    .collect::<Vec<_>>();
                let segments = report
                    .segments
                    .iter()
                    .filter(|s| s.track_id == source.track_id)
                    .collect::<Vec<_>>();
                let tolerance = tracks
                    .iter()
                    .map(|t| t.frame_rate.map_or(250., |f| (2000. / f).max(250.)))
                    .fold(250., f64::max);
                let mut intervals = segments
                    .iter()
                    .filter_map(|s| {
                        tracks.iter().find(|t| t.epoch_id == s.epoch_id).map(|t| {
                            let at = t.local_start_ms + s.media_start_us as f64 / 1000.;
                            (at, at + s.media_duration_us as f64 / 1000.)
                        })
                    })
                    .collect::<Vec<_>>();
                intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (mut end, mut missing, mut overlap) = (window.start_ms, 0., false);
                for (at, to) in intervals {
                    let at = at.max(window.start_ms);
                    let to = to.min(window.stop_ms);
                    if to <= at {
                        continue;
                    }
                    overlap |= at < end - tolerance;
                    missing += (at - end).max(0.);
                    end = end.max(to);
                }
                missing += (window.stop_ms - end).max(0.);
                let verified_bytes = segments.iter().map(|s| s.byte_length).sum::<u64>();
                if segments.is_empty()
                    || segments.len() != source.segments as usize
                    || verified_bytes != source.bytes
                    || tracks.is_empty()
                    || overlap
                    || end <= window.start_ms
                    || missing > tolerance
                {
                    source.state = if segments.is_empty() {
                        SourceState::Failed
                    } else {
                        SourceState::Partial
                    };
                    source.error=Some("Spur oder Aufnahmezeitraum nicht vollständig verifiziert. Teilbestand prüfen.".into());
                }
            }
        }
        if self.predecessor_count > 0 {
            self.final_sources
                .as_mut()
                .unwrap()
                .extend(interrupted_sources(
                    &report,
                    &self.recording.track_ids[..self.predecessor_count],
                ));
        }
        Ok(report)
    }
}

fn interrupted_sources(report: &Report, track_ids: &[Uuid]) -> Vec<SourceStatus> {
    track_ids
        .iter()
        .filter_map(|id| {
            let track = report.tracks.iter().find(|t| t.track_id == *id)?;
            let (segments, bytes, duration) = report
                .segments
                .iter()
                .filter(|s| s.track_id == *id)
                .fold((0, 0, 0), |(n, bytes, us), s| {
                    (n + 1, bytes + s.byte_length, us + s.media_duration_us)
                });
            let saved_seconds = duration as f64 / 1e6;
            Some(SourceStatus {
                track_id: *id,
                kind: track.kind,
                label: track.label.clone(),
                state: SourceState::Partial,
                bytes,
                segments,
                saved_seconds,
                captured_seconds: saved_seconds,
                error: Some(RESUMED_GAP.into()),
                warning: None,
            })
        })
        .collect()
}
impl Drop for Take {
    fn drop(&mut self) {
        self.begin_close(None);
        let mut sources = Vec::new();
        for index in 0..self.workers.len() {
            let result = self.workers[index].close_blocking();
            sources.push(result.unwrap_or_else(|e| self.failed(index, e)));
        }
        self.finalizer.request(self.end(sources));
        let _ = self.finalizer.join_blocking();
    }
}

#[cfg(test)]
#[path = "media_take_tests.rs"]
pub(crate) mod tests;
