use super::super::{
    audio_worker,
    devices::{AudioFormat, Sample, parse_audio_format},
};
use super::{Error, Result, Settings};
use localtake_native_core::StartedTake;
use std::time::{Duration, Instant};

// WASAPI packet flags; checked against the SDK constants in Windows tests.
pub(crate) const DISCONTINUITY: u32 = 1;
pub(crate) const SILENT: u32 = 2;
pub(crate) const TIMESTAMP_ERROR: u32 = 4;
pub(crate) const MAX_PACKET_BYTES: usize = 1024 * 1024;
const MAX_BLOCK: usize = 4096;
const MAX_POSITION: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format(AudioFormat);
impl Format {
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    pub(crate) fn float(settings: Settings) -> Result<Self> {
        settings.validate()?;
        Ok(Self(AudioFormat {
            channels: settings.channels,
            sample_rate: settings.sample_rate,
            container_bits: 32,
            valid_bits: 32,
            sample: Sample::Float,
        }))
    }
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        let format = parse_audio_format(bytes).map_err(|_| Error::Input)?;
        Settings {
            sample_rate: format.sample_rate,
            channels: format.channels,
        }
        .validate()?;
        if format.sample == Sample::Pcm && format.container_bits > 32 {
            return Err(Error::Input);
        }
        Ok(Self(format))
    }
    pub(crate) fn settings(self) -> Settings {
        Settings {
            sample_rate: self.0.sample_rate,
            channels: self.0.channels,
        }
    }
    pub(crate) fn frame_bytes(self) -> usize {
        usize::from(self.0.channels) * usize::from(self.0.container_bits / 8)
    }
    pub(crate) fn packet_bytes(self, frames: u32) -> Result<usize> {
        usize::try_from(frames)
            .ok()
            .filter(|n| *n > 0 && *n <= self.0.sample_rate as usize)
            .and_then(|n| n.checked_mul(self.frame_bytes()))
            .filter(|n| *n <= MAX_PACKET_BYTES)
            .ok_or(Error::Input)
    }
    fn convert(self, bytes: &[u8]) -> Result<Vec<f32>> {
        if bytes.is_empty()
            || bytes.len() % self.frame_bytes() != 0
            || bytes.len() / self.frame_bytes() > MAX_BLOCK
        {
            return Err(Error::Input);
        }
        let width = usize::from(self.0.container_bits / 8);
        bytes
            .chunks_exact(width)
            .map(|chunk| {
                let value = match (self.0.sample, width) {
                    (Sample::Float, 4) => f32::from_le_bytes(chunk.try_into().unwrap()),
                    (Sample::Float, 8) => f64::from_le_bytes(chunk.try_into().unwrap()) as f32,
                    (Sample::Pcm, _) => {
                        let shift = self.0.container_bits - self.0.valid_bits;
                        // WAVEFORMATEXTENSIBLE valid PCM bits are left aligned;
                        // 8-bit PCM is unsigned, wider PCM uses two's complement.
                        let signed = match width {
                            1 => i64::from(chunk[0]) - 128,
                            2 => i64::from(i16::from_le_bytes(chunk.try_into().unwrap())),
                            3 => i64::from(
                                i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8,
                            ),
                            4 => i64::from(i32::from_le_bytes(chunk.try_into().unwrap())),
                            _ => return Err(Error::Input),
                        };
                        ((signed >> shift) as f64 / (1u64 << (self.0.valid_bits - 1)) as f64) as f32
                    }
                    _ => return Err(Error::Input),
                };
                if value.is_finite() {
                    Ok(value)
                } else {
                    Err(Error::Input)
                }
            })
            .collect()
    }
}

/// QPC in 100 ns, as supplied by IAudioCaptureClient::GetBuffer. Measure this
/// correlation with a monotonic bracket, never with packet/callback arrival.
pub(crate) struct Correlation {
    origin: Instant,
    qpc_hns: u64,
    local_ns: i128,
}
impl Correlation {
    pub(crate) fn new(
        origin: Instant,
        before: Instant,
        qpc_hns: u64,
        after: Instant,
    ) -> Result<Self> {
        let bracket = after
            .checked_duration_since(before)
            .ok_or(Error::Timestamp)?;
        let elapsed = before
            .checked_duration_since(origin)
            .ok_or(Error::Timestamp)?;
        if bracket > Duration::from_millis(5) || qpc_hns == 0 {
            return Err(Error::Timestamp);
        }
        Ok(Self {
            origin,
            qpc_hns,
            local_ns: elapsed.as_nanos() as i128 + bracket.as_nanos() as i128 / 2,
        })
    }
    fn instant(&self, qpc_hns: u64, now: Instant) -> Result<Instant> {
        if qpc_hns == 0 {
            return Err(Error::Timestamp);
        }
        let ns = self.local_ns + (i128::from(qpc_hns) - i128::from(self.qpc_hns)) * 100;
        let ns = u64::try_from(ns).map_err(|_| Error::Timestamp)?;
        let time = self
            .origin
            .checked_add(Duration::from_nanos(ns))
            .ok_or(Error::Timestamp)?;
        if time
            > now
                .checked_add(Duration::from_millis(5))
                .ok_or(Error::Timestamp)?
            || now.saturating_duration_since(time) > Duration::from_secs(1)
        {
            return Err(Error::Timestamp);
        }
        Ok(time)
    }
}

pub(crate) struct Packet<'a> {
    pub(crate) position: u64,
    pub(crate) qpc_hns: u64,
    pub(crate) frames: u32,
    pub(crate) flags: u32,
    pub(crate) bytes: Option<&'a [u8]>,
}
pub(crate) struct Timeline {
    start: StartedTake,
    format: Format,
    packets: Packets,
    clock: Option<audio_worker::SampleClock>,
    observer: Option<std::sync::Arc<dyn super::Observer>>,
}
impl Timeline {
    #[cfg(all(target_os = "android", debug_assertions))]
    pub(crate) fn clock_snapshot(&self, qpc_hns: u64, now: Instant) -> ClockSnapshot {
        self.packets.clock_snapshot(qpc_hns, now)
    }
    pub(crate) fn new(
        start: StartedTake,
        format: Format,
        correlation: Correlation,
    ) -> Result<Self> {
        if correlation.origin != start.prepared().origin() {
            return Err(Error::Timestamp);
        }
        Ok(Self {
            start,
            format,
            packets: Packets::new(format, correlation),
            clock: None,
            observer: None,
        })
    }
    /// The driver buffer remains borrowed until this call returns. Conversion
    /// allocates at most one 4096-frame block; the WAV input never blocks.
    pub(crate) fn push(
        &mut self,
        samples: &audio_worker::Input,
        packet: Packet<'_>,
        now: Instant,
    ) -> Result<()> {
        let observer = self.observer.clone();
        self.push_observed(samples, packet, now, observer.as_deref())
    }
    pub(crate) fn observe(&mut self, observer: Option<std::sync::Arc<dyn super::Observer>>) {
        self.observer = observer;
    }
    pub(crate) fn push_observed(
        &mut self,
        samples: &audio_worker::Input,
        packet: Packet<'_>,
        now: Instant,
        observer: Option<&dyn super::Observer>,
    ) -> Result<()> {
        if self.packets.failed {
            return Err(Error::State);
        }
        if !samples.bound_to(self.start.prepared(), self.format.settings()) {
            return Err(Error::State);
        }
        let result = self.packets.push(packet, now, |position, at, values| {
            if self.clock.is_none() {
                self.clock = Some(audio_worker::SampleClock::new(
                    &self.start,
                    self.format.settings(),
                    position,
                    at,
                )?);
            }
            let clock = self.clock.as_ref().unwrap();
            if let Some(observer) = observer {
                observer.samples(self.format.settings(), clock.absolute(position)?, &values);
            }
            samples.samples(clock, position, values)?;
            Ok(())
        });
        if let Err(error) = &result {
            samples.fail(match error {
                Error::Timestamp => audio_worker::Error::Clock,
                Error::Input => audio_worker::Error::Input,
                Error::Worker(e) => *e,
                _ => audio_worker::Error::Interrupted,
            });
        }
        result
    }
}

/// A running room-clock source sends validated PCM to its observer. The room
/// owns the live and take-bound destinations independently of the timeline.
pub(crate) struct LiveTimeline {
    packets: Packets,
    first: Option<(u64, u64)>,
    origin: Instant,
    observer: std::sync::Arc<dyn super::Observer>,
}
impl LiveTimeline {
    #[cfg(all(target_os = "android", debug_assertions))]
    pub(crate) fn clock_snapshot(&self, qpc_hns: u64, now: Instant) -> ClockSnapshot {
        self.packets.clock_snapshot(qpc_hns, now)
    }
    pub(crate) fn new(
        origin: Instant,
        format: Format,
        correlation: Correlation,
        observer: std::sync::Arc<dyn super::Observer>,
    ) -> Result<Self> {
        if correlation.origin != origin {
            return Err(Error::Timestamp);
        }
        Ok(Self {
            packets: Packets::new(format, correlation),
            first: None,
            origin,
            observer,
        })
    }
    pub(crate) fn push(&mut self, packet: Packet<'_>, now: Instant) -> Result<()> {
        let settings = self.packets.format.settings();
        self.packets.push(packet, now, |position, at, values| {
            let (device, absolute) = match self.first {
                Some(first) => first,
                None => {
                    let ns = at
                        .checked_duration_since(self.origin)
                        .ok_or(Error::Timestamp)?
                        .as_nanos();
                    let absolute = ns
                        .checked_mul(u128::from(settings.sample_rate))
                        .and_then(|n| n.checked_add(500_000_000))
                        .map(|n| n / 1_000_000_000)
                        .and_then(|n| u64::try_from(n).ok())
                        .filter(|n| *n <= MAX_POSITION)
                        .ok_or(Error::Timestamp)?;
                    self.first = Some((position, absolute));
                    (position, absolute)
                }
            };
            let absolute = position
                .checked_sub(device)
                .and_then(|n| absolute.checked_add(n))
                .filter(|n| *n <= MAX_POSITION)
                .ok_or(Error::Timestamp)?;
            self.observer.samples(settings, absolute, &values);
            Ok(())
        })
    }
}

// Both modes use the same bounded conversion, driver silence and timestamp
// validation. A failed packet permanently retires this particular timeline.
struct Packets {
    format: Format,
    correlation: Correlation,
    first: Option<(u64, u64)>,
    previous_qpc: Option<u64>,
    next: Option<u64>,
    failed: bool,
}
// Read only on an Android debug failure. The exact validation Instant is
// retained; a later log-arrival time cannot stand in for this correlation.
#[cfg(any(all(target_os = "android", debug_assertions), test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClockSnapshot {
    pub anchor: Option<(u64, u64)>,
    pub expected_position: Option<u64>,
    pub previous_hns: Option<u64>,
    pub sample_local_ns: i128,
    pub now_local_ns: Option<u128>,
}
impl Packets {
    #[cfg(any(all(target_os = "android", debug_assertions), test))]
    fn clock_snapshot(&self, qpc_hns: u64, now: Instant) -> ClockSnapshot {
        ClockSnapshot {
            anchor: self.first,
            expected_position: self.next,
            previous_hns: self.previous_qpc,
            sample_local_ns: self.correlation.local_ns
                + (i128::from(qpc_hns) - i128::from(self.correlation.qpc_hns)) * 100,
            now_local_ns: now
                .checked_duration_since(self.correlation.origin)
                .map(|d| d.as_nanos()),
        }
    }
    fn new(format: Format, correlation: Correlation) -> Self {
        Self {
            format,
            correlation,
            first: None,
            previous_qpc: None,
            next: None,
            failed: false,
        }
    }
    fn push(
        &mut self,
        packet: Packet<'_>,
        now: Instant,
        mut emit: impl FnMut(u64, Instant, Vec<f32>) -> Result<()>,
    ) -> Result<()> {
        if self.failed {
            return Err(Error::State);
        }
        let result = self.push_inner(packet, now, &mut emit);
        self.failed |= result.is_err();
        result
    }
    fn push_inner(
        &mut self,
        packet: Packet<'_>,
        now: Instant,
        emit: &mut impl FnMut(u64, Instant, Vec<f32>) -> Result<()>,
    ) -> Result<()> {
        let bytes = self.format.packet_bytes(packet.frames)?;
        if packet.flags & !(DISCONTINUITY | SILENT | TIMESTAMP_ERROR) != 0
            || packet.flags & TIMESTAMP_ERROR != 0
            || packet.flags & DISCONTINUITY != 0 && self.next.is_some()
            || self.next.is_some_and(|n| n != packet.position)
            || self.previous_qpc.is_some_and(|q| packet.qpc_hns <= q)
            || packet
                .position
                .checked_add(u64::from(packet.frames))
                .is_none_or(|n| n > MAX_POSITION)
        {
            return Err(Error::Timestamp);
        }
        let at = self.correlation.instant(packet.qpc_hns, now)?;
        if let Some((position, qpc)) = self.first {
            let elapsed = (u128::from(packet.position - position) * 10_000_000
                / u128::from(self.format.settings().sample_rate)) as u64;
            let measured = packet.qpc_hns.checked_sub(qpc).ok_or(Error::Timestamp)?;
            // Detect clock jumps even with apparently contiguous counters.
            // This bounds a nominal-rate sanity check, not drift correction or
            // a hardware A/V accuracy guarantee (2 ms + 1000 ppm from anchor).
            if measured.abs_diff(elapsed) > 20_000 + elapsed / 1000 {
                return Err(Error::Timestamp);
            }
        }
        if packet.flags & SILENT == 0 && packet.bytes.is_none_or(|b| b.len() != bytes) {
            return Err(Error::Input);
        }
        if self.first.is_none() {
            self.first = Some((packet.position, packet.qpc_hns));
        }
        let channels = usize::from(self.format.settings().channels);
        let frame_bytes = self.format.frame_bytes();
        for offset in (0..packet.frames as usize).step_by(MAX_BLOCK) {
            let count = MAX_BLOCK.min(packet.frames as usize - offset);
            let values = if packet.flags & SILENT != 0 {
                // Confirmed driver silence is data, never a replacement for a gap.
                vec![0.; count * channels]
            } else {
                self.format.convert(
                    &packet.bytes.unwrap()[offset * frame_bytes..(offset + count) * frame_bytes],
                )?
            };
            emit(packet.position + offset as u64, at, values)?;
        }
        self.next = Some(packet.position + u64::from(packet.frames));
        self.previous_qpc = Some(packet.qpc_hns);
        Ok(())
    }
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "live_timeline_tests.rs"]
mod live_tests;
