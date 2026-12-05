//! Explicit association of a measured mapping with an immutable track origin.
use crate::originals::{
    Archive, Clock, OriginalError as Error, Recording, Track, immutable_json, read_json,
};
use crate::{PreparedTake, SessionClock};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An in-process measured snapshot, sealed to this exact prepared recorder.
/// Unlike persisted Clock JSON, this cannot be deserialized or constructed by
/// another room/recorder. A file worker binds it to its own immutable tracks.
#[derive(Clone, Debug)]
pub struct MeasuredClock {
    plan: PreparedTake,
    mapping: Clock,
    local_ms: f64,
}
impl MeasuredClock {
    pub fn local_ms(&self) -> f64 {
        self.local_ms
    }
    pub fn matches_plan(&self, plan: &PreparedTake) -> bool {
        self.plan.token() == plan.token()
            && self.plan.origin() == plan.origin()
            && self.plan.room_id() == plan.room_id()
            && self.plan.recording_id() == plan.recording_id()
            && self.plan.participant_id() == plan.participant_id()
            && self.plan.clock().original() == plan.clock().original()
    }
    pub fn for_track(
        &self,
        plan: &PreparedTake,
        track: &Track,
    ) -> Option<(Clock, ClockObservation)> {
        if !self.matches_plan(plan) || track.clock != plan.clock().original() {
            return None;
        }
        Some((
            self.mapping.clone(),
            ClockObservation {
                kind: "clock-observation".into(),
                format_version: 1,
                local_ms: self.local_ms,
                recording_id: plan.recording_id(),
                participant_id: plan.participant_id(),
                track_id: track.track_id,
                epoch_id: track.epoch_id,
                anchor_clock_id: track.clock.id,
                mapping_id: self.mapping.id,
            },
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockObservation {
    #[serde(rename = "type")]
    pub kind: String,
    pub format_version: u8,
    pub local_ms: f64,
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub track_id: Uuid,
    pub epoch_id: Uuid,
    pub anchor_clock_id: Uuid,
    pub mapping_id: Uuid,
}
impl ClockObservation {
    pub(crate) fn matches(&self, r: &Recording, t: &Track, c: &Clock) -> bool {
        self.kind == "clock-observation"
            && self.format_version == 1
            && ![
                self.recording_id,
                self.participant_id,
                self.track_id,
                self.epoch_id,
                self.anchor_clock_id,
                self.mapping_id,
            ]
            .iter()
            .any(Uuid::is_nil)
            && self.recording_id == r.recording_id
            && self.participant_id == r.participant_id
            && self.track_id == t.track_id
            && self.epoch_id == t.epoch_id
            && self.anchor_clock_id == t.clock.id
            && self.mapping_id == c.id
            && c.validate().is_ok()
            && c.epoch == t.clock.epoch
            && !c.epoch.trim().is_empty()
            && c.epoch != "offline"
            && !c.epoch.chars().any(char::is_control)
            && c.samples >= 3
            && c.uncertainty_ms <= 50.
            && (0.999..=1.001).contains(&c.drift)
            && (0. ..=crate::original_format::JS_INTEGER as f64).contains(&self.local_ms)
            && c.local_ms >= t.clock.local_ms
            && c.local_ms >= 0.
            && (0. ..=15_000.).contains(&(self.local_ms - c.local_ms))
    }
}
impl PreparedTake {
    pub fn measured_clock(&self, clock: &SessionClock, now: f64) -> Option<MeasuredClock> {
        if self.origin() != clock.origin() {
            return None;
        }
        let mapping = clock.mapping(now)?.original();
        if mapping.epoch != self.clock().epoch
            || mapping.local_ms < self.clock().local_ms
            || mapping.local_ms < 0.
            || !(0. ..=crate::original_format::JS_INTEGER as f64).contains(&now)
            || !(0. ..=15_000.).contains(&(now - mapping.local_ms))
        {
            return None;
        }
        Some(MeasuredClock {
            plan: self.clone(),
            mapping,
            local_ms: now,
        })
    }
    /// `now` uses this room clock's monotonic origin. Restored metadata alone
    /// cannot construct a PreparedTake or authorize another process's origin.
    pub fn original_clock_observation(
        &self,
        clock: &SessionClock,
        track: &Track,
        now: f64,
    ) -> Option<(Clock, ClockObservation)> {
        self.measured_clock(clock, now)?.for_track(self, track)
    }
}
impl Archive {
    /// Call from an owned recorder worker, outside the signaling loop. The
    /// clock is durable before the binding; an orphan clock grants no mapping.
    pub fn observe_clock(
        &self,
        recording: &Recording,
        track: &Track,
        mapping: &Clock,
        observation: &ClockObservation,
    ) -> Result<(), Error> {
        track.validate(recording)?;
        if !observation.matches(recording, track, mapping) {
            return Err(Error::Invalid);
        }
        let _lease =
            self.recording_lease(recording.recording_id, recording.participant_id, false)?;
        let base = self.participant(recording.recording_id, recording.participant_id, false)?;
        if read_json::<Recording>(&base.join("recording.json"))? != *recording {
            return Err(Error::Conflict);
        }
        Self::require_writable_track(&base, recording, track.track_id)?;
        let epoch = base
            .join("tracks")
            .join(track.track_id.to_string())
            .join(track.epoch_id.to_string());
        crate::originals::ordinary(&epoch, true)?;
        let stored: Track = read_json(&epoch.join("epoch.json"))?;
        if stored.track_id != track.track_id
            || stored.epoch_id != track.epoch_id
            || stored.clock != track.clock
        {
            return Err(Error::Conflict);
        }
        let clocks = self.directory(
            &[
                "local".into(),
                recording.recording_id.to_string(),
                recording.participant_id.to_string(),
                "clocks".into(),
            ],
            false,
        )?;
        if read_json::<Clock>(&clocks.join(format!("{}.json", track.clock.id)))? != track.clock {
            return Err(Error::Conflict);
        }
        immutable_json(&clocks, &format!("{}.json", mapping.id), mapping)?;
        let events = self.directory(
            &[
                "local".into(),
                recording.recording_id.to_string(),
                recording.participant_id.to_string(),
                "events".into(),
            ],
            true,
        )?;
        immutable_json(&events, &format!("{}.json", Uuid::new_v4()), observation)
    }
}
