//! Local projection of an observed SDK clock relation. Raw PTS stay rational.
//! Bounds cover our arithmetic and host/Instant bracket, not unmeasured device
//! accuracy or the SDK's drift estimate. They are not an original-time proof.
use super::{Error, Result, Time};
use std::time::{Duration, Instant};
/// Records which check failed (diagnosis only) and returns the timing error.
fn fault(reason: &'static str) -> Error {
    crate::video_source::macos::note_time_fault(reason);
    Error::Time
}
const NS: i128 = 1_000_000_000;
const RATE_DEN: i128 = 1 << 52;
const MAX_ANCHOR_DISTANCE_NS: i128 = 366 * 24 * 60 * 60 * NS;
const MAX_LOCAL_NS: i128 = 9_007_199_254_740_991 * 1000;
pub(crate) fn time_bounds_ns(time: Time) -> Option<(i128, i128)> {
    if !time.valid() {
        return None;
    }
    let numerator = i128::from(time.value) * NS;
    let denominator = i128::from(time.scale);
    // A rounded time is only known to within one tick of its own scale.
    let tick = i128::from(time.flags & 2 != 0) * ((NS + denominator - 1) / denominator);
    Some((
        numerator / denominator - tick,
        numerator / denominator + i128::from(numerator % denominator != 0) + tick,
    ))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Relation {
    pub rate: f64, // source units per host second; invert when mapping to host.
    pub source_anchor: Time,
    pub host_anchor: Time,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stamp {
    origin: Instant,
    source: Time,
    relation: Relation,
    low_ns: u64,
    high_ns: u64,
}
impl Stamp {
    /// The same process-local origin used by the measured host/Instant bracket.
    /// Keeping it is an identity check, not a stronger SDK accuracy guarantee.
    pub(crate) fn origin(self) -> Instant {
        self.origin
    }
    pub(crate) fn source(self) -> Time {
        self.source
    }
    pub(crate) fn relation(self) -> Relation {
        self.relation
    }
    pub(crate) fn local_bounds_ns(self) -> (u64, u64) {
        (self.low_ns, self.high_ns)
    }
    pub(super) fn follows(self, previous: Self) -> bool {
        self.low_ns > previous.low_ns && self.high_ns > previous.high_ns
    }
}
#[derive(Clone, Copy)]
struct Range {
    low: i128,
    high: i128,
}
impl Range {
    fn time(time: Time) -> Result<Self> {
        let (low, high) = time_bounds_ns(time)
            .ok_or_else(|| fault("ungültiger Zeitwert der Kamerauhr"))?;
        Ok(Self { low, high })
    }
    fn add(self, other: Self) -> Result<Self> {
        Ok(Self {
            low: self.low.checked_add(other.low).ok_or(Error::Time)?,
            high: self.high.checked_add(other.high).ok_or(Error::Time)?,
        })
    }
    fn sub(self, other: Self) -> Result<Self> {
        Ok(Self {
            low: self.low.checked_sub(other.high).ok_or(Error::Time)?,
            high: self.high.checked_sub(other.low).ok_or(Error::Time)?,
        })
    }
    fn host_delta(self, rate: f64) -> Result<Self> {
        if !rate.is_finite()
            || !(0.999..=1.001).contains(&rate)
            || self.low < -MAX_ANCHOR_DISTANCE_NS
            || self.high > MAX_ANCHOR_DISTANCE_NS
        {
            return Err(fault("Uhrrate oder Ankerabstand ungültig"));
        }
        // Power-of-two scaling preserves the supplied binary64 rate. Round
        // outward to a rational interval; never multiply a large absolute PTS
        // by a float or require a 1/30 s frame to fit exactly into 100 ns.
        let scaled = rate * (RATE_DEN as f64);
        let (low_rate, high_rate) = (scaled.floor() as i128, scaled.ceil() as i128);
        if low_rate <= 0 {
            return Err(Error::Time);
        }
        let mut low = i128::MAX;
        let mut high = i128::MIN;
        for value in [self.low, self.high] {
            let n = value.checked_mul(RATE_DEN).ok_or(Error::Time)?;
            for d in [low_rate, high_rate] {
                let floor = n.div_euclid(d);
                let ceil = floor
                    .checked_add(i128::from(n.rem_euclid(d) != 0))
                    .ok_or(Error::Time)?;
                low = low.min(floor);
                high = high.max(ceil);
            }
        }
        Ok(Self { low, high })
    }
}
pub(super) struct Anchor {
    origin: Instant,
    after: Instant,
    offset: Range,
}
impl Anchor {
    pub(super) fn new(
        origin: Instant,
        before: Instant,
        host: Time,
        after: Instant,
    ) -> Result<Self> {
        // Windows checked_duration_since treats a tiny negative difference as
        // zero. Explicit order keeps this contract independent of that epsilon.
        if after < before || before < origin {
            return Err(fault("Uhrmessung vor dem Start"));
        }
        let width = after.checked_duration_since(before).ok_or(Error::Time)?;
        if width > Duration::from_millis(5) {
            return Err(fault("Uhrmessung länger als 5 ms"));
        }
        let local = Range {
            low: i128::try_from(
                before
                    .checked_duration_since(origin)
                    .ok_or(Error::Time)?
                    .as_nanos(),
            )
            .map_err(|_| Error::Time)?,
            high: i128::try_from(
                after
                    .checked_duration_since(origin)
                    .ok_or(Error::Time)?
                    .as_nanos(),
            )
            .map_err(|_| Error::Time)?,
        };
        Ok(Self {
            origin,
            after,
            offset: local.sub(Range::time(host)?)?,
        })
    }
    pub(super) fn map(&self, source: Time, relation: Relation, now: Instant) -> Result<Stamp> {
        if now < self.after {
            return Err(fault("Zuordnung vor der Uhrmessung"));
        }
        now.checked_duration_since(self.after).ok_or(Error::Time)?;
        let delta = Range::time(source)?
            .sub(Range::time(relation.source_anchor)?)?
            .host_delta(relation.rate)?;
        let local = Range::time(relation.host_anchor)?
            .add(delta)?
            .add(self.offset)?;
        let now = i128::try_from(
            now.checked_duration_since(self.origin)
                .ok_or(Error::Time)?
                .as_nanos(),
        )
        .map_err(|_| Error::Time)?;
        if local.low < 0 {
            return Err(fault("Bildzeit vor dem Start"));
        }
        if local.high > MAX_LOCAL_NS {
            return Err(fault("Bildzeit außerhalb des Bereichs"));
        }
        if local.high - local.low > 5_001_000 {
            return Err(fault("Uhrzuordnung ungenauer als 5 ms"));
        }
        if local.low < now.saturating_sub(NS) {
            return Err(fault("Bildzeit älter als 1 s"));
        }
        if local.high > now + 5_000_000 {
            return Err(fault("Bildzeit in der Zukunft"));
        }
        Ok(Stamp {
            origin: self.origin,
            source,
            relation,
            low_ns: u64::try_from(local.low).map_err(|_| Error::Time)?,
            high_ns: u64::try_from(local.high).map_err(|_| Error::Time)?,
        })
    }
}
