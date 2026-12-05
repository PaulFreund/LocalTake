//! Room-bound, immutable scheduling evidence for an owned native recorder.
//! A plan is only issued from the current measured clock. Media timestamps use
//! the same monotonic origin, including after a signaling socket replacement.
use crate::{ClockMapping, SessionClock};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    time::Instant,
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderTake {
    pub id: Uuid,
    pub created_at: String,
    pub command_id: Uuid,
    pub phase: String,
    pub participants: Vec<Uuid>,
    pub ready: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub excluded: BTreeMap<Uuid, String>,
    pub start_at: Option<f64>,
    pub stop_at: Option<f64>,
    /// Markers set during this take (Paul 04.12.); older coordinators omit it.
    #[serde(default)]
    pub markers: Vec<TakeMarker>,
}

/// One marker of a take: kind A/B/C, optional name, seconds after the take's
/// start on the room clock, and the participant who set it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeMarker {
    pub id: Uuid,
    pub kind: String,
    #[serde(default)]
    pub name: String,
    pub seconds: f64,
    pub by: Uuid,
}
impl TakeMarker {
    fn valid(&self) -> bool {
        !self.id.is_nil()
            && matches!(self.kind.as_str(), "A" | "B" | "C")
            && self.name.chars().count() <= 40
            && !self.name.chars().any(char::is_control)
            && self.seconds.is_finite()
            && (0.0..=86_400.0 * 7.0).contains(&self.seconds)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderError {
    Take,
    Clock,
    Stale,
    Timing,
}
impl std::fmt::Display for RecorderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Take => "Aufnahmeauftrag passt nicht zum vorbereiteten Raum und Teilnehmer.",
            Self::Clock => "Keine verwendbare Messung der aktuellen Raumzeit.",
            Self::Stale => "Vorbereitung oder Zeitbasis ist nicht mehr aktuell.",
            Self::Timing => "Aufnahmezeitpunkt ist ungültig oder Start zu spät eingetroffen.",
        })
    }
}
impl std::error::Error for RecorderError {}
type Result<T> = std::result::Result<T, RecorderError>;

#[derive(Clone, Debug)]
pub struct PreparedTake {
    token: Uuid,
    room_id: Uuid,
    participant_id: Uuid,
    take: RecorderTake,
    origin: Instant,
    clock: ClockMapping,
    prepared_ms: f64,
    resumed: bool,
}
#[derive(Clone, Debug)]
pub struct StartedTake {
    prepared: PreparedTake,
    server_start_ms: f64,
    local_start_ms: f64,
}
#[derive(Clone, Debug)]
pub struct StoppedTake {
    started: StartedTake,
    local_stop_ms: f64,
}

impl RecorderTake {
    pub(crate) fn validate(&self, participant: Uuid, phase: &str) -> Result<()> {
        self.validate_shape()?;
        if self.phase != phase || !self.participants.contains(&participant) {
            return Err(RecorderError::Take);
        }
        Ok(())
    }
    pub(crate) fn validate_shape(&self) -> Result<()> {
        let unique = |ids: &[Uuid]| {
            ids.len() <= 32
                && ids.iter().all(|id| !id.is_nil())
                && ids.iter().collect::<HashSet<_>>().len() == ids.len()
        };
        if self.id.is_nil()
            || self.command_id.is_nil()
            || !matches!(
                self.phase.as_str(),
                "preparing" | "recording" | "stopping" | "done" | "cancelled"
            )
            || self.created_at.is_empty()
            || self.created_at.len() > 80
            || !unique(&self.participants)
            || !unique(&self.ready)
            || self.ready.iter().any(|id| !self.participants.contains(id))
            || self.excluded.len() > 32
            || self.excluded.iter().any(|(id, reason)| {
                id.is_nil()
                    || self.ready.contains(id)
                    || reason.is_empty()
                    || reason.len() > 1200
                    || (self.phase != "preparing"
                        && self.phase != "cancelled"
                        && self.participants.contains(id))
            })
            || self.start_at.is_some_and(|t| !valid_time(t))
            || self.stop_at.is_some_and(|t| !valid_time(t))
            || self.markers.len() > 500
            || !self.markers.iter().all(TakeMarker::valid)
        {
            return Err(RecorderError::Take);
        }
        Ok(())
    }
}
impl SessionClock {
    pub fn prepare_take(
        &self,
        room_id: Uuid,
        participant_id: Uuid,
        take: RecorderTake,
    ) -> Result<PreparedTake> {
        self.prepare_take_at(room_id, participant_id, take, self.now_ms())
    }
    fn prepare_take_at(
        &self,
        room_id: Uuid,
        participant_id: Uuid,
        take: RecorderTake,
        now: f64,
    ) -> Result<PreparedTake> {
        take.validate(participant_id, "preparing")?;
        if room_id.is_nil() || take.start_at.is_some() || take.stop_at.is_some() {
            return Err(RecorderError::Take);
        }
        let clock = self.mapping(now).ok_or(RecorderError::Clock)?;
        Ok(PreparedTake {
            token: Uuid::new_v4(),
            room_id,
            participant_id,
            take,
            origin: self.origin(),
            clock,
            prepared_ms: now,
            resumed: false,
        })
    }

    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn resume_take(
        &self,
        room_id: Uuid,
        participant_id: Uuid,
        take: RecorderTake,
    ) -> Result<PreparedTake> {
        let now = self.now_ms();
        take.validate(participant_id, "recording")?;
        if room_id.is_nil()
            || take.stop_at.is_some()
            || !take.participants.iter().all(|id| take.ready.contains(id))
        {
            return Err(RecorderError::Take);
        }
        let clock = self.mapping(now).ok_or(RecorderError::Clock)?;
        let start = take.start_at.ok_or(RecorderError::Timing)?;
        let server_now = clock.local_ms + clock.offset_ms + (now - clock.local_ms) * clock.drift;
        if !valid_time(server_now) || start > server_now {
            return Err(RecorderError::Timing);
        }
        Ok(PreparedTake {
            token: Uuid::new_v4(),
            room_id,
            participant_id,
            take,
            origin: self.origin(),
            clock,
            prepared_ms: now,
            resumed: true,
        })
    }
}
impl PreparedTake {
    pub fn token(&self) -> Uuid {
        self.token
    }
    pub fn room_id(&self) -> Uuid {
        self.room_id
    }
    pub fn participant_id(&self) -> Uuid {
        self.participant_id
    }
    pub fn recording_id(&self) -> Uuid {
        self.take.id
    }
    pub fn created_at(&self) -> &str {
        &self.take.created_at
    }
    pub fn origin(&self) -> Instant {
        self.origin
    }
    pub fn clock(&self) -> &ClockMapping {
        &self.clock
    }
    pub fn resumed(&self) -> bool {
        self.resumed
    }
    pub fn start(&self, take: &RecorderTake, clock: &SessionClock) -> Result<StartedTake> {
        self.start_at(take, clock, clock.now_ms())
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn current(&self, clock: &SessionClock) -> Result<()> {
        self.current_at(clock, clock.now_ms())
    }
    fn current_at(&self, clock: &SessionClock, now: f64) -> Result<()> {
        let current = clock.mapping(now).ok_or(RecorderError::Clock)?;
        if clock.origin() != self.origin
            || current.epoch != self.clock.epoch
            || now < self.prepared_ms
            || now - self.prepared_ms > 15_000.
        {
            return Err(RecorderError::Stale);
        }
        Ok(())
    }
    fn start_at(&self, take: &RecorderTake, clock: &SessionClock, now: f64) -> Result<StartedTake> {
        take.validate(self.participant_id, "recording")?;
        if take.id != self.take.id
            || take.command_id != self.take.command_id
            || take.created_at != self.take.created_at
            || take
                .participants
                .iter()
                .any(|id| !self.take.participants.contains(id))
            || take.participants.iter().any(|id| !take.ready.contains(id))
            || take.stop_at.is_some()
        {
            return Err(RecorderError::Take);
        }
        self.current_at(clock, now)?;
        let server_start_ms = take.start_at.ok_or(RecorderError::Timing)?;
        if self.resumed {
            if self.take.start_at != take.start_at || !valid_time(now) {
                return Err(RecorderError::Timing);
            }
            // The original start can predate our monotonic origin. The new
            // capture starts only now, on this process's measured mapping.
            return Ok(StartedTake {
                prepared: self.clone(),
                server_start_ms,
                local_start_ms: now,
            });
        }
        let local_start_ms = self.local(server_start_ms)?;
        // The coordinator schedules one second ahead. Never disguise a missed
        // start as a newly captured, complete recording.
        if local_start_ms < now - 250. || local_start_ms > now + 5_000. {
            return Err(RecorderError::Timing);
        }
        Ok(StartedTake {
            prepared: self.clone(),
            server_start_ms,
            local_start_ms,
        })
    }
    fn local(&self, server: f64) -> Result<f64> {
        let m = &self.clock;
        let local = m.local_ms + (server - m.local_ms - m.offset_ms) / m.drift;
        if !valid_time(server) || !valid_time(local) || !(0.999..=1.001).contains(&m.drift) {
            return Err(RecorderError::Timing);
        }
        Ok(local)
    }
}
impl StartedTake {
    pub fn prepared(&self) -> &PreparedTake {
        &self.prepared
    }
    pub fn local_start_ms(&self) -> f64 {
        self.local_start_ms
    }
    pub fn server_start_ms(&self) -> f64 {
        self.server_start_ms
    }
    /// A newly admitted source uses the existing take and clock with a later
    /// start. It never schedules a second group start.
    pub fn start_source_at(&self, at: Instant) -> Result<Self> {
        let local_start_ms = self.source_time(at)?;
        let mapping = &self.prepared.clock;
        let server_start_ms = mapping.local_ms
            + mapping.offset_ms
            + (local_start_ms - mapping.local_ms) * mapping.drift;
        if !valid_time(server_start_ms) {
            return Err(RecorderError::Timing);
        }
        Ok(Self {
            prepared: self.prepared.clone(),
            server_start_ms,
            local_start_ms,
        })
    }
    /// An explicit local source removal has its own cutoff on the take's
    /// monotonic clock. This does not authorize stopping the shared take.
    pub fn stop_source_at(&self, at: Instant) -> Result<StoppedTake> {
        Ok(StoppedTake {
            started: self.clone(),
            local_stop_ms: self.source_time(at)?,
        })
    }
    fn source_time(&self, at: Instant) -> Result<f64> {
        let local_ms = at
            .checked_duration_since(self.prepared.origin)
            .ok_or(RecorderError::Timing)?
            .as_secs_f64()
            * 1000.;
        let local_ms = local_ms.max(self.local_start_ms);
        if !valid_time(local_ms) {
            return Err(RecorderError::Timing);
        }
        Ok(local_ms)
    }
    pub fn stop(
        &self,
        recording_id: Uuid,
        server_stop_ms: f64,
        clock: &SessionClock,
    ) -> Result<StoppedTake> {
        if recording_id != self.prepared.recording_id() {
            return Err(RecorderError::Take);
        }
        // An offline clock may still close a take using its pinned mapping.
        // A replacement coordinator or room origin may never relabel that take.
        if clock.origin() != self.prepared.origin
            || clock.state(clock.now_ms()).epoch.as_deref() != Some(&self.prepared.clock.epoch)
        {
            return Err(RecorderError::Stale);
        }
        let local_stop_ms = self.prepared.local(server_stop_ms)?;
        if local_stop_ms < self.local_start_ms {
            return Err(RecorderError::Timing);
        }
        Ok(StoppedTake {
            started: self.clone(),
            local_stop_ms,
        })
    }
}
impl StoppedTake {
    pub fn started(&self) -> &StartedTake {
        &self.started
    }
    pub fn local_stop_ms(&self) -> f64 {
        self.local_stop_ms
    }
    /// Apply the confirmed group stop to a writer that started later in this
    /// same take. A source admitted after the cutoff has an empty interval.
    pub fn for_source(&self, start: &StartedTake) -> Result<Self> {
        if self.started.prepared.token != start.prepared.token
            || start.local_start_ms < self.started.local_start_ms
        {
            return Err(RecorderError::Take);
        }
        Ok(Self {
            started: start.clone(),
            local_stop_ms: self.local_stop_ms.max(start.local_start_ms),
        })
    }
}
fn valid_time(value: f64) -> bool {
    value.is_finite() && (0.0..=9_007_199_254_740_991.).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (SessionClock, RecorderTake, Uuid) {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [10., 160., 310.] {
            let wire = clock.probe(now).unwrap();
            assert!(clock.accept(wire, now + 202., now + 202., now + 4., "epoch-a"));
        }
        let participant = Uuid::new_v4();
        let take = RecorderTake {
            id: Uuid::new_v4(),
            created_at: "2026-11-03T12:00:00Z".into(),
            command_id: Uuid::new_v4(),
            phase: "preparing".into(),
            participants: vec![participant],
            ready: vec![],
            excluded: Default::default(),
            start_at: None,
            stop_at: None,
            markers: Vec::new(),
        };
        (clock, take, participant)
    }
    #[cfg(feature = "originals")]
    #[test]
    fn clock_observation_requires_the_prepared_origin_anchor_and_current_epoch() {
        let (mut clock, take, participant) = fixture();
        let prepared = clock
            .prepare_take_at(Uuid::new_v4(), participant, take, 320.)
            .unwrap();
        let (_, mut track) = crate::original_tests::fixture();
        track.clock = prepared.clock().original();
        let wire = clock.probe(20000.).unwrap();
        assert!(clock.accept(wire, 20202., 20202., 20004., "epoch-a"));
        let (mapping, observation) = prepared
            .original_clock_observation(&clock, &track, 20010.)
            .unwrap();
        assert_eq!(observation.anchor_clock_id, prepared.clock().id);
        assert_eq!(observation.mapping_id, mapping.id);
        assert_eq!(observation.track_id, track.track_id);
        assert_eq!(observation.epoch_id, track.epoch_id);
        let (other, _, _) = fixture();
        assert!(
            prepared
                .original_clock_observation(&other, &track, 320.)
                .is_none()
        );
        assert!(
            prepared
                .original_clock_observation(&clock, &track, 40000.)
                .is_none()
        );
        let mut wrong = track.clone();
        wrong.clock.id = Uuid::new_v4();
        assert!(
            prepared
                .original_clock_observation(&clock, &wrong, 20010.)
                .is_none()
        );
        clock.welcome("epoch-b");
        for now in [21000., 21100., 21200.] {
            let wire = clock.probe(now).unwrap();
            assert!(clock.accept(wire, now + 202., now + 202., now + 4., "epoch-b"));
        }
        assert!(
            prepared
                .original_clock_observation(&clock, &track, 21210.)
                .is_none()
        );
    }
    #[test]
    fn pinned_mapping_and_origin_survive_new_measurements_without_retiming_media() {
        let (mut clock, mut take, participant) = fixture();
        let prepared = clock
            .prepare_take_at(Uuid::new_v4(), participant, take.clone(), 320.)
            .unwrap();
        let wire = clock.probe(400.).unwrap();
        clock.accept(wire, 602.5, 602.5, 404., "epoch-a");
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(1500.);
        let started = prepared.start_at(&take, &clock, 410.).unwrap();
        assert_eq!(started.local_start_ms(), 1300.);
        assert_eq!(started.prepared().origin(), clock.origin());
        clock.disconnected();
        let stopped = started.stop(take.id, 3500., &clock).unwrap();
        assert_eq!(stopped.local_stop_ms(), 3300.);
        assert_eq!(stopped.started().prepared().token(), prepared.token());
    }
    #[test]
    fn wrong_take_participant_command_origin_and_epoch_never_reuse_a_preparation() {
        let (mut clock, mut take, participant) = fixture();
        assert!(
            clock
                .prepare_take_at(Uuid::new_v4(), Uuid::new_v4(), take.clone(), 320.)
                .is_err()
        );
        let prepared = clock
            .prepare_take_at(Uuid::new_v4(), participant, take.clone(), 320.)
            .unwrap();
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(1500.);
        let mut wrong = take.clone();
        wrong.command_id = Uuid::new_v4();
        assert!(prepared.start_at(&wrong, &clock, 410.).is_err());
        let started = prepared.start_at(&take, &clock, 410.).unwrap();
        let (other, _, _) = fixture();
        assert!(prepared.start_at(&take, &other, 410.).is_err());
        assert!(started.stop(Uuid::new_v4(), 3500., &clock).is_err());
        assert!(started.stop(take.id, f64::NAN, &clock).is_err());
        assert!(started.stop(take.id, 1400., &clock).is_err());
        clock.welcome("epoch-b");
        assert!(started.stop(take.id, 3500., &clock).is_err());
        assert!(prepared.start_at(&take, &clock, 410.).is_err());
    }
    #[test]
    fn unmeasured_stale_duplicate_and_missed_start_are_rejected() {
        let (clock, mut take, participant) = fixture();
        assert!(
            SessionClock::new()
                .prepare_take(Uuid::new_v4(), participant, take.clone())
                .is_err()
        );
        assert!(
            clock
                .prepare_take_at(Uuid::new_v4(), participant, take.clone(), 20000.)
                .is_err()
        );
        take.participants.push(participant);
        assert!(
            clock
                .prepare_take_at(Uuid::new_v4(), participant, take.clone(), 320.)
                .is_err()
        );
        take.participants.pop();
        let prepared = clock
            .prepare_take_at(Uuid::new_v4(), participant, take.clone(), 320.)
            .unwrap();
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(500.);
        assert!(prepared.start_at(&take, &clock, 1000.).is_err());
        take.start_at = Some(100000.);
        assert!(prepared.start_at(&take, &clock, 1000.).is_err());
    }
    #[test]
    fn all_selected_participants_must_confirm_and_a_new_echo_cannot_extend_preparation() {
        let (mut clock, mut take, participant) = fixture();
        let other = Uuid::new_v4();
        take.participants.push(other);
        let prepared = clock
            .prepare_take_at(Uuid::new_v4(), participant, take.clone(), 320.)
            .unwrap();
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(1500.);
        assert_eq!(
            prepared.start_at(&take, &clock, 410.).unwrap_err(),
            RecorderError::Take
        );
        take.ready.push(other);
        assert!(prepared.start_at(&take, &clock, 410.).is_ok());
        take.ready.pop();
        take.participants.pop();
        take.excluded.insert(other, "Kamera nicht bereit".into());
        assert!(prepared.start_at(&take, &clock, 410.).is_ok());
        let unexpected = Uuid::new_v4();
        take.participants.push(unexpected);
        take.ready.push(unexpected);
        assert_eq!(
            prepared.start_at(&take, &clock, 410.).unwrap_err(),
            RecorderError::Take
        );
        take.participants.pop();
        take.ready.pop();
        let wire = clock.probe(17000.).unwrap();
        clock.accept(wire, 17202., 17202., 17004., "epoch-a");
        take.start_at = Some(18200.);
        assert!(clock.mapping(17010.).is_some());
        assert_eq!(
            prepared.start_at(&take, &clock, 17010.).unwrap_err(),
            RecorderError::Stale
        );
    }
}
