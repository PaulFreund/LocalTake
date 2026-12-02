//! Sender-provided RTP/NTP correspondence, not a receiver/DAC playout clock.
//! One fixed-size mapper per negotiated track, no wall-clock conversion.
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use uuid::Uuid;

const SECOND: i128 = 1 << 32;
const AGE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SenderTime {
    link: Uuid,
    cname: [u8; 32],
    ntp: u64,
}
impl SenderTime {
    /// Nominal 48-kHz decoded audio coordinates, including fractional ASRC
    /// positions. This is not an endpoint/physical clock calibration.
    pub fn advance_audio(self, samples: f64) -> Option<Self> {
        if !samples.is_finite() || !(0.0..=480_000.0).contains(&samples) {
            return None;
        }
        let ticks = (samples / 48_000.0 * (1u64 << 32) as f64).round() as u64;
        Some(Self {
            ntp: self.ntp.wrapping_add(ticks),
            ..self
        })
    }
    /// Comparable only within the same actual link and SDES CNAME. Modular
    /// subtraction handles NTP era wrap; distant/corrupt clocks are not paired.
    /// The sender's wall-clock time (RTCP NTP format) in Unix microseconds.
    /// Only as precise as the two machines' system clocks: a diagnostic for
    /// end-to-end delay, never a timeline or synchronization input.
    pub fn unix_micros(self) -> Option<i64> {
        const NTP_TO_UNIX: i64 = 2_208_988_800;
        let seconds = (self.ntp >> 32) as i64 - NTP_TO_UNIX;
        let fraction = ((self.ntp & 0xffff_ffff) * 1_000_000) >> 32;
        (seconds > 0).then(|| seconds * 1_000_000 + fraction as i64)
    }
    pub fn difference_us(self, other: Self) -> Option<i64> {
        if self.link != other.link || self.cname != other.cname {
            return None;
        }
        let delta = self.ntp.wrapping_sub(other.ntp) as i64;
        if i128::from(delta).abs() > 10 * SECOND {
            return None;
        }
        Some((i128::from(delta) * 1_000_000 / SECOND) as i64)
    }
}

/// A fractional nominal 48-kHz position. RTP distances require the caller's
/// same-source binding; sender times retain their own link/CNAME identity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleTime {
    pub timestamp: u32,
    pub fraction: f64,
    pub sender_time: Option<SenderTime>,
}
impl SampleTime {
    pub fn valid(self) -> bool {
        self.fraction.is_finite() && (0.0..1.0).contains(&self.fraction)
    }
    pub fn advance(self, samples: f64) -> Option<Self> {
        if !self.valid() || !samples.is_finite() || !(0.0..=480_000.0).contains(&samples) {
            return None;
        }
        let offset = self.fraction + samples;
        let whole = offset.floor();
        Some(Self {
            timestamp: self.timestamp.wrapping_add(whole as u32),
            fraction: offset - whole,
            sender_time: self.sender_time.and_then(|t| t.advance_audio(samples)),
        })
    }
    pub fn distance(self, other: Self) -> Option<f64> {
        if !self.valid() || !other.valid() {
            return None;
        }
        let distance = f64::from(self.timestamp.wrapping_sub(other.timestamp) as i32)
            + self.fraction
            - other.fraction;
        (distance.abs() <= 480_000.0).then_some(distance)
    }
}

/// Counts media items admitted to the own bounded handoff, not decoded/rendered
/// frames or network delivery. Latest is cleared on mute/pause/failure.
#[derive(Clone, Debug)]
pub struct Timing {
    pub peer: Uuid,
    pub stream: Uuid,
    pub mapped: u64,
    pub unmapped: u64,
    pub latest: Option<SenderTime>,
}
impl Timing {
    pub(crate) fn new(peer: Uuid, stream: Uuid) -> Self {
        Self {
            peer,
            stream,
            mapped: 0,
            unmapped: 0,
            latest: None,
        }
    }
    pub(crate) fn record(&mut self, time: Option<SenderTime>) {
        self.latest = time;
        if time.is_some() {
            self.mapped += 1;
        } else {
            self.unmapped += 1;
        }
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    ntp: u64,
    rtp: u32,
    received: Instant,
}
pub(crate) struct Mapper {
    rate: u32,
    link: Uuid,
    ssrc: Option<u32>,
    cname: Option<[u8; 32]>,
    anchor: Option<Anchor>,
    ready: bool,
}
impl Mapper {
    pub(crate) fn new(rate: u32, link: Uuid) -> Self {
        assert!(matches!(rate, 48_000 | 90_000));
        Self {
            rate,
            link,
            ssrc: None,
            cname: None,
            anchor: None,
            ready: false,
        }
    }
    pub(crate) fn bind(&mut self, ssrc: u32) {
        if self.ssrc != Some(ssrc) {
            self.ssrc = Some(ssrc);
            self.cname = None;
            self.anchor = None;
            self.ready = false;
        }
    }
    pub(crate) fn cname(&mut self, ssrc: u32, value: &[u8]) {
        if self.ssrc != Some(ssrc) || value.is_empty() || value.len() > 255 {
            return;
        }
        let hash: [u8; 32] = Sha256::digest(value).into();
        if self.cname.is_some_and(|old| old != hash) {
            self.anchor = None;
            self.ready = false;
        }
        self.cname = Some(hash);
    }
    pub(crate) fn report(&mut self, ssrc: u32, ntp: u64, rtp: u32, received: Instant) {
        // Reports before the first codec/SSRC-validated RTP packet are ignored.
        if self.ssrc != Some(ssrc) {
            return;
        }
        if ntp == 0 {
            self.anchor = None;
            self.ready = false;
            return;
        }
        let next = Anchor { ntp, rtp, received };
        if let Some(old) = self.anchor {
            let delta = ntp.wrapping_sub(old.ntp) as i64;
            if delta <= 0 {
                return;
            } // duplicate/reordered report
            if i128::from(delta) < SECOND / 4 {
                return;
            }
            let ticks = i64::from(rtp.wrapping_sub(old.rtp) as i32);
            let expected = i128::from(delta) * i128::from(self.rate) / SECOND;
            // A guard against discontinuities, not a measured clock/drift fit:
            // nominal rate with 50 ms + 2000 ppm tolerance over the SR interval.
            let tolerance = i128::from(self.rate / 20) + expected / 500;
            self.ready = received
                .checked_duration_since(old.received)
                .is_some_and(|d| d <= AGE)
                && i128::from(delta) <= 30 * SECOND
                && ticks > 0
                && (i128::from(ticks) - expected).abs() <= tolerance;
        } else {
            self.ready = false;
        }
        // A jump starts a new provisional pair instead of retaining the old
        // relation or attaching an unchecked new time to a media item.
        self.anchor = Some(next);
    }
    pub(crate) fn map(&self, rtp: u32, now: Instant) -> Option<SenderTime> {
        let anchor = self.anchor?;
        let cname = self.cname?;
        if !self.ready || now.checked_duration_since(anchor.received)? > AGE {
            return None;
        }
        let ticks = i64::from(rtp.wrapping_sub(anchor.rtp) as i32);
        if ticks.abs() > i64::from(self.rate) * 10 {
            return None;
        }
        let delta = i128::from(ticks) * SECOND / i128::from(self.rate);
        Some(SenderTime {
            link: self.link,
            cname,
            ntp: anchor.ntp.wrapping_add(delta as u64),
        })
    }
}

#[cfg(test)]
#[path = "media_clock_tests.rs"]
mod tests;
