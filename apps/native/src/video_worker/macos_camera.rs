//! Camera facts travel with each original AVC access unit. MP4 presentation
//! time is an explicit microsecond projection, not the raw acquisition clock.
use super::super::video_encoder::{self, Packet};
use crate::video_source::macos::{Stamp, Time};
use std::collections::VecDeque;
pub(crate) const MARKER: &str = "avfoundation-nv12-bt709-limited-v1";
pub(crate) const UUID: [u8; 16] = [
    0xf0, 0xe0, 0x3c, 0x3d, 0x9a, 0xbd, 0x4e, 0x73, 0x8f, 0x37, 0x15, 0x50, 0x71, 0x00, 0x00, 0x01,
];
const MAX_TIME: u64 = 9_007_199_254_740_991;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Origin {
    pub(crate) stamp: Stamp,
    pub(crate) duration: Time,
    pub(crate) sequence: u64,
}
fn valid(t: Time) -> bool {
    t.flags == 1 && t.epoch == 0 && t.scale > 0 && t.value >= 0
}
fn ns(t: Time) -> (i128, i128) {
    let n = i128::from(t.value) * 1_000_000_000;
    let d = i128::from(t.scale);
    (n / d, n / d + i128::from(n % d != 0))
}
impl Origin {
    pub(crate) fn at_us(self) -> u64 {
        let (low, high) = self.stamp.local_bounds_ns();
        (low + (high - low) / 2) / 1000
    }
    pub(crate) fn tail_us(self) -> video_encoder::Result<u32> {
        let rate = self.stamp.relation().rate;
        if !valid(self.duration)
            || self.duration.value <= 0
            || !rate.is_finite()
            || !(0.999..=1.001).contains(&rate)
        {
            return Err(video_encoder::Error::Timing);
        }
        // Only this small duration uses f64. Raw rationals/rate/bounds are
        // persisted too; the rounded final presentation interval is explicit.
        let us = (self.duration.value as f64 * 1_000_000. / f64::from(self.duration.scale) / rate)
            .round();
        if !(1. ..=1_000_000.).contains(&us) {
            return Err(video_encoder::Error::Timing);
        }
        Ok(us as u32)
    }
    pub(crate) fn validate(self, at: u64, duration: u32) -> video_encoder::Result<()> {
        let (low, high) = self.stamp.local_bounds_ns();
        let r = self.stamp.relation();
        if !valid(self.stamp.source())
            || !valid(r.source_anchor)
            || !valid(r.host_anchor)
            || !valid(self.duration)
            || self.duration.value <= 0
            || !r.rate.is_finite()
            || !(0.999..=1.001).contains(&r.rate)
            || self.sequence == 0
            || high < low
            || high > MAX_TIME * 1000
            || high - low > 5_001_000
            || at != self.at_us()
            || at > MAX_TIME
            || duration == 0
            || duration > 1_000_000
            || at
                .checked_add(u64::from(duration))
                .is_none_or(|n| n > MAX_TIME)
            || self.tail_us().is_err()
        {
            return Err(video_encoder::Error::Timing);
        }
        Ok(())
    }
    /// AVFoundation reports a camera locked to 30 fps as 3333/100000 and
    /// 3334/100000 s (MacBook Air, 01.12.), never as exactly 1/30. A rounded
    /// nominal interval within 100 µs is the configured rate; any other rate
    /// stays refused.
    pub(crate) fn period(self, s: video_encoder::Settings) -> bool {
        if !valid(self.duration) || self.duration.value <= 0 || s.rate_num == 0 {
            return false;
        }
        let difference = (i128::from(self.duration.value) * i128::from(s.rate_num)
            - i128::from(s.rate_den) * i128::from(self.duration.scale))
        .abs();
        difference * 10_000 <= i128::from(self.duration.scale) * i128::from(s.rate_num)
    }
    pub(crate) fn follows(self, p: Self) -> bool {
        if p.sequence.checked_add(1) != Some(self.sequence)
            || !valid(self.stamp.source())
            || !valid(p.stamp.source())
            || !valid(p.duration)
        {
            return false;
        }
        let (low, high) = self.stamp.local_bounds_ns();
        let (plow, phigh) = p.stamp.local_bounds_ns();
        let (a, b) = ns(self.stamp.source());
        let (pa, pb) = ns(p.stamp.source());
        let (da, db) = ns(p.duration);
        // A fixed-rate camera may jitter; at most 1ms is admitted. A missing
        // 1..60fps frame exceeds this bound. No missing picture is duplicated.
        low > plow
            && high > phigh
            && a - pb > 0
            && a - pb >= da - 1_000_000
            && b - pa <= db + 1_000_000
    }
    fn payload(self, at: u64, duration: u32) -> Vec<u8> {
        let mut b = UUID.to_vec();
        b.push(1);
        let r = self.stamp.relation();
        for t in [
            self.stamp.source(),
            self.duration,
            r.source_anchor,
            r.host_anchor,
        ] {
            b.extend(t.value.to_be_bytes());
            b.extend(t.scale.to_be_bytes());
            b.extend(t.flags.to_be_bytes());
            b.extend(t.epoch.to_be_bytes());
        }
        b.extend(r.rate.to_bits().to_be_bytes());
        let (low, high) = self.stamp.local_bounds_ns();
        b.extend(low.to_be_bytes());
        b.extend(high.to_be_bytes());
        b.extend(self.sequence.to_be_bytes());
        b.extend(at.to_be_bytes());
        b.extend(duration.to_be_bytes());
        b
    }
}
struct Pending {
    at: u64,
    duration: u32,
    origin: Origin,
}
#[derive(Default)]
pub(super) struct Mux {
    pending: VecDeque<Pending>,
    last: Option<Origin>,
    end: Option<u64>,
}
impl Mux {
    pub(super) fn accept(
        &mut self,
        at: u64,
        duration: u32,
        origin: Origin,
    ) -> video_encoder::Result<()> {
        origin.validate(at, duration)?;
        if self.pending.len() >= video_encoder::MAX_PENDING {
            return Err(video_encoder::Error::Limit);
        }
        if self.last.is_some_and(|p| !origin.follows(p)) || self.end.is_some_and(|end| end != at) {
            return Err(video_encoder::Error::Timing);
        }
        self.end = Some(at + u64::from(duration));
        self.last = Some(origin);
        self.pending.push_back(Pending {
            at,
            duration,
            origin,
        });
        Ok(())
    }
    pub(super) fn packet(&mut self, p: Packet) -> video_encoder::Result<Packet> {
        let item = self
            .pending
            .pop_front()
            .ok_or(video_encoder::Error::Timing)?;
        if item.at != p.timestamp_us || item.duration != p.duration_us {
            return Err(video_encoder::Error::Timing);
        }
        let payload = item.origin.payload(item.at, item.duration);
        super::codec::provenance::insert(p, &payload)
    }
    pub(super) fn empty(&self) -> bool {
        self.pending.is_empty()
    }
}
#[cfg(test)]
#[path = "macos_camera_tests.rs"]
pub(crate) mod tests;
