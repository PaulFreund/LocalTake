//! A signaled Image SyncFence is CLOCK_MONOTONIC render completion, not the
//! Image producer's PTS or original scene/exposure time. Fixed paired anchor;
//! no arrival-time fallback or rebasing across consumer switches.
use super::{Error, Result};
use std::time::{Duration, Instant};
pub(crate) const MAX_BRACKET_NS: u64 = 5_000_000;
pub(crate) const MAX_AGE_NS: i128 = 1_000_000_000;
const MAX_SPAN_NS: i128 = 9_007_199_254_740_991_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) before: Instant,
    pub(crate) monotonic_ns: i64,
    pub(crate) after: Instant,
}
impl Reading {
    fn relative(self, origin: Instant) -> Result<(i128, i128)> {
        let low = self
            .before
            .checked_duration_since(origin)
            .ok_or(Error::Clock)?
            .as_nanos();
        let high = self
            .after
            .checked_duration_since(origin)
            .ok_or(Error::Clock)?
            .as_nanos();
        if self.monotonic_ns <= 0
            || high < low
            || high - low > u128::from(MAX_BRACKET_NS)
            || high > MAX_SPAN_NS as u128
        {
            return Err(Error::Clock);
        }
        Ok((low as i128, high as i128))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fact {
    anchor: Reading,
    observed: Reading,
    raw_image_ns: i64,
    signal_ns: i64,
    low: Instant,
    point: Instant,
    high: Instant,
}
impl Fact {
    pub(crate) fn anchor(self) -> Reading {
        self.anchor
    }
    pub(crate) fn observed(self) -> Reading {
        self.observed
    }
    pub(crate) fn raw_image_ns(self) -> i64 {
        self.raw_image_ns
    }
    pub(crate) fn signal_ns(self) -> i64 {
        self.signal_ns
    }
    pub(crate) fn bounds(self) -> (Instant, Instant, Instant) {
        (self.low, self.point, self.high)
    }
    /// Future room consumers retain all raw facts and explicitly identify the
    /// fence-completion timeline. Quantization is never confused with raw PTS.
    pub(crate) fn relative_ns(self, origin: Instant) -> Result<(u64, u64, u64)> {
        let at = |value: Instant| {
            value
                .checked_duration_since(origin)
                .and_then(|v| u64::try_from(v.as_nanos()).ok())
                .ok_or(Error::Clock)
        };
        Ok((at(self.low)?, at(self.point)?, at(self.high)?))
    }
}
pub(crate) struct Clock {
    anchor: Reading,
    offset_low: i128,
    offset_high: i128,
    overlap: (i128, i128),
    last: Reading,
    previous: Option<(i64, i64)>,
    failed: bool,
}
impl Clock {
    fn failure(&self, stage: &str, raw: i64, signal: i64, observed: Reading) -> Error {
        super::debug_trace(|| {
            format!(
                "capture-clock stage={stage} raw={raw} signal={signal} age_ns={} observed={observed:?} last={:?} previous={:?} anchor={:?} overlap={:?} offsets={:?}",
                i128::from(observed.monotonic_ns) - i128::from(signal),
                self.last,
                self.previous,
                self.anchor,
                self.overlap,
                (self.offset_low, self.offset_high)
            )
        });
        Error::Clock
    }
    pub(crate) fn new(anchor: Reading) -> Result<Self> {
        let (low, high) = anchor.relative(anchor.before)?;
        let offset_low = low - i128::from(anchor.monotonic_ns);
        let offset_high = high - i128::from(anchor.monotonic_ns);
        Ok(Self {
            anchor,
            offset_low,
            offset_high,
            overlap: (offset_low, offset_high),
            last: anchor,
            previous: None,
            failed: false,
        })
    }
    pub(crate) fn project(
        &mut self,
        raw_image_ns: i64,
        signal_ns: i64,
        observed: Reading,
    ) -> Result<Fact> {
        if self.failed {
            return Err(Error::Clock);
        }
        let result = self.project_inner(raw_image_ns, signal_ns, observed);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn project_inner(
        &mut self,
        raw_image_ns: i64,
        signal_ns: i64,
        observed: Reading,
    ) -> Result<Fact> {
        // INVALID is -1, PENDING is i64::MAX. Neither proves completion.
        if raw_image_ns <= 0
            || signal_ns <= 0
            || signal_ns == i64::MAX
            || observed.before < self.last.after
            || observed.monotonic_ns < self.last.monotonic_ns
            || self
                .previous
                .is_some_and(|(raw, signal)| raw_image_ns <= raw || signal_ns <= signal)
        {
            return Err(self.failure("sequence", raw_image_ns, signal_ns, observed));
        }
        let (before, after) = observed
            .relative(self.anchor.before)
            .map_err(|_| self.failure("bracket", raw_image_ns, signal_ns, observed))?;
        let age = i128::from(observed.monotonic_ns) - i128::from(signal_ns);
        if !(0..=MAX_AGE_NS).contains(&age) {
            return Err(self.failure("age", raw_image_ns, signal_ns, observed));
        }
        let low = self
            .overlap
            .0
            .max(before - i128::from(observed.monotonic_ns));
        let high = self
            .overlap
            .1
            .min(after - i128::from(observed.monotonic_ns));
        if low > high {
            return Err(self.failure("overlap", raw_image_ns, signal_ns, observed));
        }
        // Observations narrow validation only. Mapping and uncertainty remain
        // at the original anchor, independent of callback/consumer latency.
        let lower = i128::from(signal_ns) + self.offset_low;
        let upper = i128::from(signal_ns) + self.offset_high;
        if lower < 0
            || upper > MAX_SPAN_NS
            || after - lower > MAX_AGE_NS + i128::from(MAX_BRACKET_NS)
        {
            return Err(self.failure("projection", raw_image_ns, signal_ns, observed));
        }
        let instant = |ns: i128| {
            self.anchor
                .before
                .checked_add(Duration::from_nanos(
                    u64::try_from(ns).map_err(|_| Error::Clock)?,
                ))
                .ok_or(Error::Clock)
        };
        let fact = Fact {
            anchor: self.anchor,
            observed,
            raw_image_ns,
            signal_ns,
            low: instant(lower)?,
            point: instant(lower + (upper - lower) / 2)?,
            high: instant(upper)?,
        };
        self.overlap = (low, high);
        self.last = observed;
        self.previous = Some((raw_image_ns, signal_ns));
        Ok(fact)
    }
}

/// A descheduled sample is not a clock mapping. Retry the paired measurement,
/// never its signal time or fixed anchor, and accept only the existing bound.
#[cfg(any(target_os = "android", test))]
fn paired_read(mut sample: impl FnMut() -> Result<Reading>) -> Result<Reading> {
    for _ in 0..3 {
        let reading = sample()?;
        let span = reading
            .after
            .checked_duration_since(reading.before)
            .ok_or(Error::Clock)?;
        if reading.monotonic_ns <= 0 {
            return Err(Error::Clock);
        }
        if span <= Duration::from_nanos(MAX_BRACKET_NS) {
            return Ok(reading);
        }
    }
    super::debug_trace(|| "capture-clock paired-read exhausted three bounded attempts".into());
    Err(Error::Clock)
}

#[cfg(target_os = "android")]
pub(crate) fn read() -> Result<Reading> {
    paired_read(read_once)
}

#[cfg(target_os = "android")]
fn read_once() -> Result<Reading> {
    let before = Instant::now();
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } != 0 {
        return Err(Error::Clock);
    }
    let after = Instant::now();
    if ts.tv_sec < 0 || !(0..1_000_000_000).contains(&ts.tv_nsec) {
        return Err(Error::Clock);
    }
    let monotonic_ns = i128::from(ts.tv_sec)
        .checked_mul(1_000_000_000)
        .and_then(|n| n.checked_add(i128::from(ts.tv_nsec)))
        .and_then(|n| i64::try_from(n).ok())
        .ok_or(Error::Clock)?;
    Ok(Reading {
        before,
        monotonic_ns,
        after,
    })
}

#[cfg(test)]
#[path = "clock/tests.rs"]
mod tests;
