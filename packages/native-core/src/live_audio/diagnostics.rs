//! Fixed-size room-lifetime counters. No samples, packet bytes, peer IDs or log
//! queues. Writers only touch relaxed atomics; a live snapshot is approximate.
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(crate) struct Counter {
    events: AtomicU64,
    units: AtomicU64,
    last_at: AtomicU64,
    max_units: AtomicU64,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub events: u64,
    pub units: u64,
    pub last_at: u64,
    pub max_units: u64,
}
impl Counter {
    pub(crate) fn add(&self, at: u64, units: u64) {
        self.events.fetch_add(1, Ordering::Relaxed);
        self.units.fetch_add(units, Ordering::Relaxed);
        self.last_at.store(at, Ordering::Relaxed);
        self.max_units.fetch_max(units, Ordering::Relaxed);
    }
    fn snapshot(&self) -> Observation {
        Observation {
            events: self.events.load(Ordering::Relaxed),
            units: self.units.load(Ordering::Relaxed),
            last_at: self.last_at.load(Ordering::Relaxed),
            max_units: self.max_units.load(Ordering::Relaxed),
        }
    }
}
macro_rules! counters {
    ($($name:ident),+ $(,)?) => {
        #[derive(Default)]
        pub(crate) struct Counters { $(pub(crate) $name: Counter),+ }
        #[derive(Clone, Debug, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Diagnostics { $(pub $name: Observation),+ }
        impl Counters {
            pub(super) fn snapshot(&self) -> Diagnostics {
                Diagnostics { $($name: self.$name.snapshot()),+ }
            }
        }
    };
}
counters!(
    capture_queued,
    capture_consumed,
    capture_invalid,
    capture_expired,
    capture_overflow,
    capture_stale,
    capture_gaps,
    opus_offered,
    opus_published,
    opus_invalid,
    opus_busy,
    opus_stale,
    opus_backward,
    opus_gaps,
    subscriber_skipped,
    subscriber_resets,
    rtp_written,
    rtp_failed,
    rtp_timed_out,
    rtp_retired,
    rtp_backward,
    rtp_late_us,
    rtp_write_us,
);

/// At is the original input sample position. Queued/Consumed/Gaps units are
/// input frames; all other units are blocks. No device or wall clock is stored.
#[derive(Clone, Copy)]
pub enum CaptureEvent {
    Queued,
    Consumed,
    Invalid,
    Expired,
    Overflow,
    Stale,
    Gaps,
}
impl Counters {
    pub(super) fn capture(&self, event: CaptureEvent, at: u64, units: u64) {
        let counter = match event {
            CaptureEvent::Queued => &self.capture_queued,
            CaptureEvent::Consumed => &self.capture_consumed,
            CaptureEvent::Invalid => &self.capture_invalid,
            CaptureEvent::Expired => &self.capture_expired,
            CaptureEvent::Overflow => &self.capture_overflow,
            CaptureEvent::Stale => &self.capture_stale,
            CaptureEvent::Gaps => &self.capture_gaps,
        };
        counter.add(at, units);
    }
}
