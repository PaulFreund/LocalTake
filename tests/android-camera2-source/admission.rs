//! Bounded, observational clock state for the opt-in Camera2 Source fixture.
//! Capture uses no allocation or OS clock reads; JSON is written after join.
use super::{Attempt, Clock, Error, Key, Reading};
use std::time::Instant;

fn delta(at: Instant, origin: Instant) -> i128 {
    // Duration's u64 seconds plus nanoseconds fit i128, including the sign.
    match at.checked_duration_since(origin) {
        Some(d) => d.as_nanos() as i128,
        None => -(origin.duration_since(at).as_nanos() as i128),
    }
}
fn key_row(key: Key, origin: Instant) -> [i128; 5] {
    [
        i128::from(key.activity),
        i128::from(key.capture),
        delta(key.origin, origin),
        i128::from(key.rate_num),
        i128::from(key.rate_den),
    ]
}
fn reading_row(value: Reading, origin: Instant) -> [i128; 3] {
    [delta(value.before, origin), i128::from(value.boot_ns), delta(value.after, origin)]
}
fn attempt_row(value: Attempt, origin: Instant) -> [i128; 5] {
    let r = reading_row(value.reading, origin);
    [i128::from(value.sequence), i128::from(value.sensor_ns), r[0], r[1], r[2]]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub(crate) key: [i128; 5],
    pub(crate) anchor: [i128; 3],
    pub(crate) anchor_low: i128,
    pub(crate) anchor_high: i128,
    pub(crate) fixed_offset: i128,
    pub(crate) overlap_low: i128,
    pub(crate) overlap_high: i128,
    pub(crate) last_reading: [i128; 3],
    pub(crate) last_sequence: u64,
    pub(crate) last_sensor: i64,
    pub(crate) last_us: Option<u64>,
    pub(crate) max_gap: i128,
    pub(crate) failed: Option<Error>,
    pub(crate) last_attempt: Option<[i128; 5]>,
}
impl State {
    pub(crate) fn capture(clock: &Clock) -> Self {
        let origin = clock.key.origin;
        Self {
            key: key_row(clock.key, origin),
            anchor: reading_row(clock.anchor, origin),
            anchor_low: clock.anchor_low,
            anchor_high: clock.anchor_high,
            fixed_offset: clock.fixed_offset,
            overlap_low: clock.overlap_low,
            overlap_high: clock.overlap_high,
            last_reading: reading_row(clock.last_reading, origin),
            last_sequence: clock.last_sequence,
            last_sensor: clock.last_sensor,
            last_us: clock.last_us,
            max_gap: clock.max_gap_ns,
            failed: clock.failed,
            last_attempt: clock.last_attempt.map(|a| attempt_row(a, origin)),
        }
    }
    fn json(&self) -> String {
        let key = self.key;
        let anchor = self.anchor;
        let last_reading = self.last_reading;
        let last_us = self.last_us.map_or_else(|| "null".into(), |v| v.to_string());
        let failed = self.failed.map_or_else(|| "null".into(), |e| format!("\"{e:?}\""));
        let attempt = self.last_attempt.map_or_else(|| "null".into(), |a| format!("{a:?}"));
        format!(
            "{{\"key\":{key:?},\"anchor\":{anchor:?},\"anchorLowNs\":{},\"anchorHighNs\":{},\"fixedOffsetNs\":{},\"overlapLowNs\":{},\"overlapHighNs\":{},\"lastReading\":{last_reading:?},\"lastSequence\":{},\"lastSensorNs\":{},\"lastAtUs\":{last_us},\"maxGapNs\":{},\"stickyError\":{failed},\"lastAttempt\":{attempt}}}",
            self.anchor_low, self.anchor_high, self.fixed_offset,
            self.overlap_low, self.overlap_high, self.last_sequence,
            self.last_sensor, self.max_gap,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) before: State,
    pub(crate) after: State,
    pub(crate) provided_key: [i128; 5],
    pub(crate) clock_error: Error,
    pub(crate) new_project_attempt: bool,
}
impl Failure {
    pub(crate) fn capture(before: State, clock: &Clock, provided_key: Key) -> Option<Self> {
        let clock_error = clock.failure()?;
        let after = State::capture(clock);
        Some(Self {
            before,
            after,
            provided_key: key_row(provided_key, clock.key.origin),
            clock_error,
            new_project_attempt: after.last_attempt.is_some()
                && after.last_attempt != before.last_attempt,
        })
    }
    pub(crate) fn json(&self) -> String {
        let before = self.before.json();
        let after = self.after.json();
        let key = self.provided_key;
        let error = self.clock_error;
        let attempt = self.new_project_attempt;
        format!(
            "{{\"version\":1,\"capacity\":1,\"scope\":\"first sticky Clock failure in the source loop; no anchor-construction capture\",\"beforeCapturedBeforeAcquire\":true,\"afterCapturedAfterLeaseRelease\":true,\"serializedAfterOwnerJoin\":true,\"keyColumns\":\"activity,capture,originRelativeNs,rateNumerator,rateDenominator\",\"readingColumns\":\"rustBeforeRelativeNs,bootNs,rustAfterRelativeNs\",\"attemptColumns\":\"sequence,sensorNs,rustBeforeRelativeNs,bootNs,rustAfterRelativeNs\",\"rustInstantsRelativeOnlyToClockOrigin\":true,\"noAbsoluteRustJavaClockComparison\":true,\"clockError\":\"{error:?}\",\"newProjectAttempt\":{attempt},\"providedKey\":{key:?},\"before\":{before},\"after\":{after}}}"
        )
    }
}

// Restoring private state is available only to standalone host tests/replay.
// Android fixture code never obtains a state-restoration entry point.
#[cfg(test)]
pub(crate) fn replay_project(failure: Failure) {
    use std::time::Duration;
    fn instant(origin: Instant, value: i128) -> Instant {
        let amount = u64::try_from(value.unsigned_abs()).expect("bounded replay nanoseconds");
        if value < 0 { origin - Duration::from_nanos(amount) }
        else { origin + Duration::from_nanos(amount) }
    }
    fn key(origin: Instant, row: [i128; 5]) -> Key {
        Key { activity: i64::try_from(row[0]).unwrap(), capture: i64::try_from(row[1]).unwrap(), origin: instant(origin, row[2]), rate_num: u32::try_from(row[3]).unwrap(), rate_den: u32::try_from(row[4]).unwrap() }
    }
    fn reading(origin: Instant, row: [i128; 3]) -> Reading {
        Reading { before: instant(origin, row[0]), boot_ns: i64::try_from(row[1]).unwrap(), after: instant(origin, row[2]) }
    }
    fn attempt(origin: Instant, row: [i128; 5]) -> Attempt {
        Attempt { sequence: u64::try_from(row[0]).unwrap(), sensor_ns: i64::try_from(row[1]).unwrap(), reading: reading(origin, [row[2],row[3],row[4]]) }
    }
    assert!(failure.new_project_attempt);
    let s = failure.before;
    assert_eq!(s.key[2], 0);
    let origin = Instant::now() + Duration::from_secs(2);
    let mut clock = Clock {
        key: key(origin, s.key), anchor: reading(origin, s.anchor),
        anchor_low: s.anchor_low, anchor_high: s.anchor_high, fixed_offset: s.fixed_offset,
        overlap_low: s.overlap_low, overlap_high: s.overlap_high,
        last_reading: reading(origin, s.last_reading), last_sequence: s.last_sequence,
        last_sensor: s.last_sensor, last_us: s.last_us, max_gap_ns: s.max_gap,
        failed: s.failed, last_attempt: s.last_attempt.map(|a| attempt(origin, a)),
    };
    assert_eq!(State::capture(&clock), s);
    let a = attempt(origin, failure.after.last_attempt.unwrap());
    assert_eq!(clock.project(key(origin, failure.provided_key), a.sequence, a.sensor_ns, a.reading), Err(failure.clock_error));
    assert_eq!(State::capture(&clock), failure.after);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const BOOT: i64 = 1_000_000_000_000;
    fn reading(key: Key, at: u64) -> Reading {
        Reading { before: key.origin + Duration::from_nanos(at), boot_ns: BOOT + at as i64, after: key.origin + Duration::from_nanos(at + 100) }
    }
    fn setup() -> (Key, Clock) {
        let key = Key { activity: 1, capture: 2, origin: Instant::now(), rate_num: 30, rate_den: 1 };
        (key, Clock::new(key, super::super::REALTIME, reading(key, 100_000_000)).unwrap())
    }
    #[test]
    fn snapshots_do_not_change_acceptance_or_mapping() {
        let (key, mut observed) = setup();
        let mut control = Clock::new(key, super::super::REALTIME, observed.anchor()).unwrap();
        for sequence in 1..=8 {
            assert_eq!(State::capture(&observed), State::capture(&control));
            let sensor = BOOT + 120_000_000 + (sequence as i64 - 1) * 33_333_333;
            let r = reading(key, (sensor - BOOT + 10_000_000) as u64);
            let before = State::capture(&observed);
            assert_eq!(observed.project(key, sequence, sensor, r), control.project(key, sequence, sensor, r));
            assert!(Failure::capture(before, &observed, key).is_none());
            assert_eq!(State::capture(&observed), State::capture(&control));
        }
    }
    #[test]
    fn observed_future_deltas_remain_rejected_with_complete_state() {
        for future in [15_372_260, 16_161_160] {
            let (key, mut clock) = setup(); let before = State::capture(&clock);
            assert_eq!(clock.project(key, 1, BOOT + 200_000_000 + future, reading(key, 200_000_000)), Err(Error::Age));
            let failure = Failure::capture(before, &clock, key).unwrap();
            assert!(failure.new_project_attempt);assert_eq!(failure.after.last_sequence, 0);
            replay_project(failure);
            println!("ADMISSION_JSON:{}", failure.json());
        }
    }
    #[test]
    fn sensor_gap_precedes_age_and_replay_keeps_sticky_failure() {
        let (key, mut clock) = setup();
        clock.project(key, 1, BOOT + 120_000_000, reading(key, 130_000_000)).unwrap();
        let before = State::capture(&clock);
        assert_eq!(clock.project(key, 2, BOOT + 220_000_000, reading(key, 200_000_000)), Err(Error::Sequence));
        let failure = Failure::capture(before, &clock, key).unwrap();
        assert_eq!(failure.after.last_sequence, 1);assert_eq!(failure.after.last_sensor, BOOT + 120_000_000);
        replay_project(failure);
        let sticky = State::capture(&clock);
        assert_eq!(clock.project(key, 3, BOOT + 230_000_000, reading(key, 240_000_000)), Err(Error::Sequence));
        assert_eq!(State::capture(&clock), sticky);
    }
    #[test]
    fn read_failure_does_not_relabel_the_previous_accepted_attempt() {
        let (key, mut clock) = setup();
        clock.project(key, 1, BOOT + 120_000_000, reading(key, 130_000_000)).unwrap();
        let before = State::capture(&clock);clock.invalidate(Error::Read);
        let failure = Failure::capture(before, &clock, key).unwrap();
        assert!(!failure.new_project_attempt);assert_eq!(failure.after.last_attempt, before.last_attempt);
    }
    #[test]
    fn invalid_relative_reading_is_retained_with_its_sign() {
        let (key, mut clock) = setup(); let before = State::capture(&clock);
        // Use a duration representable by Windows' host Instant as well.
        let r = Reading { before: key.origin - Duration::from_millis(1), boot_ns: BOOT - 1_000_000, after: key.origin };
        assert_eq!(clock.project(key, 1, BOOT - 1_000_000, r), Err(Error::Observation));
        let failure = Failure::capture(before, &clock, key).unwrap();
        assert_eq!(failure.after.last_attempt.unwrap()[2], -1_000_000);replay_project(failure);
    }
    #[test]
    fn snapshot_json_has_a_fixed_small_budget() {
        let (key, mut clock) = setup();let before = State::capture(&clock);clock.invalidate(Error::Read);
        let mut failure = Failure::capture(before, &clock, key).unwrap();
        for state in [&mut failure.before, &mut failure.after] {
            state.key = [i128::MIN;5];state.anchor = [i128::MIN;3];state.last_reading = [i128::MIN;3];
            state.anchor_low=i128::MIN;state.anchor_high=i128::MAX;state.fixed_offset=i128::MIN;
            state.overlap_low=i128::MIN;state.overlap_high=i128::MAX;state.last_sequence=u64::MAX;
            state.last_sensor=i64::MIN;state.last_us=Some(u64::MAX);state.max_gap=i128::MAX;
            state.last_attempt=Some([i128::MIN;5]);
        }
        failure.provided_key=[i128::MIN;5];let json=failure.json();assert!(json.len()<=4096);
        println!("ADMISSION_BOUND_JSON:{json}");
    }
}
