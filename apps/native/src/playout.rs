//! Disposable mono playout: adaptive reserve and slow relative clock correction.
use super::{MAX_AGE, RATE};
use localtake_native_core::media_clock::{SampleTime, SenderTime};
#[path = "playout_time.rs"]
mod source_time;
pub(super) struct Window {
    pub(super) first: SampleTime,
    pub(super) last: SampleTime,
    pub(super) received: Instant,
}
use std::{collections::VecDeque, sync::OnceLock, time::Instant};
pub(super) const RADIUS: usize = 24;
const HISTORY: usize = 2 * RADIUS;
pub(super) const CAPACITY: usize = 9600 + HISTORY;
const SPANS: usize = 82; // 120-sample minimum Opus packets, including history
/// 30 ms (was 40 ms): one 20 ms packet plus a third for arrival and output
/// jitter. An underrun raises the floor by 20 ms, which decays every 4 s.
/// Measured 04.12.: ~60-70 ms of ~136 ms Windows -> Mac audio sat here.
const MIN_RESERVE: usize = 1440;
/// Reserve per unit of smoothed jitter (was 4).
const JITTER_FACTOR: f64 = 3.;
const MAX_RESERVE: usize = 5760;
const STEP: usize = 480;
/// Peak level below which a playout splice may shorten a quiet interval.
const QUIET_PEAK: f32 = 0.001; // -60 dBFS
/// At most 0.2 % (3.5 cents, inaudible for speech): drains 2 ms of surplus
/// delay per second. 0.1 % left an underrun's extra reserve for minutes (03.12.).
const MAX_RATIO_DELTA: f64 = 0.002;
/// Stable playback after which the underrun floor drops by one step (was 10 s).
const FLOOR_DECAY_SECONDS: usize = 4;

struct Timing {
    arrival: Option<(u32, Instant)>,
    jitter: f64,
    floor: usize,
    stable: usize,
    error: f64,
    ratio: f64,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            arrival: None,
            jitter: 0.,
            floor: MIN_RESERVE,
            stable: 0,
            error: 0.,
            ratio: 1.,
        }
    }
}
impl Timing {
    fn arrived(&mut self, timestamp: u32, at: Instant) {
        if let Some((previous, received)) = self.arrival {
            let ticks = timestamp.wrapping_sub(previous) as i32;
            if ticks > 0 {
                let elapsed = (at.saturating_duration_since(received).as_secs_f64()
                    - received.saturating_duration_since(at).as_secs_f64())
                    * f64::from(RATE);
                // RFC3550's smoothing formula, only for the contiguous accepted
                // packets in this decoder. This is not an RTCP report counter.
                let deviation = (elapsed - f64::from(ticks)).abs().min(f64::from(RATE));
                self.jitter += (deviation - self.jitter) / 16.;
            }
        }
        self.arrival = Some((timestamp, at));
    }
    fn target(&self) -> usize {
        (((MIN_RESERVE as f64 + JITTER_FACTOR * self.jitter) / STEP as f64).ceil() as usize * STEP)
            .clamp(MIN_RESERVE, MAX_RESERVE)
            .max(self.floor)
    }
    fn underrun(&mut self) {
        self.floor = (self.target() + 2 * STEP).min(MAX_RESERVE);
        self.stable = 0;
        self.error = 0.;
        self.ratio = 1.;
    }
    fn played(&mut self, remaining: f64, count: usize) {
        let alpha = (count as f64 / f64::from(RATE)).min(1.);
        self.error += (remaining - self.target() as f64 - self.error) * alpha;
        let desired = 1. + (self.error * 0.000001).clamp(-MAX_RATIO_DELTA, MAX_RATIO_DELTA);
        self.ratio += (desired - self.ratio) * alpha;
        self.stable += count;
        if self.stable >= RATE as usize * FLOOR_DECAY_SECONDS {
            self.floor = self.floor.saturating_sub(STEP).max(MIN_RESERVE);
            self.stable = 0;
        }
    }
}
struct Span {
    frames: usize,
    received: Instant,
    clock: SampleTime,
}
pub(super) struct Buffer {
    values: VecDeque<f32>,
    spans: VecDeque<Span>,
    position: f64,
    playing: bool,
    timing: Timing,
}
impl Default for Buffer {
    fn default() -> Self {
        Self {
            values: VecDeque::new(),
            spans: VecDeque::new(),
            position: HISTORY as f64,
            playing: false,
            timing: Timing::default(),
        }
    }
}
impl Buffer {
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.values.len()
    }
    fn discard(&mut self, mut count: usize) {
        self.values.drain(..count);
        while count > 0 {
            let span = self.spans.front_mut().expect("PCM has arrival metadata");
            let consumed = count.min(span.frames);
            span.clock = span
                .clock
                .advance(consumed as f64)
                .expect("bounded PCM position");
            span.frames -= consumed;
            count -= consumed;
            if span.frames == 0 {
                self.spans.pop_front();
            }
        }
    }
    fn rebuffer(&mut self) {
        self.position = HISTORY as f64;
        self.playing = false;
        self.timing.error = 0.;
        self.timing.ratio = 1.;
    }
    fn expire(&mut self, now: Instant) {
        // Packet reordering can put an older arrival behind a newer one.
        // Drop through the last expired span to keep the PCM contiguous.
        let mut frames = 0;
        let mut expired = 0;
        for span in &self.spans {
            frames += span.frames;
            if now.saturating_duration_since(span.received) > MAX_AGE {
                expired = frames;
            }
        }
        if expired > 0 {
            self.discard(expired);
            self.rebuffer();
            if self.values.is_empty() {
                *self = Self::default();
            }
        }
    }
    #[cfg(test)]
    pub(super) fn push(&mut self, values: &[f32], timestamp: u32, received: Instant) {
        self.push_timed(values, timestamp, received, None);
    }
    pub(super) fn push_timed(
        &mut self,
        values: &[f32],
        timestamp: u32,
        received: Instant,
        sender_time: Option<SenderTime>,
    ) {
        if self.append(values, timestamp, received, sender_time) {
            self.timing.arrived(timestamp, received);
        }
    }
    pub(super) fn push_concealed(&mut self, values: &[f32], timestamp: u32, received: Instant) {
        self.append(values, timestamp, received, None);
    }
    fn append(
        &mut self,
        values: &[f32],
        timestamp: u32,
        received: Instant,
        sender_time: Option<SenderTime>,
    ) -> bool {
        if values.len() > CAPACITY {
            *self = Self::default();
            return false;
        }
        if values.is_empty() {
            return false;
        }
        self.expire(received);
        if self.spans.len() == SPANS {
            self.discard(self.spans.front().unwrap().frames);
            self.rebuffer();
        }
        let excess = (self.values.len() + values.len()).saturating_sub(CAPACITY);
        if excess > 0 {
            // Keep the newest bounded PCM. The codec already decoded a
            // continuous packet, so dropping output must not reset that codec.
            self.discard(excess);
            self.rebuffer();
        }
        self.values.extend(values);
        self.spans.push_back(Span {
            frames: values.len(),
            received,
            clock: SampleTime {
                timestamp,
                fraction: 0.,
                sender_time,
            },
        });
        true
    }
    fn priming_frames(&self, count: usize) -> usize {
        (HISTORY + count + self.timing.target()).min(CAPACITY)
    }
    fn quantum_frames(&self, count: usize) -> (usize, usize) {
        let ratio = self.timing.ratio;
        let end = (self.position + (count - 1) as f64 * ratio).floor() as usize + 1;
        let next = (self.position + count as f64 * ratio).floor() as usize;
        (end.max(next), next - HISTORY)
    }
    fn trim_quiet_backlog(&mut self, required: usize) {
        // Keep the entire output quantum and one extra step above the current
        // jitter reserve. Check the skipped samples and the filter history on
        // both sides of the splice, including the first sample after it.
        let kept = required + self.timing.target() + STEP;
        let splice_end = self.position.floor() as usize + STEP + 1;
        if self.values.len() >= kept + STEP
            && self
                .values
                .iter()
                .take(splice_end)
                .all(|sample| sample.abs() <= QUIET_PEAK)
        {
            self.discard(STEP);
        }
    }
    pub(super) fn needs_frames(&mut self, now: Instant, count: usize) -> bool {
        debug_assert!(count > 0);
        self.expire(now);
        let needed = if self.playing {
            self.quantum_frames(count).0
        } else {
            self.priming_frames(count)
        };
        self.values.len() < needed
    }
    #[cfg(test)]
    pub(super) fn mix(&mut self, now: Instant, output: &mut [f32], contributors: &mut [u8]) {
        let _ = self.mix_timed(now, output, contributors);
    }
    pub(super) fn mix_timed(
        &mut self,
        now: Instant,
        output: &mut [f32],
        contributors: &mut [u8],
    ) -> Option<Window> {
        debug_assert_eq!(output.len(), contributors.len());
        if output.is_empty() {
            return None;
        }
        self.expire(now);
        let count = output.len();
        let was_playing = self.playing;
        if !was_playing {
            let needed = self.priming_frames(count);
            if self.values.len() < needed {
                return None;
            }
            self.playing = true;
        }
        let ratio = self.timing.ratio;
        let (required, consumed) = self.quantum_frames(count);
        if required > self.values.len() {
            self.playing = false;
            self.position = HISTORY as f64;
            self.timing.underrun();
            return None;
        }
        if was_playing {
            self.trim_quiet_backlog(required);
        }
        static KERNEL: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
        let window = self.window(count, ratio);
        let kernel = KERNEL.get_or_init(|| super::super::audio_filter::kernel(RADIUS, 0.48));
        for (n, (sample, voices)) in output.iter_mut().zip(contributors).enumerate() {
            let at = self.position + n as f64 * ratio;
            let index = at.floor() as usize;
            let phase = (at - index as f64) * 64.;
            let low = (phase.floor() as usize).min(63);
            let fraction = (phase - low as f64) as f32;
            // Causal 49-tap filter, 24-sample signal delay. Both adjacent phase
            // kernels contribute; no synthetic zero padding at either edge.
            let value: f32 = kernel[low]
                .iter()
                .zip(&kernel[low + 1])
                .enumerate()
                .map(|(k, (a, b))| self.values[index - HISTORY + k] * (a + (b - a) * fraction))
                .sum();
            *sample += value;
            *voices += 1;
        }
        self.position += count as f64 * ratio;
        self.discard(consumed);
        self.position -= consumed as f64;
        self.timing
            .played(self.values.len() as f64 - self.position, count);
        window
    }
}

#[cfg(test)]
#[path = "playout_tests.rs"]
mod tests;
