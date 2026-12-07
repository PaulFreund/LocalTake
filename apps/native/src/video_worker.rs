//! One take, joined owners of the encoder and original file writes.
//! This does not open a source or grant media readiness to a room participant.
#[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
use super::android_source_probe::capacity::Consumer;
use super::video_encoder::{self, Settings};
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    originals::{
        Archive, Completion, OriginalError, Recording, Report, SourceState, SourceStatus, Track,
    },
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;
use uuid::Uuid;

#[cfg(any(target_os = "android", test))]
pub(crate) mod android_screen;
#[cfg(any(
    windows,
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    test
))]
#[path = "video_worker/codec.rs"]
pub(crate) mod codec;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod ios_camera;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[path = "video_worker/macos_camera.rs"]
pub(crate) mod macos_camera;
#[cfg(any(target_os = "macos", test))]
#[allow(dead_code)] // Private original writer; normal factory awaits Mac acceptance.
pub(crate) mod macos_screen;
#[cfg(windows)]
#[path = "video_worker/screen.rs"]
pub(crate) mod screen;
#[cfg(any(
    windows,
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    test
))]
#[path = "video_worker/store.rs"]
mod store;

// A three-picture cap gives small 30-fps sources only 100 ms of reserve while
// the same owner durably seals an MP4 segment. Keep the 16-MiB payload ceiling,
// but let small pictures use up to sixteen bounded descriptors.
const MAX_FRAMES: usize = 16;
const MAX_QUEUED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    State,
    Input,
    Capacity,
    StorageCapacity,
    Interrupted,
    #[cfg(any(target_os = "macos", test))]
    MacosScreen(crate::macos_screen::Error),
    Thread,
    Encoder(video_encoder::Error),
    Archive(OriginalError),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::State => f.write_str("Medienworker ist nicht für diesen Auftrag bereit."),
            Self::Input => f.write_str("Bildformat oder monotone Bildzeit ist ungültig."),
            Self::Capacity => {
                f.write_str("Bildwarteschlange voll. Aufnahme bleibt als Teilbestand erhalten.")
            }
            Self::StorageCapacity => f.write_str(
                "Puffer kodierter Originalbilder voll. Aufnahme bleibt als Teilbestand erhalten.",
            ),
            Self::Interrupted => {
                f.write_str("Medienworker ohne bestätigten Stop beendet. Teilbestand prüfen.")
            }
            #[cfg(any(target_os = "macos", test))]
            Self::MacosScreen(error) => error.fmt(f),
            Self::Thread => f.write_str("Medienworker konnte nicht bestätigt beendet werden."),
            Self::Encoder(error) => error.fmt(f),
            Self::Archive(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<video_encoder::Error> for Error {
    fn from(value: video_encoder::Error) -> Self {
        Self::Encoder(value)
    }
}
impl From<OriginalError> for Error {
    fn from(value: OriginalError) -> Self {
        Self::Archive(value)
    }
}
type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Preparing,
    Prepared,
    Armed,
    Recording,
    Finalizing,
    Saved,
    Partial,
    Failed,
}
#[derive(Clone, Debug)]
pub(crate) struct Status {
    pub(crate) state: State,
    pub(crate) frames: u64,
    pub(crate) segments: u32,
    pub(crate) bytes: u64,
    pub(crate) saved_us: u64,
    pub(crate) captured_us: u64,
    pub(crate) first_frame_us: Option<u64>,
    pub(crate) error: Option<Error>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            state: State::Preparing,
            frames: 0,
            segments: 0,
            bytes: 0,
            saved_us: 0,
            captured_us: 0,
            first_frame_us: None,
            error: None,
        }
    }
}
#[derive(Clone)]
pub(crate) struct Outcome {
    pub(crate) status: Status,
    pub(crate) report: Option<Report>,
    pub(crate) source: Option<SourceStatus>,
}
/// Immutable metadata supplied by a multi-track owner. Such a worker seals its
/// track only; the owner alone publishes the recording completion after joins.
#[derive(Clone)]
pub(crate) struct Binding {
    pub(crate) recording: Recording,
    pub(crate) track: Track,
}
pub(crate) struct Spec {
    pub(crate) participant_name: String,
    pub(crate) label: String,
    pub(crate) settings: Settings,
}
struct Frame {
    at_us: u64,
    duration_us: u32,
    bytes: Vec<u8>,
    #[cfg(windows)]
    screen: Option<screen::Origin>,
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    camera: Option<macos_camera::Origin>,
    #[cfg(any(target_os = "macos", test))]
    mac_screen: Option<macos_screen::Picture>,
    #[cfg(any(target_os = "android", test))]
    android_screen: Option<android_screen::Picture>,
}
impl Frame {
    fn byte_len(&self) -> usize {
        #[cfg(any(target_os = "android", test))]
        if let Some(picture) = &self.android_screen {
            return picture.image.bytes().len();
        }
        #[cfg(any(target_os = "macos", test))]
        if let Some(picture) = &self.mac_screen {
            return picture.image.bytes().len();
        }
        self.bytes.len()
    }
}
enum Message {
    Start(StartedTake),
    Frame(Frame),
    Stop(StoppedTake),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Admission {
    Preparing,
    Prepared,
    Started,
    Stopping,
    Closed,
}
struct Queue {
    admission: Admission,
    messages: VecDeque<Message>,
    frames: usize,
    bytes: usize,
    closing: bool,
    fault: Option<Error>,
    original_mute: Option<Arc<AtomicBool>>,
    muted_frames: u64,
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    camera_bound: bool,
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    camera_open: bool,
    #[cfg(any(target_os = "macos", test))]
    mac_screen_bound: bool,
    #[cfg(any(target_os = "macos", test))]
    mac_screen_open: bool,
    #[cfg(any(target_os = "android", test))]
    android_screen_bound: bool,
    #[cfg(any(target_os = "android", test))]
    android_screen_open: bool,
}
struct Mailbox {
    queue: Mutex<Queue>,
    wake: Condvar,
    available: tokio::sync::Notify,
    token: Uuid,
    origin: Instant,
    frame_bytes: usize,
    #[cfg(windows)]
    screen: bool,
    #[cfg(windows)]
    screen_settings: Option<Settings>,
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    camera_settings: Option<Settings>,
    #[cfg(any(target_os = "ios", test))]
    ios_camera: Option<crate::video_source::ios::orientation::Orientation>,
    #[cfg(any(target_os = "macos", test))]
    mac_screen: Option<macos_screen::Config>,
    #[cfg(any(target_os = "android", test))]
    android_screen: Option<android_screen::Config>,
}
struct Retire(Arc<Mailbox>);
impl Drop for Retire {
    fn drop(&mut self) {
        self.0.closed();
    }
}
#[derive(Clone)]
pub(crate) struct Input {
    mailbox: Arc<Mailbox>,
}

pub(crate) struct Worker {
    mailbox: Arc<Mailbox>,
    thread: Option<JoinHandle<Outcome>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    // The joining task publishes only after the actual OS thread exited. Drop
    // can wait for it even when an async close awaiter was cancelled.
    joined: Arc<(Mutex<Option<Result<Outcome>>>, Condvar)>,
}
impl Queue {
    fn source_open(&self) -> bool {
        #[cfg(any(target_os = "android", test))]
        if self.android_screen_open {
            return true;
        }
        #[cfg(any(target_os = "macos", test))]
        return self.camera_open || self.mac_screen_open;
        #[cfg(all(target_os = "ios", not(test)))]
        return self.camera_open;
        #[cfg(not(any(target_os = "macos", target_os = "ios", test)))]
        false
    }
}
impl Mailbox {
    fn new(prepared: &PreparedTake, frame_bytes: usize) -> Self {
        Self {
            queue: Mutex::new(Queue {
                admission: Admission::Preparing,
                messages: VecDeque::new(),
                frames: 0,
                bytes: 0,
                closing: false,
                fault: None,
                original_mute: None,
                muted_frames: 0,
                #[cfg(any(target_os = "macos", target_os = "ios", test))]
                camera_bound: false,
                #[cfg(any(target_os = "macos", target_os = "ios", test))]
                camera_open: false,
                #[cfg(any(target_os = "macos", test))]
                mac_screen_bound: false,
                #[cfg(any(target_os = "macos", test))]
                mac_screen_open: false,
                #[cfg(any(target_os = "android", test))]
                android_screen_bound: false,
                #[cfg(any(target_os = "android", test))]
                android_screen_open: false,
            }),
            wake: Condvar::new(),
            available: tokio::sync::Notify::new(),
            token: prepared.token(),
            origin: prepared.origin(),
            frame_bytes,
            #[cfg(windows)]
            screen: false,
            #[cfg(windows)]
            screen_settings: None,
            #[cfg(any(target_os = "macos", target_os = "ios", test))]
            camera_settings: None,
            #[cfg(any(target_os = "ios", test))]
            ios_camera: None,
            #[cfg(any(target_os = "macos", test))]
            mac_screen: None,
            #[cfg(any(target_os = "android", test))]
            android_screen: None,
        }
    }
    fn close(&self) {
        let mut queue = self.queue.lock().unwrap();
        if queue.source_open() {
            queue.fault.get_or_insert(Error::Interrupted);
        }
        queue.closing = true;
        self.wake.notify_all();
        self.available.notify_waiters();
    }
    fn next(&self) -> std::result::Result<Message, Option<Error>> {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if let Some(message) = queue.messages.pop_front() {
                if let Message::Frame(frame) = &message {
                    queue.frames -= 1;
                    queue.bytes -= frame.byte_len();
                    self.available.notify_waiters();
                    #[cfg(any(target_os = "macos", test))]
                    if self.mac_screen.is_some() {
                        self.wake.notify_all();
                    }
                }
                return Ok(message);
            }
            if queue.closing || queue.fault.is_some() {
                queue.admission = Admission::Closed;
                return Err(queue.fault);
            }
            queue = self.wake.wait(queue).unwrap();
        }
    }
    fn closed(&self) {
        let mut queue = self.queue.lock().unwrap();
        queue.admission = Admission::Closed;
        queue.messages.clear();
        queue.frames = 0;
        queue.bytes = 0;
        self.wake.notify_all();
        self.available.notify_waiters();
    }
}
impl Input {
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn validate_macos_camera_binding(
        &self,
        plan: &PreparedTake,
        settings: Settings,
    ) -> Result<()> {
        let q = self.mailbox.queue.lock().unwrap();
        if self.mailbox.camera_settings != Some(settings)
            || self.mailbox.token != plan.token()
            || self.mailbox.origin != plan.origin()
            || q.admission != Admission::Prepared
            || q.closing
            || q.fault.is_some()
        {
            return Err(Error::Input);
        }
        Ok(())
    }
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn bind_macos_camera_source(
        &self,
        plan: &PreparedTake,
        settings: Settings,
    ) -> Result<()> {
        self.validate_macos_camera_binding(plan, settings)?;
        let mut q = self.mailbox.queue.lock().unwrap();
        if q.camera_bound || q.closing || q.fault.is_some() || q.admission != Admission::Prepared {
            return Err(Error::State);
        }
        q.camera_bound = true;
        q.camera_open = true;
        Ok(())
    }
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn macos_camera_source_done(&self) {
        let mut q = self.mailbox.queue.lock().unwrap();
        q.camera_open = false;
        self.mailbox.wake.notify_one();
    }
    #[cfg(windows)]
    pub(crate) fn validate_screen_binding(
        &self,
        plan: &PreparedTake,
        settings: Settings,
    ) -> Result<()> {
        let q = self.mailbox.queue.lock().unwrap();
        if !self.mailbox.screen
            || self.mailbox.screen_settings != Some(settings)
            || self.mailbox.token != plan.token()
            || self.mailbox.origin != plan.origin()
            || q.admission != Admission::Prepared
            || q.closing
            || q.fault.is_some()
        {
            return Err(Error::Input);
        }
        Ok(())
    }
    /// Original-only gate, fixed before Start; never controls a live observer.
    pub(crate) fn bind_original_mute(&self, mute: Arc<AtomicBool>) -> Result<()> {
        #[cfg(any(target_os = "android", test))]
        if self.mailbox.android_screen.is_some() {
            return Err(Error::State);
        }
        #[cfg(any(target_os = "macos", test))]
        if self.mailbox.mac_screen.is_some() {
            return Err(Error::State);
        }
        #[cfg(windows)]
        if self.mailbox.screen {
            return Err(Error::State);
        }
        let mut q = self.mailbox.queue.lock().unwrap();
        if !matches!(q.admission, Admission::Preparing | Admission::Prepared)
            || q.closing
            || q.fault.is_some()
            || q.original_mute.is_some()
        {
            return Err(Error::State);
        }
        q.original_mute = Some(mute);
        Ok(())
    }
    pub(crate) fn fail(&self, error: Error) {
        let mut q = self.mailbox.queue.lock().unwrap();
        if !q.closing && matches!(q.admission, Admission::Prepared | Admission::Started) {
            q.fault.get_or_insert(error);
            self.mailbox.wake.notify_all();
            self.mailbox.available.notify_waiters();
        }
    }
    /// Backpressure for one pull/offline producer. This is a readiness hint,
    /// not a multi-producer reservation. Live callbacks use nonblocking `frame`.
    pub(crate) async fn wait_capacity(&self) -> Result<()> {
        loop {
            let available = self.mailbox.available.notified();
            tokio::pin!(available);
            available.as_mut().enable();
            {
                let queue = self.mailbox.queue.lock().unwrap();
                if queue.admission != Admission::Started || queue.closing || queue.fault.is_some() {
                    return Err(Error::State);
                }
                if queue.frames < MAX_FRAMES
                    && queue.bytes + self.mailbox.frame_bytes <= MAX_QUEUED_BYTES
                {
                    return Ok(());
                }
            }
            available.await;
        }
    }
    pub(crate) fn start(&self, plan: StartedTake) -> Result<()> {
        let mut queue = self.mailbox.queue.lock().unwrap();
        if plan.prepared().token() != self.mailbox.token {
            return Err(Error::State);
        }
        if let Some(error) = queue.fault {
            return Err(error);
        }
        #[cfg(any(target_os = "macos", test))]
        if self.mailbox.mac_screen.is_some() && (!queue.mac_screen_bound || !queue.mac_screen_open)
        {
            return Err(Error::State);
        }
        if queue.admission != Admission::Prepared || queue.closing {
            return Err(Error::State);
        }
        queue.admission = Admission::Started;
        queue.messages.push_back(Message::Start(plan));
        self.mailbox.wake.notify_one();
        Ok(())
    }
    /// Nonblocking source callback. Overflow/invalid input terminates this take
    /// explicitly; it cannot silently drop a frame and later report success.
    pub(crate) fn frame(&self, at: Instant, duration_us: u32, bytes: Vec<u8>) -> Result<()> {
        #[cfg(windows)]
        return self.frame_inner(
            at,
            duration_us,
            bytes,
            None,
            #[cfg(test)]
            None,
        );
        #[cfg(not(windows))]
        return self.frame_inner(
            at,
            duration_us,
            bytes,
            #[cfg(any(target_os = "macos", target_os = "ios", test))]
            None,
        );
    }
    #[cfg(windows)]
    pub(crate) fn screen_frame(
        &self,
        at: Instant,
        duration_us: u32,
        bytes: Vec<u8>,
        origin: screen::Origin,
    ) -> Result<()> {
        self.frame_inner(
            at,
            duration_us,
            bytes,
            Some(origin),
            #[cfg(test)]
            None,
        )
    }
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn macos_camera_frame(
        &self,
        at: Instant,
        duration_us: u32,
        bytes: Vec<u8>,
        origin: macos_camera::Origin,
    ) -> Result<()> {
        self.frame_inner(
            at,
            duration_us,
            bytes,
            #[cfg(windows)]
            None,
            Some(origin),
        )
    }
    fn frame_inner(
        &self,
        at: Instant,
        duration_us: u32,
        mut bytes: Vec<u8>,
        #[cfg(windows)] origin: Option<screen::Origin>,
        #[cfg(any(target_os = "macos", target_os = "ios", test))] camera: Option<
            macos_camera::Origin,
        >,
    ) -> Result<()> {
        let mut queue = self.mailbox.queue.lock().unwrap();
        if queue.admission != Admission::Started || queue.closing || queue.fault.is_some() {
            return Err(Error::State);
        }
        #[cfg(any(target_os = "android", test))]
        if self.mailbox.android_screen.is_some() {
            queue.fault.get_or_insert(Error::Input);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            return Err(Error::Input);
        }
        #[cfg(any(target_os = "macos", test))]
        if self.mailbox.mac_screen.is_some() {
            queue.fault.get_or_insert(Error::Input);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            return Err(Error::Input);
        }
        let at_us = at
            .checked_duration_since(self.mailbox.origin)
            .and_then(|d| u64::try_from(d.as_micros()).ok());
        #[cfg(any(target_os = "macos", target_os = "ios", test))]
        if self.mailbox.camera_settings.is_some() != camera.is_some()
            || camera.is_some_and(|o| {
                !queue.camera_open
                    || !queue.camera_bound
                    || self.mailbox.camera_settings.is_none_or(|s| !o.period(s))
                    || at_us.is_none_or(|at| o.validate(at, duration_us).is_err())
            })
        {
            queue.fault = Some(Error::Input);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            return Err(Error::Input);
        }
        #[cfg(windows)]
        if self.mailbox.screen != origin.is_some()
            || origin.is_some_and(|o| at_us.is_none_or(|at| o.validate(at, duration_us).is_err()))
        {
            queue.fault = Some(Error::Input);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            return Err(Error::Input);
        }
        let error = if bytes.len() != self.mailbox.frame_bytes
            || !(1..=1_000_000).contains(&duration_us)
            || at_us.is_none_or(|n| n > 9_007_199_254_740_991)
        {
            Some(Error::Input)
        } else if queue.frames == MAX_FRAMES || queue.bytes + bytes.len() > MAX_QUEUED_BYTES {
            Some(Error::Capacity)
        } else {
            None
        };
        if let Some(error) = error {
            #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
            if error == Error::Capacity {
                super::android_source_probe::capacity::rejected(
                    queue.frames,
                    queue.bytes,
                    bytes.len(),
                    MAX_FRAMES,
                    MAX_QUEUED_BYTES,
                    at_us.unwrap(),
                    duration_us,
                );
            }
            queue.fault = Some(error);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            return Err(error);
        }
        queue.bytes += bytes.len();
        queue.frames += 1;
        // Direct NV12: limited-range black with neutral chroma. The complete
        // input/time/capacity checks above still apply while masked.
        if queue
            .original_mute
            .as_ref()
            .is_some_and(|m| m.load(Ordering::Acquire))
        {
            let luma = bytes.len() / 3 * 2;
            bytes[..luma].fill(16);
            bytes[luma..].fill(128);
            queue.muted_frames = queue.muted_frames.saturating_add(1);
        }
        queue.messages.push_back(Message::Frame(Frame {
            at_us: at_us.unwrap(),
            duration_us,
            bytes,
            #[cfg(windows)]
            screen: origin,
            #[cfg(any(target_os = "macos", target_os = "ios", test))]
            camera,
            #[cfg(any(target_os = "macos", test))]
            mac_screen: None,
            #[cfg(any(target_os = "android", test))]
            android_screen: None,
        }));
        self.mailbox.wake.notify_one();
        Ok(())
    }
    /// A stop has reserved capacity and follows every previously admitted frame.
    /// Further frames are rejected before this call returns.
    pub(crate) fn stop(&self, plan: StoppedTake) -> Result<()> {
        let mut queue = self.mailbox.queue.lock().unwrap();
        if queue.source_open() && plan.started().prepared().token() == self.mailbox.token {
            queue.fault.get_or_insert(Error::Interrupted);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            return Err(Error::State);
        }
        if plan.started().prepared().token() != self.mailbox.token
            || queue.admission != Admission::Started
            || queue.closing
            || queue.fault.is_some()
        {
            return Err(Error::State);
        }
        queue.admission = Admission::Stopping;
        self.mailbox.available.notify_waiters();
        queue.messages.push_back(Message::Stop(plan));
        self.mailbox.wake.notify_one();
        Ok(())
    }
}
impl Worker {
    pub(crate) fn spawn(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_inner(archive, prepared, spec, None)
    }
    pub(crate) fn spawn_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_bound(
            archive,
            prepared,
            spec,
            binding,
            localtake_native_core::originals::Kind::Video,
        )
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn spawn_pending_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::validate_binding(
            &prepared,
            &spec,
            &binding,
            localtake_native_core::originals::Kind::Video,
        )?;
        Self::spawn_inner_with(archive, prepared, spec, Some(binding), true, codec::Factory::current()?)
    }
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn spawn_macos_camera_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_macos_camera_with(archive, prepared, spec, binding, false, codec::Factory::current()?)
    }
    #[cfg(any(target_os = "macos", all(test, any(windows, target_os = "android", target_os = "ios"))))]
    pub(crate) fn spawn_pending_macos_camera_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        #[cfg(test)] codec: Option<codec::Synthetic>,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        #[cfg(test)]
        let factory = match codec {
            Some(codec) => codec::Factory::Synthetic(codec),
            None => codec::Factory::current()?,
        };
        #[cfg(not(test))]
        let factory = codec::Factory::current()?;
        Self::spawn_macos_camera_with(archive, prepared, spec, binding, true, factory)
    }
    #[cfg(test)]
    pub(crate) fn spawn_synthetic_macos_camera_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        codec: codec::Synthetic,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_macos_camera_with(
            archive,
            prepared,
            spec,
            binding,
            false,
            codec::Factory::Synthetic(codec),
        )
    }
    #[cfg(any(target_os = "macos", test))]
    fn spawn_macos_camera_with(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        register_later: bool,
        factory: codec::Factory,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        if binding.track.settings != macos_camera_metadata(&prepared, &spec).1.settings {
            return Err(Error::Input);
        }
        Self::validate_binding(
            &prepared,
            &spec,
            &binding,
            localtake_native_core::originals::Kind::Video,
        )?;
        Self::spawn_inner_with(archive, prepared, spec, Some(binding), register_later, factory)
    }
    fn validate_binding(
        prepared: &PreparedTake,
        spec: &Spec,
        binding: &Binding,
        kind: localtake_native_core::originals::Kind,
    ) -> Result<()> {
        let t = &binding.track;
        if binding.recording.recording_id != prepared.recording_id()
            || binding.recording.participant_id != prepared.participant_id()
            || binding.recording.room_id != Some(prepared.room_id())
            || !binding.recording.track_ids.contains(&t.track_id)
            || t.clock != prepared.clock().original()
            || t.kind != kind
            || t.codec != localtake_native_core::originals::Codec::Avc
            || t.local_start_ms != 0.
            || t.label != spec.label
            || t.width != Some(spec.settings.width)
            || t.height != Some(spec.settings.height)
            || t.frame_rate
                != Some(f64::from(spec.settings.rate_num) / f64::from(spec.settings.rate_den))
            || t.bitrate != Some(f64::from(spec.settings.bitrate))
        {
            return Err(Error::Input);
        }
        Ok(())
    }
    #[cfg(windows)]
    pub(crate) fn spawn_screen_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        if binding.track.settings != screen_metadata(&prepared, &spec)?.1.settings {
            return Err(Error::Input);
        }
        Self::spawn_bound(
            archive,
            prepared,
            spec,
            binding,
            localtake_native_core::originals::Kind::Screen,
        )
    }
    fn spawn_bound(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        kind: localtake_native_core::originals::Kind,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::validate_binding(&prepared, &spec, &binding, kind)?;
        Self::spawn_inner(archive, prepared, spec, Some(binding))
    }
    fn spawn_inner(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Option<Binding>,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_inner_with(
            archive,
            prepared,
            spec,
            binding,
            false,
            #[cfg(any(
                windows,
                target_os = "android",
                target_os = "macos",
                target_os = "ios",
                test
            ))]
            codec::Factory::current()?,
        )
    }
    fn spawn_inner_with(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Option<Binding>,
        register_later: bool,
        #[cfg(any(
            windows,
            target_os = "android",
            target_os = "macos",
            target_os = "ios",
            test
        ))]
        factory: codec::Factory,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        let frame_bytes = spec.settings.frame_bytes()?;
        if spec.participant_name.trim().is_empty()
            || spec.participant_name.encode_utf16().count() > 60
            || spec.label.trim().is_empty()
            || spec.label.encode_utf16().count() > 120
        {
            return Err(Error::Input);
        }
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut mailbox = Mailbox::new(&prepared, frame_bytes);
        #[cfg(any(target_os = "macos", target_os = "ios", test))]
        {
            mailbox.camera_settings = binding.as_ref().and_then(|b| {
                let marked = ["nativeMacCameraInput", "nativeIosCameraInput"]
                    .into_iter()
                    .any(|key| {
                        b.track.settings.get(key).and_then(|v| v.as_str())
                            == Some(macos_camera::MARKER)
                    });
                marked.then_some(spec.settings)
            });
        }
        #[cfg(any(target_os = "ios", test))]
        {
            mailbox.ios_camera = binding.as_ref().and_then(|b| {
                let marked = b
                    .track
                    .settings
                    .get("nativeIosCameraInput")
                    .and_then(|v| v.as_str())
                    == Some(macos_camera::MARKER);
                marked
                    .then(|| b.track.settings.get("nativeIosCameraOrientation")?.as_str())
                    .flatten()
                    .and_then(crate::video_source::ios::orientation::Orientation::from_marker)
            });
        }
        #[cfg(any(target_os = "macos", test))]
        {
            mailbox.mac_screen = binding
                .as_ref()
                .and_then(|b| macos_screen::Config::from_track(&b.track, spec.settings));
        }
        #[cfg(any(target_os = "android", test))]
        {
            mailbox.android_screen = binding
                .as_ref()
                .and_then(|b| android_screen::Config::from_track(&b.track, spec.settings));
        }
        #[cfg(windows)]
        {
            mailbox.screen = binding
                .as_ref()
                .is_some_and(|b| b.track.kind == localtake_native_core::originals::Kind::Screen);
            #[cfg(test)]
            if mailbox.mac_screen.is_some() || mailbox.android_screen.is_some() {
                mailbox.screen = false;
            }
            mailbox.screen_settings = mailbox.screen.then_some(spec.settings);
        }
        let mailbox = Arc::new(mailbox);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        let (status, updates) = watch::channel(Status::default());
        let thread_mailbox = mailbox.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-video-take".into())
            .spawn(move || {
                // Also retire/wake producers if Rust unwinds this owner. The
                // join still reports a failed thread; no success is fabricated.
                let _retire = Retire(thread_mailbox.clone());
                // The OS codec is constructed, used and destroyed here, inside
                // the archive owner's lifetime. No COM object crosses threads.
                run(
                    &archive,
                    &prepared,
                    spec,
                    binding,
                    &thread_mailbox,
                    &status,
                    register_later,
                    #[cfg(any(
                        windows,
                        target_os = "android",
                        target_os = "macos",
                        target_os = "ios",
                        test
                    ))]
                    factory,
                )
            })
            .map_err(|_| Error::Thread)?;
        Ok((
            Self {
                mailbox,
                thread: Some(thread),
                joining: None,
                joined: Arc::new((Mutex::new(None), Condvar::new())),
            },
            input,
            updates,
        ))
    }
    pub(crate) async fn close(&mut self) -> Result<Outcome> {
        self.mailbox.close();
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                let result = thread.join().map_err(|_| Error::Thread);
                *joined.0.lock().unwrap() = Some(result);
                joined.1.notify_all();
            }));
        }
        if let Some(joining) = &mut self.joining {
            joining.await.map_err(|_| Error::Thread)?;
            self.joining.take();
        }
        self.joined.0.lock().unwrap().clone().ok_or(Error::Thread)?
    }
    pub(crate) fn request_close(&self) {
        self.mailbox.close();
    }
    pub(crate) fn close_blocking(&mut self) -> Result<Outcome> {
        self.mailbox.close();
        if let Some(thread) = self.thread.take() {
            *self.joined.0.lock().unwrap() = Some(thread.join().map_err(|_| Error::Thread));
            self.joined.1.notify_all();
        }
        let mut joined = self.joined.0.lock().unwrap();
        while joined.is_none() {
            joined = self.joined.1.wait(joined).unwrap();
        }
        joined.clone().ok_or(Error::Thread)?
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.close_blocking();
    }
}

fn finished_at() -> Result<String> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Input)?;
    chrono::DateTime::<chrono::Utc>::from_timestamp(time.as_secs() as i64, time.subsec_nanos())
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .ok_or(Error::Input)
}
pub(crate) fn metadata(prepared: &PreparedTake, spec: &Spec) -> (Recording, Track) {
    let id = Uuid::new_v4();
    let recording = Recording {
        format_version: 1,
        recording_id: prepared.recording_id(),
        participant_id: prepared.participant_id(),
        participant_name: spec.participant_name.clone(),
        created_at: prepared.created_at().into(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        track_ids: vec![id],
        track_windows: Vec::new(),
        room_id: Some(prepared.room_id()),
        session_name: None,
        session_started_at: None,
        purpose: Some("recording".into()),
    };
    let track = Track {
        format_version: 1,
        track_id: id,
        epoch_id: Uuid::new_v4(),
        label: spec.label.clone(),
        kind: localtake_native_core::originals::Kind::Video,
        codec: localtake_native_core::originals::Codec::Avc,
        width: Some(spec.settings.width),
        height: Some(spec.settings.height),
        frame_rate: Some(f64::from(spec.settings.rate_num) / f64::from(spec.settings.rate_den)),
        bitrate: Some(f64::from(spec.settings.bitrate)),
        sample_rate: None,
        channels: None,
        local_start_ms: 0.,
        clock: prepared.clock().original(),
        settings: Default::default(),
    };
    (recording, track)
}
#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) fn macos_camera_metadata(prepared: &PreparedTake, spec: &Spec) -> (Recording, Track) {
    camera_metadata(prepared, spec, "Mac")
}
#[cfg(any(target_os = "macos", target_os = "ios", test))]
fn camera_metadata(prepared: &PreparedTake, spec: &Spec, platform: &str) -> (Recording, Track) {
    let (recording, mut track) = metadata(prepared, spec);
    track.settings.insert(
        format!("native{platform}CameraInput"),
        macos_camera::MARKER.into(),
    );
    track.settings.insert(
        format!("native{platform}CameraTime"),
        "raw-cmtime-duration-sdk-relation-local-ns-bounds-sei-v1".into(),
    );
    track.settings.insert(
        format!("native{platform}CameraPresentation"),
        "interval-midpoint-floor-us-lookahead-last-sdk-duration-rounded-us".into(),
    );
    track.settings.insert(
        format!("native{platform}CameraLoss"),
        "ordered3-terminal-pressure-sdkdrop-raw-cadence-jitter-max1ms".into(),
    );
    track.settings.insert(
        format!("native{platform}CameraProvenance"),
        "sei-user-data-f0e03c3d-9abd-4e73-8f37-155071000001-v1".into(),
    );
    (recording, track)
}

/// Exact geometry and nominal ceiling, with a separate Screen identity. The
/// caller must still measure every picture time/duration; no CFR is implied.
#[cfg(windows)]
pub(crate) fn screen_metadata(prepared: &PreparedTake, spec: &Spec) -> Result<(Recording, Track)> {
    spec.settings.frame_bytes()?;
    if spec.label.trim().is_empty()
        || spec.label.encode_utf16().count() > 120
        || spec.settings.rate_num != 30
        || spec.settings.rate_den != 1
    {
        return Err(Error::Input);
    }
    let (recording, mut track) = metadata(prepared, spec);
    track.kind = localtake_native_core::originals::Kind::Screen;
    track.settings.insert(
        "nativeScreenInput".into(),
        "sdr-srgb-bgra8-to-bt709-limited-nv12-v1".into(),
    );
    track.settings.insert(
        "nativeScreenGeometry".into(),
        "exact-even-no-scaling".into(),
    );
    track.settings.insert(
        "nativeScreenTime".into(),
        "compositor-qpc-100ns-to-room-origin".into(),
    );
    track
        .settings
        .insert("frameRateIsCeiling".into(), true.into());
    track.settings.insert(
        "nativeScreenSps".into(),
        "bt709-limited-centered-chroma-variable-cadence".into(),
    );
    track.settings.insert(
        "nativeScreenCadence".into(),
        "explicit-presentation-holds-max500ms-lookahead100ms-idr2s-v1".into(),
    );
    track.settings.insert(
        "nativeScreenProvenance".into(),
        "sei-user-data-uuid83743855-4d65-4f7c-95d4-0b4a671d0155-v1".into(),
    );
    Ok((recording, track))
}

#[cfg(any(
    windows,
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    test
))]
fn run(
    archive: &Archive,
    prepared: &PreparedTake,
    spec: Spec,
    binding: Option<Binding>,
    mailbox: &Mailbox,
    updates: &watch::Sender<Status>,
    register_later: bool,
    factory: codec::Factory,
) -> Outcome {
    use super::video_encoder::Time;
    use localtake_native_core::originals::CaptureWindow;
    std::thread::scope(|scope| {
        #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
        let mut consumer = Consumer::new(prepared.token());
        let managed = binding.is_some();
        let (recording, track) = binding
            .map(|b| (b.recording, b.track))
            .unwrap_or_else(|| metadata(prepared, &spec));
        let resume_pending = managed && prepared.resumed() && !register_later;
        // Reverse local drop order must join storage before releasing its
        // recording lease, and release the codec before that lease too,
        // including while unwinding this owner thread.
        let mut capture = None;
        let mut encoder = None;
        let mut store = None;
        let mut start: Option<StartedTake> = None;
        let mut stop: Option<StoppedTake> = None;
        let mut captured_us = 0;
        let mut first_frame = true;
        #[cfg(windows)]
        let mut screen_mux = mailbox.screen.then(screen::Mux::default);
        #[cfg(any(target_os = "macos", target_os = "ios", test))]
        let mut camera_mux = mailbox
            .camera_settings
            .map(|_| macos_camera::Mux::default());
        #[cfg(any(target_os = "macos", test))]
        let mut mac_screen_mux = mailbox
            .mac_screen
            .map(|c| macos_screen::Mux::new(c, prepared));
        #[cfg(any(target_os = "android", test))]
        let mut android_screen_mux = mailbox
            .android_screen
            .map(|c| android_screen::Mux::new(c, prepared));
        let attempt = (|| -> Result<()> {
            // The take owner checks storage and holds the resume reservation.
            if !resume_pending {
                capture = Some(archive.capture_lease(&recording)?);
                archive.check_writable()?;
            }
            let mut codec = factory.create(
                spec.settings,
                track.kind == localtake_native_core::originals::Kind::Screen,
            )?;
            codec.prime()?;
            let config = codec.description()?.to_vec();
            encoder = Some(codec);
            if !register_later && !resume_pending {
                archive.prepare(&recording, &track)?;
            }
            store = Some(store::Owner::spawn(
                scope,
                archive,
                recording.clone(),
                track.clone(),
                config,
                updates.clone(),
            )?);
            {
                let mut queue = mailbox.queue.lock().unwrap();
                if queue.closing {
                    return Err(Error::Interrupted);
                }
                queue.admission = Admission::Prepared;
            }
            updates.send_modify(|s| s.state = State::Prepared);
            loop {
                match mailbox.next() {
                    Ok(Message::Start(plan)) => {
                        let now = prepared.origin().elapsed().as_secs_f64() * 1000.;
                        if plan.prepared().token() != prepared.token()
                            || now > plan.local_start_ms() + 250.
                        {
                            return Err(Error::State);
                        }
                        start = Some(plan);
                        updates.send_modify(|s| s.state = State::Armed);
                    }
                    Ok(Message::Frame(frame)) => {
                        let plan = start.as_ref().ok_or(Error::State)?;
                        if frame.at_us < (plan.local_start_ms() * 1000.).round() as u64 {
                            continue;
                        }
                        captured_us += u64::from(frame.duration_us);
                        let writer = store.as_ref().unwrap();
                        writer.captured(captured_us);
                        let mut sink_error = None;
                        #[cfg(any(target_os = "android", test))]
                        if let Some(mux) = &mut android_screen_mux {
                            let key = mux.accept(
                                frame.at_us,
                                frame.duration_us,
                                frame.android_screen.as_ref().ok_or(Error::Input)?,
                            )?;
                            if key {
                                encoder.as_mut().unwrap().request_keyframe()?;
                            }
                        }
                        #[cfg(any(target_os = "macos", test))]
                        if let Some(mux) = &mut mac_screen_mux {
                            mux.accept(
                                frame.at_us,
                                frame.duration_us,
                                frame.mac_screen.as_ref().ok_or(Error::Input)?,
                            )?;
                        }
                        #[cfg(any(target_os = "macos", target_os = "ios", test))]
                        if let Some(mux) = &mut camera_mux {
                            mux.accept(
                                frame.at_us,
                                frame.duration_us,
                                frame.camera.ok_or(Error::Input)?,
                            )?;
                        }
                        #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
                        consumer.push_begin(frame.at_us, frame.duration_us);
                        #[cfg(windows)]
                        if let Some(mux) = &mut screen_mux {
                            let key = mux.accept(
                                frame.at_us,
                                frame.duration_us,
                                frame.screen.ok_or(Error::Input)?,
                            )?;
                            if key {
                                encoder.as_mut().unwrap().request_keyframe()?;
                            }
                        }
                        // Publish the admitted input time before the codec
                        // can fail or unwind while processing this picture.
                        if first_frame {
                            first_frame = false;
                            updates.send_modify(|s| s.first_frame_us = Some(frame.at_us));
                        }
                        let result = encoder.as_mut().unwrap().push_frame(
                            &frame,
                            Time {
                                timestamp_us: frame.at_us,
                                duration_us: frame.duration_us,
                            },
                            &mut |packet| {
                                #[cfg(any(target_os = "android", test))]
                                let packet = match &mut android_screen_mux {
                                    Some(mux) => mux.packet(packet)?,
                                    None => packet,
                                };
                                #[cfg(any(target_os = "macos", test))]
                                let packet = match &mut mac_screen_mux {
                                    Some(mux) => mux.packet(packet)?,
                                    None => packet,
                                };
                                #[cfg(any(target_os = "macos", target_os = "ios", test))]
                                let packet = match &mut camera_mux {
                                    Some(mux) => mux.packet(packet)?,
                                    None => packet,
                                };
                                #[cfg(windows)]
                                let packet = match &mut screen_mux {
                                    Some(mux) => mux.packet(packet)?,
                                    None => packet,
                                };
                                #[cfg(all(
                                    target_os = "android",
                                    feature = "android-video-source-probe"
                                ))]
                                let mut sink_probe = consumer.sink_scope(
                                    packet.timestamp_us,
                                    packet.duration_us,
                                    packet.bytes.len(),
                                );
                                writer.push(packet).map_err(|e| {
                                    #[cfg(all(
                                        target_os = "android",
                                        feature = "android-video-source-probe"
                                    ))]
                                    sink_probe.failed();
                                    sink_error = Some(e);
                                    video_encoder::Error::Sink
                                })
                            },
                        );
                        #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
                        consumer.push_end(result.is_ok());
                        result.map_err(|e| sink_error.unwrap_or(Error::Encoder(e)))?;
                    }
                    Ok(Message::Stop(plan)) => {
                        let active = start.as_ref().ok_or(Error::State)?;
                        if plan.started().local_start_ms() != active.local_start_ms()
                            || plan.started().server_start_ms() != active.server_start_ms()
                        {
                            return Err(Error::State);
                        }
                        stop = Some(plan);
                        #[cfg(any(target_os = "android", test))]
                        if let Some(mux) = &android_screen_mux {
                            mux.stop(stop.as_ref().unwrap())?;
                        }
                        #[cfg(any(target_os = "macos", test))]
                        if let Some(mux) = &mac_screen_mux {
                            mux.stop(stop.as_ref().unwrap())?;
                        }
                        break;
                    }
                    Err(fault) => return Err(fault.unwrap_or(Error::Interrupted)),
                }
            }
            Ok(())
        })();
        updates.send_modify(|s| {
            s.state = State::Finalizing;
            s.captured_us = captured_us;
        });
        let mut error = attempt.err();
        // Drain the codec into the independently owned encoded queue. No file
        // commit runs on this codec/capture consumer. Every accepted packet is
        // joined before releasing the capture lease or publishing completion.
        if let (Some(encoder), Some(writer)) = (&mut encoder, &store) {
            let mut sink_error = None;
            #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
            consumer.finish_begin();
            let result = encoder.finish(&mut |packet| {
                #[cfg(any(target_os = "android", test))]
                let packet = match &mut android_screen_mux {
                    Some(mux) => mux.packet(packet)?,
                    None => packet,
                };
                #[cfg(any(target_os = "macos", test))]
                let packet = match &mut mac_screen_mux {
                    Some(mux) => mux.packet(packet)?,
                    None => packet,
                };
                #[cfg(any(target_os = "macos", target_os = "ios", test))]
                let packet = match &mut camera_mux {
                    Some(mux) => mux.packet(packet)?,
                    None => packet,
                };
                #[cfg(windows)]
                let packet = match &mut screen_mux {
                    Some(mux) => mux.packet(packet)?,
                    None => packet,
                };
                #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
                let mut sink_probe = consumer.sink_scope(
                    packet.timestamp_us,
                    packet.duration_us,
                    packet.bytes.len(),
                );
                writer.push(packet).map_err(|e| {
                    #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
                    sink_probe.failed();
                    sink_error = Some(e);
                    video_encoder::Error::Sink
                })
            });
            #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
            consumer.finish_end(result.is_ok());
            if let Err(e) = result {
                error.get_or_insert(sink_error.unwrap_or(Error::Encoder(e)));
            }
            #[cfg(windows)]
            if screen_mux.as_ref().is_some_and(|m| !m.empty()) {
                error.get_or_insert(Error::Encoder(video_encoder::Error::Timing));
            }
            #[cfg(any(target_os = "android", test))]
            if android_screen_mux.as_ref().is_some_and(|m| !m.empty()) {
                error.get_or_insert(Error::Encoder(video_encoder::Error::Timing));
            }
            #[cfg(any(target_os = "macos", target_os = "ios", test))]
            if camera_mux.as_ref().is_some_and(|m| !m.empty()) {
                error.get_or_insert(Error::Encoder(video_encoder::Error::Timing));
            }
            #[cfg(any(target_os = "macos", test))]
            if mac_screen_mux.as_ref().is_some_and(|m| !m.empty()) {
                error.get_or_insert(Error::Encoder(video_encoder::Error::Timing));
            }
        }
        // On failure too, release the actual codec on this owning thread before
        // joining storage and publishing a completion or relinquishing its lease.
        drop(encoder.take());
        let stored = store.as_mut().map(store::Owner::close).transpose();
        let mut status = updates.borrow().clone();
        match stored {
            Ok(Some(out)) => {
                status.frames = out.frames;
                status.segments = out.segments;
                status.bytes = out.bytes;
                status.saved_us = out.saved_us;
                if let Some(e) = out.error {
                    error.get_or_insert(e);
                }
            }
            Err(e) => {
                error.get_or_insert(e);
            }
            Ok(None) => {}
        }
        store.take();
        status.captured_us = captured_us;
        if status.frames == 0 {
            error.get_or_insert(Error::Archive(OriginalError::Empty));
        }
        drop(capture.take());
        let timing = stop.as_ref().map(|s| CaptureWindow {
            start_ms: s.started().local_start_ms(),
            stop_ms: s.local_stop_ms(),
        });
        let source = SourceStatus {
            track_id: track.track_id,
            label: track.label.clone(),
            kind: track.kind,
            state: if status.segments == 0 {
                SourceState::Failed
            } else if error.is_some() {
                SourceState::Partial
            } else {
                SourceState::Saved
            },
            saved_seconds: status.saved_us as f64 / 1e6,
            captured_seconds: captured_us as f64 / 1e6,
            bytes: status.bytes,
            segments: status.segments,
            error: error.map(|e| e.to_string()),
            warning: {
                let frames = mailbox.queue.lock().unwrap().muted_frames;
                (frames > 0).then(|| format!("Originalmaske: {frames} zugelassene Kamerabilder durch Schwarz ersetzt. Live und Vorschau getrennt."))
            },
        };
        if managed {
            status.state = if source.state == SourceState::Saved && stop.is_some() {
                State::Saved
            } else if status.segments > 0 {
                State::Partial
            } else {
                State::Failed
            };
            status.error = error;
            updates.send_replace(status.clone());
            return Outcome {
                status,
                report: None,
                source: Some(source),
            };
        }
        let report = (|| -> Result<Report> {
            let completion = Completion {
                format_version: 1,
                recording_id: recording.recording_id,
                participant_id: recording.participant_id,
                finished_at: finished_at()?,
                sources: vec![source.clone()],
                issues: error.map(|e| vec![e.to_string()]).unwrap_or_default(),
                timing,
            };
            Ok(archive.finish(&recording, &completion)?)
        })();
        if let Err(e) = report.as_ref() {
            error.get_or_insert(*e);
        }
        let report = report.ok();
        status.state = if report.as_ref().is_some_and(|r| r.complete) {
            State::Saved
        } else if status.segments > 0 {
            State::Partial
        } else {
            State::Failed
        };
        status.error = error;
        updates.send_replace(status.clone());
        Outcome {
            status,
            report,
            source: Some(source),
        }
    })
}

#[cfg(not(any(
    windows,
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    test
)))]
fn run(
    _: &Archive,
    _: &PreparedTake,
    _: Spec,
    _: Option<Binding>,
    _: &Mailbox,
    updates: &watch::Sender<Status>,
    _: bool,
) -> Outcome {
    let status = Status {
        state: State::Failed,
        error: Some(Error::State),
        ..Default::default()
    };
    updates.send_replace(status.clone());
    Outcome {
        status,
        report: None,
        source: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use localtake_native_core::{RecorderTake, SessionClock};
    use std::time::Duration;

    fn plans() -> (PreparedTake, StartedTake, StoppedTake) {
        let mut clock = SessionClock::new();
        clock.welcome("synthetic-queue-clock");
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(2));
            let now = clock.now_ms();
            let t1 = clock.probe(now).unwrap();
            assert!(clock.accept(t1, now + 100., now + 100., now, "synthetic-queue-clock"));
        }
        let participant = Uuid::new_v4();
        let mut take = RecorderTake {
            id: Uuid::new_v4(),
            command_id: Uuid::new_v4(),
            created_at: "2026-11-03T12:00:00Z".into(),
            phase: "preparing".into(),
            participants: vec![participant],
            ready: vec![],
            excluded: Default::default(),
            start_at: None,
            stop_at: None,
            markers: Vec::new(),
        };
        let prepared = clock
            .prepare_take(Uuid::new_v4(), participant, take.clone())
            .unwrap();
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(clock.now_ms() + 1100.);
        let start = prepared.start(&take, &clock).unwrap();
        let stop = start
            .stop(take.id, take.start_at.unwrap() + 1000., &clock)
            .unwrap();
        (prepared, start, stop)
    }
    fn mailbox(prepared: &PreparedTake) -> Arc<Mailbox> {
        let mailbox = Arc::new(Mailbox::new(prepared, 4));
        mailbox.queue.lock().unwrap().admission = Admission::Prepared;
        mailbox
    }
    #[cfg(windows)]
    #[test]
    fn screen_input_requires_provenance_and_rejects_camera_mask_and_identity() {
        let (plan, start, _) = plans();
        let screen_mailbox = || {
            let mut m = Mailbox::new(&plan, 6);
            m.screen = true;
            m.queue.get_mut().unwrap().admission = Admission::Prepared;
            Arc::new(m)
        };
        let input = Input {
            mailbox: screen_mailbox(),
        };
        assert_eq!(
            input.bind_original_mute(Arc::new(AtomicBool::new(true))),
            Err(Error::State)
        );
        input.start(start.clone()).unwrap();
        assert_eq!(
            input.frame(plan.origin(), 1, vec![128; 6]),
            Err(Error::Input)
        );
        let origin = screen::Origin {
            kind: screen::Kind::Captured,
            qpc_100ns: 10_000_000,
            source_us: 0,
        };
        let input = Input {
            mailbox: screen_mailbox(),
        };
        input.start(start.clone()).unwrap();
        input
            .screen_frame(plan.origin(), 1, vec![128; 6], origin)
            .unwrap();
        assert!(matches!(input.mailbox.next(), Ok(Message::Start(_))));
        let Message::Frame(frame) = input.mailbox.next().unwrap() else {
            panic!("screen picture missing")
        };
        assert_eq!(frame.screen, Some(origin));
        assert_eq!(frame.bytes, vec![128; 6]);
        let input = Input {
            mailbox: mailbox(&plan),
        };
        input.start(start).unwrap();
        assert_eq!(
            input.screen_frame(plan.origin(), 1, vec![128; 4], origin),
            Err(Error::Input)
        );
    }
    #[test]
    fn original_mute_keeps_queued_pictures_times_and_clones_and_rejects_invalid_input() {
        let (plan, start, stop) = plans();
        let mailbox = Arc::new(Mailbox::new(&plan, 6));
        mailbox.queue.lock().unwrap().admission = Admission::Prepared;
        let input = Input {
            mailbox: mailbox.clone(),
        };
        let other = input.clone();
        let gate = Arc::new(AtomicBool::new(false));
        input.bind_original_mute(gate.clone()).unwrap();
        assert_eq!(other.bind_original_mute(gate.clone()), Err(Error::State));
        input.start(start.clone()).unwrap();
        input.frame(plan.origin(), 33333, vec![50; 6]).unwrap();
        gate.store(true, Ordering::Release);
        other
            .frame(
                plan.origin() + Duration::from_micros(33333),
                33334,
                vec![90; 6],
            )
            .unwrap();
        gate.store(false, Ordering::Release);
        input
            .frame(
                plan.origin() + Duration::from_micros(66667),
                33333,
                vec![100; 6],
            )
            .unwrap();
        input.stop(stop).unwrap();
        assert_eq!(mailbox.queue.lock().unwrap().muted_frames, 1);
        assert!(matches!(mailbox.next(), Ok(Message::Start(_))));
        for (at, dt, bytes) in [
            (0, 33333, vec![50; 6]),
            (33333, 33334, vec![16, 16, 16, 16, 128, 128]),
            (66667, 33333, vec![100; 6]),
        ] {
            let Ok(Message::Frame(frame)) = mailbox.next() else {
                panic!("original frame");
            };
            assert_eq!(
                (frame.at_us, frame.duration_us, frame.bytes),
                (at, dt, bytes)
            );
        }
        assert!(matches!(mailbox.next(), Ok(Message::Stop(_))));
        assert_eq!(input.bind_original_mute(gate), Err(Error::State));

        let mailbox = Arc::new(Mailbox::new(&plan, 6));
        mailbox.queue.lock().unwrap().admission = Admission::Prepared;
        let input = Input { mailbox };
        input
            .bind_original_mute(Arc::new(AtomicBool::new(true)))
            .unwrap();
        let (_, foreign, _) = plans();
        assert_eq!(input.start(foreign), Err(Error::State));
        // Start the original plan using its own token, then malformed payload
        // still terminates admission rather than becoming fabricated black.
        input.start(start).unwrap();
        assert_eq!(
            input.frame(plan.origin(), 33333, vec![1; 5]),
            Err(Error::Input)
        );
        assert_eq!(input.mailbox.queue.lock().unwrap().muted_frames, 0);
    }
    #[test]
    fn small_pictures_survive_a_held_consumer_without_waiting_dropping_or_reordering() {
        let (prepared, start, stop) = plans();
        let frame_bytes = 320 * 180 * 3 / 2;
        let mut queue = Mailbox::new(&prepared, frame_bytes);
        queue.queue.get_mut().unwrap().admission = Admission::Prepared;
        let queue = Arc::new(queue);
        let input = Input {
            mailbox: queue.clone(),
        };
        input.start(start).unwrap();
        // No consumer is polled while eight distinct 30-fps pictures arrive.
        // This is a held-consumer fixture, not a measured OS/disk latency.
        for index in 0..8u64 {
            input
                .frame(
                    prepared.origin() + Duration::from_micros(index * 33333),
                    33333,
                    vec![index as u8; frame_bytes],
                )
                .unwrap();
        }
        input.stop(stop).unwrap();
        assert!(matches!(queue.next(), Ok(Message::Start(_))));
        for index in 0..8u64 {
            let Message::Frame(frame) = queue.next().unwrap() else {
                panic!("missing accepted picture")
            };
            assert_eq!(frame.at_us, index * 33333);
            assert_eq!(frame.duration_us, 33333);
            assert_eq!(frame.bytes, vec![index as u8; frame_bytes]);
        }
        assert!(matches!(queue.next(), Ok(Message::Stop(_))));
        assert_eq!(queue.queue.lock().unwrap().fault, None);
        assert_eq!(queue.queue.lock().unwrap().bytes, 0);
    }
    #[test]
    fn full_frame_queue_reserves_ordered_stop_and_rejects_late_or_foreign_work() {
        let (prepared, start, stop) = plans();
        let mailbox = mailbox(&prepared);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        let (_, foreign, _) = plans();
        assert_eq!(input.start(foreign), Err(Error::State));
        input.start(start.clone()).unwrap();
        assert_eq!(input.start(start), Err(Error::State));
        for _ in 0..MAX_FRAMES {
            input.frame(prepared.origin(), 1, vec![0; 4]).unwrap();
        }
        assert_eq!(mailbox.queue.lock().unwrap().messages.len(), MAX_FRAMES + 1);
        input.stop(stop.clone()).unwrap();
        assert_eq!(input.stop(stop), Err(Error::State));
        assert_eq!(
            input.frame(prepared.origin(), 1, vec![0; 4]),
            Err(Error::State)
        );
        mailbox.close();
        assert!(matches!(mailbox.next(), Ok(Message::Start(_))));
        for _ in 0..MAX_FRAMES {
            assert!(matches!(mailbox.next(), Ok(Message::Frame(_))));
        }
        assert!(matches!(mailbox.next(), Ok(Message::Stop(_))));
        assert!(matches!(mailbox.next(), Err(None)));
        let queue = mailbox.queue.lock().unwrap();
        assert_eq!((queue.frames, queue.bytes), (0, 0));
        assert_eq!(queue.fault, None);
    }
    #[test]
    fn overflow_is_an_explicit_fault_after_the_bounded_accepted_prefix() {
        let (prepared, start, _) = plans();
        let mailbox = mailbox(&prepared);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        input.start(start).unwrap();
        for _ in 0..MAX_FRAMES {
            input.frame(prepared.origin(), 1, vec![0; 4]).unwrap();
        }
        assert_eq!(
            input.frame(prepared.origin(), 1, vec![0; 4]),
            Err(Error::Capacity)
        );
        assert_eq!(
            input.frame(prepared.origin(), 1, vec![0; 4]),
            Err(Error::State)
        );
        assert_eq!(mailbox.queue.lock().unwrap().bytes, MAX_FRAMES * 4);
        assert!(matches!(mailbox.next(), Ok(Message::Start(_))));
        for _ in 0..MAX_FRAMES {
            assert!(matches!(mailbox.next(), Ok(Message::Frame(_))));
        }
        assert!(matches!(mailbox.next(), Err(Some(Error::Capacity))));
    }
    #[test]
    fn byte_budget_and_invalid_origin_cannot_hide_a_missing_frame() {
        let (prepared, start, _) = plans();
        let mut mailbox = Mailbox::new(&prepared, MAX_QUEUED_BYTES);
        mailbox.queue.get_mut().unwrap().admission = Admission::Prepared;
        let mailbox = Arc::new(mailbox);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        input.start(start.clone()).unwrap();
        input
            .frame(prepared.origin(), 1, vec![0; MAX_QUEUED_BYTES])
            .unwrap();
        assert_eq!(
            input.frame(prepared.origin(), 1, vec![0; MAX_QUEUED_BYTES]),
            Err(Error::Capacity)
        );
        assert_eq!(mailbox.queue.lock().unwrap().bytes, MAX_QUEUED_BYTES);
        let mailbox = super::tests::mailbox(&prepared);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        input.start(start).unwrap();
        assert_eq!(
            input.frame(prepared.origin() - Duration::from_millis(1), 1, vec![0; 4]),
            Err(Error::Input)
        );
        assert!(matches!(mailbox.next(), Ok(Message::Start(_))));
        assert!(matches!(mailbox.next(), Err(Some(Error::Input))));
    }
    #[tokio::test(flavor = "current_thread")]
    async fn cancelled_close_and_drop_keep_the_archive_lease_until_actual_thread_exit() {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (prepared, _, _) = plans();
        let mailbox = mailbox(&prepared);
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let held = gate.clone();
        let owner = archive.clone();
        let thread = std::thread::spawn(move || {
            let mut released = held.0.lock().unwrap();
            while !*released {
                released = held.1.wait(released).unwrap();
            }
            drop(owner);
            Outcome {
                status: Status {
                    state: State::Partial,
                    ..Default::default()
                },
                report: None,
                source: None,
            }
        });
        drop(archive);
        let mut worker = Worker {
            mailbox,
            thread: Some(thread),
            joining: None,
            joined: Arc::new((Mutex::new(None), Condvar::new())),
        };
        assert!(
            tokio::time::timeout(Duration::from_millis(5), worker.close())
                .await
                .is_err()
        );
        assert!(matches!(
            Archive::open(root.path()),
            Err(OriginalError::Busy)
        ));
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            *gate.0.lock().unwrap() = true;
            gate.1.notify_one();
        });
        drop(worker); // Waits for the joining task, not only a cancellation flag.
        release.join().unwrap();
        assert!(Archive::open(root.path()).is_ok());
    }
    #[tokio::test(flavor = "current_thread")]
    async fn pull_producer_waits_without_polling_and_is_woken_by_capacity_stop_or_close() {
        let (prepared, start, stop) = plans();
        let mailbox = mailbox(&prepared);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        input.start(start).unwrap();
        for _ in 0..MAX_FRAMES {
            input.frame(prepared.origin(), 1, vec![0; 4]).unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(5), input.wait_capacity())
                .await
                .is_err()
        );
        assert!(matches!(mailbox.next(), Ok(Message::Start(_))));
        assert!(matches!(mailbox.next(), Ok(Message::Frame(_))));
        input.wait_capacity().await.unwrap();
        input.frame(prepared.origin(), 1, vec![0; 4]).unwrap();
        let waiting = input.wait_capacity();
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(Duration::from_millis(5), &mut waiting)
                .await
                .is_err()
        );
        input.stop(stop).unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), &mut waiting)
                .await
                .unwrap(),
            Err(Error::State)
        );
        mailbox.close();
        assert_eq!(input.wait_capacity().await, Err(Error::State));
    }
    #[tokio::test(flavor = "current_thread")]
    async fn panicking_owner_retires_its_queue_and_wakes_a_waiting_producer() {
        let (prepared, start, _) = plans();
        let mailbox = mailbox(&prepared);
        let input = Input {
            mailbox: mailbox.clone(),
        };
        input.start(start).unwrap();
        for _ in 0..MAX_FRAMES {
            input.frame(prepared.origin(), 1, vec![0; 4]).unwrap();
        }
        let waiting = input.wait_capacity();
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(Duration::from_millis(5), &mut waiting)
                .await
                .is_err()
        );
        let retired = mailbox.clone();
        let thread = std::thread::spawn(move || {
            let _retire = Retire(retired);
            panic!("synthetic media owner panic");
        });
        assert!(thread.join().is_err());
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), &mut waiting)
                .await
                .unwrap(),
            Err(Error::State)
        );
        let queue = mailbox.queue.lock().unwrap();
        assert_eq!((queue.messages.len(), queue.frames, queue.bytes), (0, 0, 0));
    }
}
