//! Camera REALTIME/BOOTTIME nanoseconds to the exact room Instant. Fixed anchor,
//! bounded paired observations, no callback-arrival timestamp or clock rebasing.
use std::time::Instant;

pub(crate) const REALTIME: i32 = 1;
// Admission budgets, not Android/device accuracy guarantees. Match the existing
// source's 5ms correlation/future and 1s age limits; retain nanosecond precision.
pub(crate) const MAX_BRACKET_NS: i128 = 5_000_000;
pub(crate) const MAX_FUTURE_NS: i128 = 5_000_000;
pub(crate) const MAX_AGE_NS: i128 = 1_000_000_000;
const MAX_ROOM_NS: i128 = 9_007_199_254_740_991_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Error {
    Read = 1,
    Timebase = 2,
    Owner = 3,
    Observation = 4,
    Drift = 5,
    Sequence = 6,
    Age = 7,
    Range = 8,
}
pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) activity: i64,
    pub(crate) capture: i64,
    pub(crate) origin: Instant,
    pub(crate) rate_num: u32,
    pub(crate) rate_den: u32,
}
#[derive(Clone, Copy)]
pub(crate) struct Reading {
    pub(crate) before: Instant,
    pub(crate) boot_ns: i64,
    pub(crate) after: Instant,
}
impl Reading {
    pub(crate) fn relative(self, origin: Instant) -> Result<(i128, i128)> {
        let before = self
            .before
            .checked_duration_since(origin)
            .ok_or(Error::Observation)?;
        let bracket = self
            .after
            .checked_duration_since(self.before)
            .ok_or(Error::Observation)?;
        let after = self
            .after
            .checked_duration_since(origin)
            .ok_or(Error::Observation)?;
        if self.boot_ns <= 0 || bracket.as_nanos() > MAX_BRACKET_NS as u128 {
            return Err(Error::Observation);
        }
        let before = i128::try_from(before.as_nanos()).map_err(|_| Error::Range)?;
        let after = i128::try_from(after.as_nanos()).map_err(|_| Error::Range)?;
        if after > MAX_ROOM_NS {
            return Err(Error::Range);
        }
        Ok((before, after))
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Attempt {
    pub(crate) sequence: u64,
    pub(crate) sensor_ns: i64,
    pub(crate) reading: Reading,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub(crate) sequence: u64,
    pub(crate) sensor_ns: i64,
    pub(crate) at_us: u64,
    pub(crate) signed_age_ns: i64,
    // Absolute bound around the quantized microsecond point, includes rounding.
    pub(crate) error_bound_ns: u64,
}
pub(crate) struct Clock {
    key: Key,
    anchor: Reading,
    anchor_low: i128,
    anchor_high: i128,
    fixed_offset: i128,
    overlap_low: i128,
    overlap_high: i128,
    last_reading: Reading,
    last_sequence: u64,
    last_sensor: i64,
    last_us: Option<u64>,
    max_gap_ns: i128,
    failed: Option<Error>,
    last_attempt: Option<Attempt>,
}
impl Clock {
    pub(crate) fn new(key: Key, source: i32, reading: Reading) -> Result<Self> {
        if source != REALTIME {
            return Err(Error::Timebase);
        }
        if key.activity <= 0 || key.capture <= 0 {
            return Err(Error::Owner);
        }
        if !(1..=1001).contains(&key.rate_den)
            || key.rate_num < key.rate_den
            || u64::from(key.rate_num) > 60 * u64::from(key.rate_den)
        {
            return Err(Error::Range);
        }
        let (before, after) = reading.relative(key.origin)?;
        let low = before - i128::from(reading.boot_ns);
        let high = after - i128::from(reading.boot_ns);
        Ok(Self {
            key,
            anchor: reading,
            anchor_low: low,
            anchor_high: high,
            fixed_offset: low + (high - low) / 2,
            overlap_low: low,
            overlap_high: high,
            last_reading: reading,
            last_sequence: 0,
            last_sensor: 0,
            last_us: None,
            max_gap_ns: 1_000_000_000 * i128::from(key.rate_den) * 5
                / (i128::from(key.rate_num) * 2),
            failed: None,
            last_attempt: None,
        })
    }
    /// Live pictures only: Java skips pictures while the consumer is busy
    /// (sequence stays gap-free), so the sensor time may jump by several frame
    /// intervals. Bounded by the existing one-second age budget; originals keep
    /// the 2.5-interval limit that detects lost pictures.
    pub(crate) fn with_skipped_pictures(mut self) -> Self {
        self.max_gap_ns = self.max_gap_ns.max(MAX_AGE_NS);
        self
    }
    pub(crate) fn key(&self) -> Key {
        self.key
    }
    pub(crate) fn anchor(&self) -> Reading {
        self.anchor
    }
    pub(crate) fn failure(&self) -> Option<Error> {
        self.failed
    }
    pub(crate) fn last_attempt(&self) -> Option<Attempt> {
        self.last_attempt
    }
    pub(crate) fn invalidate(&mut self, error: Error) -> Error {
        *self.failed.get_or_insert(error)
    }
    pub(crate) fn observe(&mut self, reading: Reading) -> Result<()> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = self.observe_inner(reading);
        if let Err(error) = result {
            self.invalidate(error);
        }
        result
    }
    fn observe_inner(&mut self, reading: Reading) -> Result<()> {
        let (before, after) = reading.relative(self.key.origin)?;
        if reading.before < self.last_reading.after || reading.boot_ns < self.last_reading.boot_ns {
            return Err(Error::Observation);
        }
        let low = self.overlap_low.max(before - i128::from(reading.boot_ns));
        let high = self.overlap_high.min(after - i128::from(reading.boot_ns));
        if low > high {
            return Err(Error::Drift);
        }
        // Narrow only the validation interval. Keep the original mapping point
        // and its error bound: observations never move already-defined time.
        self.overlap_low = low;
        self.overlap_high = high;
        self.last_reading = reading;
        Ok(())
    }
    pub(crate) fn project(
        &mut self,
        key: Key,
        sequence: u64,
        sensor_ns: i64,
        reading: Reading,
    ) -> Result<Stamp> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        self.last_attempt = Some(Attempt {
            sequence,
            sensor_ns,
            reading,
        });
        let result = self.project_inner(key, sequence, sensor_ns, reading);
        if let Err(error) = result {
            self.invalidate(error);
        }
        result
    }
    fn project_inner(
        &mut self,
        key: Key,
        sequence: u64,
        sensor_ns: i64,
        reading: Reading,
    ) -> Result<Stamp> {
        if key != self.key {
            return Err(Error::Owner);
        }
        self.observe_inner(reading)?;
        if sequence == 0
            || sequence > i64::MAX as u64
            || self.last_sequence.checked_add(1) != Some(sequence)
            || sensor_ns <= self.last_sensor
        {
            return Err(Error::Sequence);
        }
        if self.last_sequence != 0
            && i128::from(sensor_ns) - i128::from(self.last_sensor) > self.max_gap_ns
        {
            return Err(Error::Sequence);
        }
        let age = i128::from(reading.boot_ns) - i128::from(sensor_ns);
        if !(-MAX_FUTURE_NS..=MAX_AGE_NS).contains(&age) {
            return Err(Error::Age);
        }
        let low = i128::from(sensor_ns) + self.anchor_low;
        let high = i128::from(sensor_ns) + self.anchor_high;
        if low < 0 || high > MAX_ROOM_NS {
            return Err(Error::Range);
        }
        let (before, after) = reading.relative(key.origin)?;
        if high - before > MAX_FUTURE_NS || after - low > MAX_AGE_NS {
            return Err(Error::Age);
        }
        let point = i128::from(sensor_ns) + self.fixed_offset;
        let at_us = u64::try_from(point / 1000).map_err(|_| Error::Range)?;
        if self.last_us.is_some_and(|last| at_us <= last) {
            return Err(Error::Sequence);
        }
        let quantized = i128::from(at_us) * 1000;
        let error_bound_ns = u64::try_from((quantized - low).abs().max((high - quantized).abs()))
            .map_err(|_| Error::Range)?;
        self.last_sequence = sequence;
        self.last_sensor = sensor_ns;
        self.last_us = Some(at_us);
        Ok(Stamp {
            sequence,
            sensor_ns,
            at_us,
            signed_age_ns: i64::try_from(age).map_err(|_| Error::Range)?,
            error_bound_ns,
        })
    }
}

/// Android's elapsedRealtimeNanos uses CLOCK_BOOTTIME. Never substitute
/// CLOCK_MONOTONIC or a wall clock if the OS read fails.
#[cfg(target_os = "android")]
pub(crate) fn read() -> Result<Reading> {
    let before = Instant::now();
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) } != 0 {
        return Err(Error::Read);
    }
    let after = Instant::now();
    let ns = timespec_ns(i128::from(ts.tv_sec), i128::from(ts.tv_nsec))?;
    Ok(Reading {
        before,
        boot_ns: ns,
        after,
    })
}
/// A preempted read (bracket wider than the unchanged 5 ms budget) is read
/// again, at most four times; the last reading is returned as is and the
/// caller's budget check stays authoritative (TASK-0261: one 8.6 ms bracket
/// under load ended the whole camera).
#[cfg(target_os = "android")]
pub(crate) fn read_tight() -> Result<Reading> {
    tight(read)
}
#[cfg(any(target_os = "android", test))]
pub(crate) fn tight(mut read: impl FnMut() -> Result<Reading>) -> Result<Reading> {
    let mut reading = read()?;
    for _ in 1..4 {
        if reading.after.saturating_duration_since(reading.before).as_nanos()
            <= MAX_BRACKET_NS as u128
        {
            break;
        }
        reading = read()?;
    }
    Ok(reading)
}
fn timespec_ns(seconds: i128, nanos: i128) -> Result<i64> {
    if seconds < 0 || !(0..1_000_000_000).contains(&nanos) {
        return Err(Error::Read);
    }
    seconds
        .checked_mul(1_000_000_000)
        .and_then(|ns| ns.checked_add(nanos))
        .and_then(|ns| i64::try_from(ns).ok())
        .filter(|ns| *ns > 0)
        .ok_or(Error::Read)
}

#[cfg(test)]
#[path = "android_camera_clock_tests.rs"]
mod tests;

// Diagnostic state only; normal clients compile neither snapshots nor replay.
#[cfg(feature = "android-camera2-source-probe")]
#[path = "../../../tests/android-camera2-source/admission.rs"]
pub(crate) mod admission;
