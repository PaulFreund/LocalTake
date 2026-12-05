//! Bounded interleaved F32/sample-clock input and joined WAV writer. No device,
//! resampler or recording completion. Explicit original mute replaces valid
//! admitted samples with zero; missing/invalid samples still fail this take.
use super::video_worker::Binding;
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    originals::{
        Archive, AudioSegment, Codec, Kind, OriginalError, SourceState, SourceStatus, Track,
    },
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Instant,
};
use tokio::sync::watch;
use uuid::Uuid;
#[cfg(debug_assertions)]
#[path = "audio_worker/diagnostics.rs"]
mod diagnostics;
#[derive(Clone, Copy)]
enum WritePhase {
    Open,
    Samples,
    Seal,
}
// Mono/stereo must be able to use the existing 1-MiB payload budget while
// durable file I/O holds the consumer. Coalesced blocks remain <=4096 frames.
const MAX_BLOCKS: usize = 64;
const MAX_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_BLOCK_FRAMES: usize = 4096;
const MAX_SAMPLE: u64 = 9_007_199_254_740_991;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    State,
    Clock,
    Capacity,
    Interrupted,
    Thread,
    Archive(OriginalError),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => f.write_str("Audioformat oder PCM-Block ungültig."),
            Self::State => f.write_str("Audioworker ist nicht für diesen Auftrag bereit."),
            Self::Clock => f.write_str(
                "Audio-Sampleclock oder Samplefolge ist unterbrochen. Teilbestand prüfen.",
            ),
            Self::Capacity => f.write_str("Audiowarteschlange voll. Teilbestand prüfen."),
            Self::Interrupted => f.write_str("Audioworker ohne bestätigten Stop beendet."),
            Self::Thread => f.write_str("Audiothread konnte nicht bestätigt beendet werden."),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) sample_rate: u32,
    pub(crate) channels: u16,
}
impl Settings {
    pub(crate) fn validate(self) -> Result<()> {
        if !(8000..=192000).contains(&self.sample_rate) || !(1..=8).contains(&self.channels) {
            Err(Error::Input)
        } else {
            Ok(())
        }
    }
    pub(crate) fn track(self, plan: &PreparedTake, label: String) -> Result<Track> {
        self.validate()?;
        if label.trim().is_empty() || label.encode_utf16().count() > 120 {
            return Err(Error::Input);
        }
        Ok(Track {
            format_version: 1,
            track_id: Uuid::new_v4(),
            epoch_id: Uuid::new_v4(),
            label,
            kind: Kind::Audio,
            codec: Codec::PcmF32,
            width: None,
            height: None,
            frame_rate: None,
            bitrate: None,
            sample_rate: Some(self.sample_rate),
            channels: Some(self.channels),
            local_start_ms: 0.,
            clock: plan.clock().original(),
            settings: Default::default(),
        })
    }
}
/// Device sample positions with one measured correlation to the room origin.
/// A new device clock requires a new track, never a silent position reset.
#[derive(Clone)]
pub(crate) struct SampleClock {
    id: Uuid,
    token: Uuid,
    rate: u32,
    device_first: u64,
    absolute_first: u64,
}
impl SampleClock {
    pub(crate) fn new(
        start: &StartedTake,
        settings: Settings,
        device_first: u64,
        first_at: Instant,
    ) -> Result<Self> {
        settings.validate()?;
        let nanos = first_at
            .checked_duration_since(start.prepared().origin())
            .ok_or(Error::Clock)?
            .as_nanos();
        let local_ms = nanos as f64 / 1e6;
        if device_first > MAX_SAMPLE || (local_ms - start.local_start_ms()).abs() > 1000. {
            return Err(Error::Clock);
        }
        let absolute = (nanos
            .checked_mul(u128::from(settings.sample_rate))
            .ok_or(Error::Clock)?
            + 500_000_000)
            / 1_000_000_000;
        let absolute_first = u64::try_from(absolute)
            .ok()
            .filter(|n| *n <= MAX_SAMPLE)
            .ok_or(Error::Clock)?;
        Ok(Self {
            id: Uuid::new_v4(),
            token: start.prepared().token(),
            rate: settings.sample_rate,
            device_first,
            absolute_first,
        })
    }
    pub(crate) fn first_sample(&self) -> u64 {
        self.absolute_first
    }
    /// Bind an already validated room-origin sample index to this take.
    pub(crate) fn on_room_clock(start: &StartedTake, settings: Settings, first: u64) -> Result<Self> {
        settings.validate()?;
        let ms = first as f64 * 1000. / f64::from(settings.sample_rate);
        if first > MAX_SAMPLE || (ms - start.local_start_ms()).abs() > 1000. {
            return Err(Error::Clock);
        }
        Ok(Self {
            id: Uuid::new_v4(),
            token: start.prepared().token(),
            rate: settings.sample_rate,
            device_first: first,
            absolute_first: first,
        })
    }
    pub(crate) fn absolute(&self, position: u64) -> Result<u64> {
        position
            .checked_sub(self.device_first)
            .and_then(|n| self.absolute_first.checked_add(n))
            .filter(|n| *n <= MAX_SAMPLE)
            .ok_or(Error::Clock)
    }
}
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
    pub(crate) samples: u64,
    pub(crate) segments: u32,
    pub(crate) bytes: u64,
    pub(crate) saved_us: u64,
    pub(crate) error: Option<Error>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            state: State::Preparing,
            samples: 0,
            segments: 0,
            bytes: 0,
            saved_us: 0,
            error: None,
        }
    }
}
#[derive(Clone)]
pub(crate) struct Outcome {
    pub(crate) status: Status,
    pub(crate) source: SourceStatus,
}
struct Block {
    absolute: u64,
    values: Vec<f32>,
    #[cfg(debug_assertions)]
    queued_at: Instant,
}
enum Message {
    Start(StartedTake),
    Block(Block),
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
    blocks: usize,
    bytes: usize,
    closing: bool,
    fault: Option<Error>,
    clock: Option<Uuid>,
    next: Option<u64>,
    original_mute: Option<Arc<AtomicBool>>,
    muted_frames: u64,
    #[cfg(debug_assertions)]
    diagnostics: diagnostics::Counters,
}
struct Mailbox {
    queue: Mutex<Queue>,
    wake: Condvar,
    available: tokio::sync::Notify,
    token: Uuid,
    settings: Settings,
}
impl Mailbox {
    fn new(plan: &PreparedTake, settings: Settings) -> Self {
        Self {
            queue: Mutex::new(Queue {
                admission: Admission::Preparing,
                messages: VecDeque::new(),
                blocks: 0,
                bytes: 0,
                closing: false,
                fault: None,
                clock: None,
                next: None,
                original_mute: None,
                muted_frames: 0,
                #[cfg(debug_assertions)]
                diagnostics: diagnostics::Counters::default(),
            }),
            wake: Condvar::new(),
            available: tokio::sync::Notify::new(),
            token: plan.token(),
            settings,
        }
    }
    fn close(&self) {
        self.queue.lock().unwrap().closing = true;
        self.wake.notify_all();
        self.available.notify_waiters();
    }
    fn next(&self) -> std::result::Result<Message, Option<Error>> {
        let mut q = self.queue.lock().unwrap();
        loop {
            if let Some(message) = q.messages.pop_front() {
                if let Message::Block(b) = &message {
                    q.blocks -= 1;
                    q.bytes -= b.values.len() * 4;
                    #[cfg(debug_assertions)]
                    q.diagnostics.dequeue(
                        b.values.len() / usize::from(self.settings.channels),
                        b.queued_at,
                        Instant::now(),
                    );
                    self.available.notify_waiters();
                }
                return Ok(message);
            }
            if q.closing || q.fault.is_some() {
                q.admission = Admission::Closed;
                return Err(q.fault);
            }
            q = self.wake.wait(q).unwrap();
        }
    }
    fn retire(&self) {
        let mut q = self.queue.lock().unwrap();
        q.admission = Admission::Closed;
        q.messages.clear();
        q.blocks = 0;
        q.bytes = 0;
        self.available.notify_waiters();
    }
    // Metadata only, fixed-size counters in debug builds. Never log while
    // holding the capture queue, alter admission, or replace a storage result.
    fn measure<T>(&self, phase: WritePhase, f: impl FnOnce() -> T) -> T {
        #[cfg(debug_assertions)]
        self.queue
            .lock()
            .unwrap()
            .diagnostics
            .begin(phase, Instant::now());
        #[cfg(not(debug_assertions))]
        let _ = phase;
        let result = f();
        #[cfg(debug_assertions)]
        self.queue.lock().unwrap().diagnostics.end(Instant::now());
        result
    }
    fn commit_progress(&self, stage: localtake_native_core::originals::CommitStage) {
        #[cfg(debug_assertions)]
        self.queue
            .lock()
            .unwrap()
            .diagnostics
            .progress(stage, Instant::now());
        #[cfg(not(debug_assertions))]
        let _ = stage;
    }
    fn report(&self, event: &str) {
        #[cfg(debug_assertions)]
        {
            let q = self.queue.lock().unwrap();
            let snapshot = q.diagnostics.snapshot(q.blocks, q.bytes, Instant::now());
            drop(q);
            diagnostics::log(event, &snapshot);
        }
        #[cfg(not(debug_assertions))]
        let _ = event;
    }
}
#[derive(Clone)]
pub(crate) struct Input {
    mailbox: Arc<Mailbox>,
}
impl Input {
    /// One immutable binding before the first sample; the take owner may have
    /// armed its writers before it starts the actual capture provider.
    pub(crate) fn bind_original_mute(&self, mute: Arc<AtomicBool>) -> Result<()> {
        let mut q = self.mailbox.queue.lock().unwrap();
        if !matches!(
            q.admission,
            Admission::Preparing | Admission::Prepared | Admission::Started
        ) || q.clock.is_some()
            || q.closing
            || q.fault.is_some()
            || q.original_mute.is_some()
        {
            return Err(Error::State);
        }
        q.original_mute = Some(mute);
        Ok(())
    }
    pub(crate) fn bound_to(&self, plan: &PreparedTake, settings: Settings) -> bool {
        self.mailbox.token == plan.token() && self.mailbox.settings == settings
    }
    /// A capture provider must preserve an explicit failure even when it cannot
    /// submit a malformed/missing packet. Drain only the accepted prefix.
    pub(crate) fn fail(&self, error: Error) {
        let mut q = self.mailbox.queue.lock().unwrap();
        if !q.closing && matches!(q.admission, Admission::Prepared | Admission::Started) {
            q.fault.get_or_insert(error);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
        }
    }
    pub(crate) fn start(&self, start: StartedTake) -> Result<()> {
        let mut q = self.mailbox.queue.lock().unwrap();
        if start.prepared().token() != self.mailbox.token {
            return Err(Error::State);
        }
        if let Some(error) = q.fault {
            return Err(error);
        }
        if q.admission != Admission::Prepared || q.closing {
            return Err(Error::State);
        }
        q.admission = Admission::Started;
        q.messages.push_back(Message::Start(start));
        self.mailbox.wake.notify_one();
        Ok(())
    }
    /// Live callbacks never wait. Invalid/overflowing input closes this take
    /// after the accepted prefix, rather than concealing missing samples.
    pub(crate) fn samples(
        &self,
        clock: &SampleClock,
        position: u64,
        values: Vec<f32>,
    ) -> Result<()> {
        self.samples_with_mute(clock, position, values, false)
    }
    pub(crate) fn samples_with_mute(
        &self,
        clock: &SampleClock,
        position: u64,
        mut values: Vec<f32>,
        muted_at_capture: bool,
    ) -> Result<()> {
        let mut q = self.mailbox.queue.lock().unwrap();
        if q.admission != Admission::Started || q.closing || q.fault.is_some() {
            return Err(Error::State);
        }
        let channels = usize::from(self.mailbox.settings.channels);
        let frames = values.len() / channels;
        let absolute = clock.absolute(position);
        let merge = q.messages.back().is_some_and(|m| match m {
            Message::Block(block) => {
                block.values.len() + values.len() <= MAX_BLOCK_FRAMES * channels
            }
            _ => false,
        });
        let error = if values.is_empty()
            || values.len() % channels != 0
            || frames > MAX_BLOCK_FRAMES
            || values.iter().any(|v| !v.is_finite())
        {
            Some(Error::Input)
        } else if clock.token != self.mailbox.token
            || clock.rate != self.mailbox.settings.sample_rate
            || q.clock.is_some_and(|id| id != clock.id)
            || q.next.is_some_and(|n| n != position)
            || position
                .checked_add(frames as u64)
                .is_none_or(|n| n > MAX_SAMPLE)
            || absolute.is_err()
            || absolute.as_ref().is_ok_and(|n| {
                n.checked_add(frames as u64)
                    .is_none_or(|end| end > MAX_SAMPLE)
            })
        {
            Some(Error::Clock)
        } else if q.blocks == MAX_BLOCKS && !merge || q.bytes + values.len() * 4 > MAX_BYTES {
            Some(Error::Capacity)
        } else {
            None
        };
        if let Some(error) = error {
            q.fault = Some(error);
            self.mailbox.wake.notify_one();
            self.mailbox.available.notify_waiters();
            #[cfg(debug_assertions)]
            let snapshot = q.diagnostics.snapshot(q.blocks, q.bytes, Instant::now());
            drop(q);
            #[cfg(debug_assertions)]
            diagnostics::log(
                match error {
                    Error::Capacity => "capacity",
                    Error::Clock => "clock",
                    _ => "input",
                },
                &snapshot,
            );
            return Err(error);
        }
        q.clock = Some(clock.id);
        q.next = Some(position + frames as u64);
        // Validate the actual provider data first. This gate neither repairs a
        // broken clock nor fills missing samples. Previously queued data stays.
        if muted_at_capture
            || q.original_mute
                .as_ref()
                .is_some_and(|m| m.load(Ordering::Acquire))
        {
            values.fill(0.);
            q.muted_frames = q.muted_frames.saturating_add(frames as u64);
        }
        q.bytes += values.len() * 4;
        if merge {
            let Some(Message::Block(block)) = q.messages.back_mut() else {
                unreachable!()
            };
            // Small native packets must not consume one whole queue slot each.
            // Counters/clock/finite values were checked above; append without
            // padding, rate changes, waiting or growing the 4096-frame budget.
            block.values.reserve_exact(values.len());
            block.values.extend(values);
        } else {
            q.blocks += 1;
            q.messages.push_back(Message::Block(Block {
                absolute: absolute.unwrap(),
                values,
                #[cfg(debug_assertions)]
                queued_at: Instant::now(),
            }));
        }
        #[cfg(debug_assertions)]
        {
            let (blocks, bytes) = (q.blocks, q.bytes);
            q.diagnostics.admit(frames, blocks, bytes);
        }
        self.mailbox.wake.notify_one();
        Ok(())
    }
    pub(crate) fn stop(&self, stop: StoppedTake) -> Result<()> {
        let mut q = self.mailbox.queue.lock().unwrap();
        if q.admission != Admission::Started
            || q.closing
            || q.fault.is_some()
            || stop.started().prepared().token() != self.mailbox.token
        {
            return Err(Error::State);
        }
        q.admission = Admission::Stopping;
        q.messages.push_back(Message::Stop(stop));
        self.mailbox.wake.notify_one();
        self.mailbox.available.notify_waiters();
        Ok(())
    }
    /// Pull/offline producers only. This is a hint for one producer, not a
    /// reservation; a future WASAPI callback must use nonblocking samples().
    pub(crate) async fn wait_capacity(&self) -> Result<()> {
        loop {
            let notified = self.mailbox.available.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let q = self.mailbox.queue.lock().unwrap();
                if q.admission != Admission::Started || q.closing || q.fault.is_some() {
                    return Err(Error::State);
                }
                if q.blocks < MAX_BLOCKS
                    && q.bytes + MAX_BLOCK_FRAMES * usize::from(self.mailbox.settings.channels) * 4
                        <= MAX_BYTES
                {
                    return Ok(());
                }
            }
            notified.await;
        }
    }
}
pub(crate) struct Worker {
    mailbox: Arc<Mailbox>,
    thread: Option<JoinHandle<Outcome>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<Option<Result<Outcome>>>, Condvar)>,
}
impl Worker {
    pub(crate) fn spawn(
        archive: Arc<Archive>,
        plan: PreparedTake,
        settings: Settings,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_inner(archive, plan, settings, binding, false)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    pub(crate) fn spawn_pending_track(
        archive: Arc<Archive>,
        plan: PreparedTake,
        settings: Settings,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_inner(archive, plan, settings, binding, true)
    }
    fn spawn_inner(
        archive: Arc<Archive>,
        plan: PreparedTake,
        settings: Settings,
        binding: Binding,
        register_later: bool,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        settings.validate()?;
        let t = &binding.track;
        if binding.recording.recording_id != plan.recording_id()
            || binding.recording.participant_id != plan.participant_id()
            || binding.recording.room_id != Some(plan.room_id())
            || !binding.recording.track_ids.contains(&t.track_id)
            || t.kind != Kind::Audio
            || t.codec != Codec::PcmF32
            || t.clock != plan.clock().original()
            || t.local_start_ms != 0.
            || t.sample_rate != Some(settings.sample_rate)
            || t.channels != Some(settings.channels)
        {
            return Err(Error::Input);
        }
        let mailbox = Arc::new(Mailbox::new(&plan, settings));
        let input = Input {
            mailbox: mailbox.clone(),
        };
        let queue = mailbox.clone();
        let (updates, state) = watch::channel(Status::default());
        let thread = std::thread::Builder::new()
            .name("localtake-audio-take".into())
            .spawn(move || {
                struct Retire(Arc<Mailbox>);
                impl Drop for Retire {
                    fn drop(&mut self) {
                        self.0.retire();
                    }
                }
                let _retire = Retire(queue.clone());
                run(&archive, &plan, settings, binding, &queue, &updates, register_later)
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
            state,
        ))
    }
    pub(crate) fn request_close(&self) {
        self.mailbox.close();
    }
    pub(crate) async fn close(&mut self) -> Result<Outcome> {
        self.mailbox.close();
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                *joined.0.lock().unwrap() = Some(thread.join().map_err(|_| Error::Thread));
                joined.1.notify_all();
            }));
        }
        if let Some(joining) = &mut self.joining {
            joining.await.map_err(|_| Error::Thread)?;
            self.joining.take();
        }
        self.joined.0.lock().unwrap().clone().ok_or(Error::Thread)?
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
fn run(
    archive: &Archive,
    plan: &PreparedTake,
    settings: Settings,
    binding: Binding,
    mailbox: &Mailbox,
    updates: &watch::Sender<Status>,
    register_later: bool,
) -> Outcome {
    let mut status = Status::default();
    let mut writer: Option<AudioSegment<'_>> = None;
    let mut segment_frames = 0u32;
    let mut saved_us = 0u64;
    let mut start: Option<StartedTake> = None;
    let mut stopped = false;
    let recording = &binding.recording;
    let track = &binding.track;
    let seal = |writer: &mut Option<AudioSegment<'_>>,
                status: &mut Status,
                saved: &mut u64|
     -> Result<()> {
        if let Some(writer) = writer.take() {
            let result = mailbox.measure(WritePhase::Seal, || {
                writer.finish(|stage| mailbox.commit_progress(stage))
            });
            let s = result?;
            status.segments += 1;
            status.bytes += s.byte_length;
            status.saved_us += s.media_duration_us;
            *saved += s.media_duration_us;
        }
        Ok(())
    };
    let mut capture = None;
    let attempt = (|| -> Result<()> {
        // The take owner holds an exclusive resume reservation until Start.
        // Segment writers take their own shared lease after it is published.
        if !plan.resumed() || register_later {
            capture = Some(archive.capture_lease(recording)?);
            if register_later {
                archive.check_writable()?;
            } else {
                archive.prepare(recording, track)?;
            }
        }
        {
            let mut q = mailbox.queue.lock().unwrap();
            if q.closing {
                return Err(Error::Interrupted);
            }
            q.admission = Admission::Prepared;
        }
        status.state = State::Prepared;
        updates.send_replace(status.clone());
        loop {
            match mailbox.next() {
                Ok(Message::Start(plan)) => {
                    if plan.prepared().token() != mailbox.token
                        || plan.prepared().origin().elapsed().as_secs_f64() * 1000.
                            > plan.local_start_ms() + 250.
                    {
                        return Err(Error::State);
                    }
                    start = Some(plan);
                    status.state = State::Armed;
                    updates.send_replace(status.clone());
                }
                Ok(Message::Block(block)) => {
                    let start = start.as_ref().ok_or(Error::State)?;
                    let minimum = (start.local_start_ms() * f64::from(settings.sample_rate) / 1000.)
                        .ceil() as u64;
                    let channels = usize::from(settings.channels);
                    let frames = block.values.len() / channels;
                    let skip = minimum.saturating_sub(block.absolute).min(frames as u64) as usize;
                    let mut offset = skip;
                    while offset < frames {
                        if writer.is_none() {
                            writer = Some(mailbox.measure(WritePhase::Open, || {
                                archive.audio(
                                    recording,
                                    track,
                                    status.segments,
                                    block.absolute + offset as u64,
                                )
                            })?);
                            segment_frames = 0;
                        }
                        let count = (frames - offset)
                            .min((settings.sample_rate * 2 - segment_frames) as usize);
                        mailbox.measure(WritePhase::Samples, || {
                            writer.as_mut().unwrap().samples(
                                &block.values[offset * channels..(offset + count) * channels],
                            )
                        })?;
                        status.samples += count as u64;
                        segment_frames += count as u32;
                        offset += count;
                        if segment_frames == settings.sample_rate * 2 {
                            seal(&mut writer, &mut status, &mut saved_us)?;
                            updates.send_replace(status.clone());
                        }
                    }
                    if status.samples > 0 && status.state != State::Recording {
                        status.state = State::Recording;
                        updates.send_replace(status.clone());
                    }
                }
                Ok(Message::Stop(stop)) => {
                    let started = start.as_ref().ok_or(Error::State)?;
                    if started.local_start_ms() != stop.started().local_start_ms()
                        || started.server_start_ms() != stop.started().server_start_ms()
                    {
                        return Err(Error::State);
                    }
                    stopped = true;
                    break;
                }
                Err(error) => return Err(error.unwrap_or(Error::Interrupted)),
            }
        }
        Ok(())
    })();
    status.state = State::Finalizing;
    updates.send_replace(status.clone());
    let mut error = attempt.err();
    if let Err(e) = seal(&mut writer, &mut status, &mut saved_us) {
        error.get_or_insert(e);
    }
    if status.samples == 0 {
        error.get_or_insert(Error::Archive(OriginalError::Empty));
    }
    drop(capture);
    let state = if error.is_none() && stopped {
        SourceState::Saved
    } else if status.segments > 0 {
        SourceState::Partial
    } else {
        SourceState::Failed
    };
    let source = SourceStatus {
        track_id: track.track_id,
        label: track.label.clone(),
        kind: Kind::Audio,
        state,
        saved_seconds: saved_us as f64 / 1e6,
        captured_seconds: status.samples as f64 / f64::from(settings.sample_rate),
        bytes: status.bytes,
        segments: status.segments,
        error: error.map(|e| e.to_string()),
        warning: {
            let frames = mailbox.queue.lock().unwrap().muted_frames;
            (frames > 0).then(|| format!("Originalmaske: {frames} zugelassene Audio-Sampleframes durch Stille ersetzt. Live und Vorschau getrennt."))
        },
    };
    status.state = match state {
        SourceState::Saved => State::Saved,
        SourceState::Partial => State::Partial,
        _ => State::Failed,
    };
    status.error = error;
    mailbox.report("finished");
    updates.send_replace(status.clone());
    Outcome { status, source }
}

#[cfg(test)]
#[path = "audio_worker_tests.rs"]
pub(crate) mod tests;
