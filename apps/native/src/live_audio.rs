//! One bounded disposable mono feed from the first consented microphone.
//! WAV values/rate/channels remain independent. No device or file opens here.
use super::opus_encoder;
use super::{audio_source::Observer, audio_worker::Settings};
use localtake_native_core::live_audio::{Audio, CaptureEvent, RATE, SAMPLES, Source, Stop};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};

#[path = "live_audio/preparation.rs"]
mod preparation;
pub(crate) type Readiness = oneshot::Receiver<Result<(), String>>;

const BLOCKS: usize = 8;
const FRAMES: usize = 4096;
#[cfg(any(all(target_os = "android", debug_assertions), test))]
#[path = "live_audio/cost.rs"]
mod cost;
struct Block {
    revision: u64,
    epoch: u64,
    position: u64,
    received: Instant,
    values: Vec<f32>,
}
struct Mailbox {
    sender: mpsc::Sender<Option<Block>>,
    closed: AtomicBool,
    epoch: AtomicU64,
    stop: Mutex<Option<Stop>>,
    audio: Audio,
    settings: Settings,
}
#[derive(Clone)]
pub(crate) struct Input {
    mailbox: Arc<Mailbox>,
}
pub(crate) struct Worker {
    mailbox: Arc<Mailbox>,
    thread: Option<JoinHandle<()>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<bool>, Condvar)>,
}
impl Mailbox {
    fn new(audio: Audio, settings: Settings) -> (Arc<Self>, mpsc::Receiver<Option<Block>>) {
        let (sender, inbox) = mpsc::channel(BLOCKS);
        (
            Arc::new(Self {
                sender,
                closed: AtomicBool::new(false),
                epoch: AtomicU64::new(0),
                stop: Mutex::new(None),
                audio,
                settings,
            }),
            inbox,
        )
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let stop = self.stop.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(stop) = stop {
            stop.close();
        }
        // An empty inbox needs a wakeup. A full inbox is already a wakeup;
        // its values are dropped with the receiver before the actual join.
        let _ = self.sender.try_send(None);
    }
    fn next(&self, inbox: &mut mpsc::Receiver<Option<Block>>) -> Option<Block> {
        loop {
            if self.closed.load(Ordering::Acquire) {
                return None;
            }
            let block = inbox.blocking_recv()??;
            if self.closed.load(Ordering::Acquire) {
                return None;
            }
            if block.epoch != self.epoch.load(Ordering::Acquire)
                || self.audio.capture_revision() != Some(block.revision)
            {
                self.audio
                    .note_capture(CaptureEvent::Stale, block.position, 1);
                continue;
            }
            if block.received.elapsed() > Duration::from_millis(200) {
                self.audio
                    .note_capture(CaptureEvent::Expired, block.position, 1);
                continue;
            }
            return Some(block);
        }
    }
}
impl Observer for Input {
    fn samples(&self, settings: Settings, position: u64, values: &[f32]) {
        self.samples_at_revision(settings, position, values, None);
    }
    fn close(&self) {
        self.mailbox.close();
    }
}
struct RevisionInput {
    input: Input,
    revision: u64,
}
impl Observer for RevisionInput {
    fn samples(&self, settings: Settings, position: u64, values: &[f32]) {
        self.input
            .samples_at_revision(settings, position, values, Some(self.revision));
    }
    fn close(&self) {
        self.input.mailbox.close();
    }
}
impl Input {
    // A live-only endpoint belongs to one consent generation. Fast pause and
    // resume must not promote its old buffers into the replacement source.
    pub(crate) fn at_revision(self, revision: u64) -> Arc<dyn Observer> {
        Arc::new(RevisionInput {
            input: self,
            revision,
        })
    }
    fn samples_at_revision(
        &self,
        settings: Settings,
        position: u64,
        values: &[f32],
        expected: Option<u64>,
    ) {
        let Some(revision) = self.mailbox.audio.capture_revision() else {
            return;
        };
        if expected.is_some_and(|r| r != revision) {
            return;
        }
        let channels = usize::from(settings.channels);
        if settings != self.mailbox.settings
            || values.is_empty()
            || values.len() % channels != 0
            || values.len() / channels > FRAMES
            || values.iter().any(|v| !v.is_finite())
        {
            self.mailbox
                .audio
                .note_capture(CaptureEvent::Invalid, position, 1);
            return;
        }
        if self.mailbox.closed.load(Ordering::Acquire) {
            self.mailbox
                .audio
                .note_capture(CaptureEvent::Stale, position, 1);
            return;
        }
        // Mean of all channels of this one microphone, never across sources.
        let values: Vec<f32> = values
            .chunks_exact(channels)
            .map(|frame| {
                (frame.iter().map(|v| f64::from(*v)).sum::<f64>() / channels as f64).clamp(-1., 1.)
                    as f32
            })
            .collect();
        let frames = values.len() as u64;
        let block = Block {
            revision,
            epoch: self.mailbox.epoch.load(Ordering::Acquire),
            position,
            received: Instant::now(),
            values,
        };
        match self.mailbox.sender.try_send(Some(block)) {
            Ok(()) => self
                .mailbox
                .audio
                .note_capture(CaptureEvent::Queued, position, frames),
            Err(mpsc::error::TrySendError::Full(_)) => {
                // Invalidate the queued prefix without capture touching the
                // consumer. The rejected block is lost; subsequent fresh input
                // restarts the disposable encoder after the receiver drains.
                self.mailbox.epoch.fetch_add(1, Ordering::AcqRel);
                self.mailbox
                    .audio
                    .note_capture(CaptureEvent::Overflow, position, 1);
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                self.mailbox
                    .audio
                    .note_capture(CaptureEvent::Stale, position, 1);
            }
        }
    }
}

// Symmetric, normalized Blackman-windowed low-pass. 64 fractional phases,
// cutoff <=20 kHz and <=45% of input rate, >=12 input samples on either side.
// No zero padding,
// gap interpolation, extra PCM clock, or original-format conversion.
struct Resampler {
    rate: u64,
    radius: usize,
    coefficients: Vec<Vec<f32>>,
    values: VecDeque<f32>,
    first: u64,
    end: u64,
    output: u64,
    packet: [f32; SAMPLES],
    len: usize,
    packet_at: u64,
}
fn weighted_sum(values: &VecDeque<f32>, from: usize, weights: &[f32]) -> f32 {
    // Check/split the ring window once. Preserve the original left-to-right
    // f32 multiply/add order with safe slice indexing, no copy or allocation.
    let (front, back) = values.as_slices();
    let skip = from.min(front.len());
    let available = &front[skip..];
    let count = available.len().min(weights.len());
    let first = &available[..count];
    let offset = from - skip;
    let second = &back[offset..offset + weights.len() - count];
    // Match Iterator::sum's IEEE identity, including an all-negative-zero window.
    let mut sum = -0.0_f32;
    let mut i = 0;
    while i < first.len() {
        sum += first[i] * weights[i];
        i += 1;
    }
    let mut j = 0;
    while j < second.len() {
        sum += second[j] * weights[count + j];
        j += 1;
    }
    sum
}
impl Resampler {
    fn new(rate: u32, first: u64) -> Self {
        let radius = (u64::from(rate) * 24).div_ceil(u64::from(RATE)).max(12) as usize;
        let coefficients =
            super::audio_filter::kernel(radius, (20_000. / f64::from(rate)).min(0.45));
        Self {
            rate: u64::from(rate),
            radius,
            coefficients,
            values: VecDeque::new(),
            first,
            end: first,
            output: ((u128::from(first) + radius as u128) * u128::from(RATE))
                .div_ceil(u128::from(rate)) as u64,
            packet: [0.; SAMPLES],
            len: 0,
            packet_at: 0,
        }
    }
    fn reset_at(&mut self, first: u64) {
        self.values.clear();
        self.first = first;
        self.end = first;
        self.output = ((u128::from(first) + self.radius as u128) * u128::from(RATE))
            .div_ceil(u128::from(self.rate)) as u64;
        self.packet = [0.; SAMPLES];
        self.len = 0;
        self.packet_at = 0;
    }
    fn push(&mut self, values: &[f32], emit: impl FnMut(u64, [f32; SAMPLES])) {
        self.push_with_sum(values, emit, weighted_sum);
    }
    fn push_with_sum(
        &mut self,
        values: &[f32],
        mut emit: impl FnMut(u64, [f32; SAMPLES]),
        sum: impl Fn(&VecDeque<f32>, usize, &[f32]) -> f32,
    ) {
        self.values.extend(values);
        self.end += values.len() as u64;
        loop {
            let position = u128::from(self.output) * u128::from(self.rate);
            let center = (position / u128::from(RATE)) as u64;
            if center + self.radius as u64 >= self.end {
                break;
            }
            let phase = (((position % u128::from(RATE)) * 64 + u128::from(RATE) / 2)
                / u128::from(RATE)) as usize;
            let from = (center - self.radius as u64 - self.first) as usize;
            let value = sum(&self.values, from, &self.coefficients[phase]);
            if self.len == 0 {
                self.packet_at = self.output;
            }
            self.packet[self.len] = value.clamp(-1., 1.);
            self.len += 1;
            self.output += 1;
            if self.len == SAMPLES {
                emit(self.packet_at, self.packet);
                self.len = 0;
            }
        }
        let keep = ((u128::from(self.output) * u128::from(self.rate) / u128::from(RATE)) as u64)
            .saturating_sub(self.radius as u64)
            .min(self.end);
        self.values.drain(..(keep - self.first) as usize);
        self.first = keep;
    }
}
struct Processing<'a>(&'a Audio, u64);
impl Drop for Processing<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.failed(self.1, "Live-Audiothread beendet.");
        }
    }
}
fn run(
    mailbox: &Mailbox,
    mut inbox: mpsc::Receiver<Option<Block>>,
    mut prepared: Option<preparation::Resources>,
) -> Result<(), (u64, opusic_c::ErrorCode)> {
    #[cfg(all(target_os = "android", debug_assertions))]
    let mut costs = cost::Costs::default();
    let mut encoding: Option<(u64, Resampler, Source, opus_encoder::Encoder)> = None;
    while let Some(block) = mailbox.next(&mut inbox) {
        if mailbox.audio.capture_revision() != Some(block.revision) {
            mailbox
                .audio
                .note_capture(CaptureEvent::Stale, block.position, 1);
            continue;
        }
        let _processing = Processing(&mailbox.audio, block.revision);
        mailbox.audio.note_capture(
            CaptureEvent::Consumed,
            block.position,
            block.values.len() as u64,
        );
        if let Some((rev, filter, _, _)) = &encoding {
            if *rev == block.revision && block.position > filter.end {
                mailbox.audio.note_capture(
                    CaptureEvent::Gaps,
                    block.position,
                    block.position - filter.end,
                );
            }
        }
        if encoding.as_ref().is_none_or(|(rev, filter, _, _)| {
            *rev != block.revision || filter.end != block.position
        }) {
            encoding = None;
            let Some(source) = mailbox.audio.source_at_revision(block.revision) else {
                continue;
            };
            {
                let mut stop = mailbox.stop.lock().unwrap();
                if mailbox.closed.load(Ordering::Acquire) {
                    break;
                }
                *stop = Some(source.stopper());
            }
            let (filter, encoder) = match prepared
                .take()
                .filter(|resources| resources.revision == block.revision)
            {
                Some(mut resources) => {
                    resources.filter.reset_at(block.position);
                    (resources.filter, resources.encoder)
                }
                None => {
                    #[cfg(all(target_os = "android", debug_assertions))]
                    let filter_start = Instant::now();
                    let filter = Resampler::new(mailbox.settings.sample_rate, block.position);
                    #[cfg(all(target_os = "android", debug_assertions))]
                    costs.filter_prepare.add(filter_start.elapsed());
                    #[cfg(all(target_os = "android", debug_assertions))]
                    let opus_start = Instant::now();
                    let encoder = opus_encoder::Encoder::new();
                    #[cfg(all(target_os = "android", debug_assertions))]
                    costs.opus_prepare.add(opus_start.elapsed());
                    (filter, encoder.map_err(|error| (block.revision, error))?)
                }
            };
            encoding = Some((block.revision, filter, source, encoder));
            #[cfg(all(target_os = "android", debug_assertions))]
            costs.next_epoch();
        }
        let (_, filter, source, encoder) = encoding.as_mut().unwrap();
        let mut fault = None;
        #[cfg(all(target_os = "android", debug_assertions))]
        let filter_start = Instant::now();
        filter.push(&block.values, |at, samples| {
            if fault.is_none() {
                #[cfg(all(target_os = "android", debug_assertions))]
                let opus_start = Instant::now();
                let packet = encoder.packet(&samples);
                #[cfg(all(target_os = "android", debug_assertions))]
                costs.record_opus(opus_start.elapsed());
                match packet {
                    Ok(bytes) => {
                        #[cfg(all(target_os = "android", debug_assertions))]
                        let publish_start = Instant::now();
                        source.packet(at, bytes);
                        #[cfg(all(target_os = "android", debug_assertions))]
                        costs.publish.add(publish_start.elapsed());
                    }
                    Err(error) => fault = Some(error),
                }
            }
        });
        #[cfg(all(target_os = "android", debug_assertions))]
        costs.filter_inclusive.add(filter_start.elapsed());
        if let Some(error) = fault {
            return Err((block.revision, error));
        }
    }
    Ok(())
}
impl Worker {
    pub(crate) fn spawn(audio: Audio, settings: Settings) -> Result<(Self, Input), String> {
        Self::spawn_for(audio, settings, None, preparation::prepare)
    }
    pub(crate) fn spawn_prepared(
        audio: Audio,
        settings: Settings,
        revision: u64,
    ) -> Result<(Self, Arc<dyn Observer>, Readiness), String> {
        Self::spawn_prepared_with(audio, settings, revision, preparation::prepare)
    }
    fn spawn_prepared_with(
        audio: Audio,
        settings: Settings,
        revision: u64,
        prepare: impl FnOnce(
            &Mailbox,
            u64,
        ) -> Result<Option<preparation::Resources>, opusic_c::ErrorCode>
        + Send
        + 'static,
    ) -> Result<(Self, Arc<dyn Observer>, Readiness), String> {
        if audio.capture_revision() != Some(revision) {
            return Err("Live-Audiofreigabe wurde geändert.".into());
        }
        let (ready, readiness) = oneshot::channel();
        let (worker, input) = Self::spawn_for(audio, settings, Some((revision, ready)), prepare)?;
        Ok((worker, input.at_revision(revision), readiness))
    }
    fn spawn_for(
        audio: Audio,
        settings: Settings,
        preparation: Option<(u64, oneshot::Sender<Result<(), String>>)>,
        prepare: impl FnOnce(
            &Mailbox,
            u64,
        ) -> Result<Option<preparation::Resources>, opusic_c::ErrorCode>
        + Send
        + 'static,
    ) -> Result<(Self, Input), String> {
        settings.validate().map_err(|e| e.to_string())?;
        let (mailbox, inbox) = Mailbox::new(audio, settings);
        let context = mailbox.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-live-audio".into())
            .spawn(move || {
                // Audio before video (Paul, 04.12.): every live packet passes
                // this resampler/encoder thread.
                #[cfg(windows)]
                let _pro_audio = crate::mmcss::ProAudio::enter();
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                crate::audio_qos::interactive();
                struct Retire(Arc<Mailbox>);
                impl Drop for Retire {
                    fn drop(&mut self) {
                        self.0.close();
                        // One bounded debug-only aggregate after this worker
                        // retires. No PCM, packet bytes, endpoint or peer IDs;
                        // capture/Opus counters are room-lifetime totals, RTP
                        // counters may still advance in the independent sender.
                        #[cfg(all(target_os = "android", debug_assertions))]
                        super::android_platform::audio_diagnostic(&format!(
                            "live retired rate={} channels={} counters={:?}",
                            self.0.settings.sample_rate,
                            self.0.settings.channels,
                            self.0.audio.diagnostics(),
                        ));
                    }
                }
                let _retire = Retire(context.clone());
                let prepared = if let Some((revision, ready)) = preparation {
                    match prepare(&context, revision) {
                        Ok(Some(resources)) => {
                            if ready.send(Ok(())).is_err() {
                                return;
                            }
                            Some(resources)
                        }
                        Ok(None) => {
                            let _ = ready.send(Err("Live-Audiovorbereitung abgebrochen.".into()));
                            return;
                        }
                        Err(_) => {
                            let reason = "Live-Audio: Opus-Vorbereitung fehlgeschlagen.";
                            context.audio.failed(revision, reason);
                            let _ = ready.send(Err(reason.into()));
                            return;
                        }
                    }
                } else {
                    None
                };
                if let Err((revision, _)) = run(&context, inbox, prepared) {
                    context
                        .audio
                        .failed(revision, "Live-Audio: Opus-Kodierung fehlgeschlagen.");
                }
            })
            .map_err(|_| "Live-Audiothread konnte nicht gestartet werden.".to_string())?;
        Ok((
            Self {
                mailbox: mailbox.clone(),
                thread: Some(thread),
                joining: None,
                joined: Arc::new((Mutex::new(false), Condvar::new())),
            },
            Input { mailbox },
        ))
    }
    pub(crate) fn request_close(&self) {
        self.mailbox.close();
    }
    pub(crate) async fn close(&mut self) {
        self.request_close();
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                let _ = thread.join();
                *joined.0.lock().unwrap() = true;
                joined.1.notify_all();
            }));
        }
        if let Some(joining) = &mut self.joining {
            let _ = joining.await;
            self.joining.take();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        } else {
            let mut joined = self.joined.0.lock().unwrap();
            while !*joined {
                joined = self.joined.1.wait(joined).unwrap();
            }
        }
    }
}

#[cfg(test)]
#[path = "live_audio_tests.rs"]
pub(crate) mod tests;
