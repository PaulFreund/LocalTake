//! Derived segment estimates in separate stored coordinator epochs. These do
//! not prove measurement freshness, input latency or an aligned edit.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const BUDGET: u64 = output::METADATA / 2;
const MAX_TIME: f64 = crate::original_format::JS_INTEGER as f64;
const RADIUS: f64 = 15_000.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockEvidencePolicy {
    pub min_samples: u64,
    pub max_uncertainty_ms: f64,
    pub min_drift: f64,
    pub max_drift: f64,
    pub projection_radius_ms: f64,
    pub sample_freshness_verified: bool,
    pub input_latency_calibrated: bool,
    pub drift_correction_applied: bool,
    pub formula: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LocalInterval {
    pub start_ms: f64,
    pub end_ms: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockEstimate {
    pub epoch: String,
    pub start_ms: f64,
    pub end_ms: f64,
    pub reference_local_ms: f64,
    pub drift: f64,
    pub uncertainty_ms: f64,
    pub samples: u64,
    pub projection_distance_ms: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClockEvidenceIssue {
    InvalidLocalRange,
    MissingOrInvalidClock,
    ClockConflict,
    UnknownEpoch,
    InsufficientSamples,
    UncertainClock,
    UnsupportedDrift,
    OutsideProjectionWindow,
    InvalidProjection,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SegmentClockEvidence {
    pub participant_id: Uuid,
    pub track_id: Uuid,
    pub epoch_id: Uuid,
    pub sequence: u32,
    pub clock_mapping_id: Uuid,
    pub media_start_us: u64,
    pub media_duration_us: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<LocalInterval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<ClockEstimate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<ClockObservationRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<ClockEvidenceIssue>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockObservationRef {
    pub clock_mapping_id: Uuid,
    pub metadata_path: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClockDomain {
    pub epoch: String,
    pub participants: Vec<Uuid>,
    pub segments: usize,
    pub start_ms: f64,
    pub end_ms: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionClockEvidence {
    pub format_version: u8,
    pub policy: ClockEvidencePolicy,
    pub mapped_segments: usize,
    pub unmapped_segments: usize,
    pub all_segments_mapped: bool,
    pub single_domain: bool,
    pub domains: Vec<ClockDomain>,
    pub segments: Vec<SegmentClockEvidence>,
}
fn interval(track: &Track, segment: &Segment) -> Option<LocalInterval> {
    let start_ms = track.local_start_ms + segment.media_start_us as f64 / 1000.;
    let end_ms = start_ms + segment.media_duration_us as f64 / 1000.;
    ((0. ..=MAX_TIME).contains(&start_ms) && end_ms > start_ms && end_ms <= MAX_TIME)
        .then_some(LocalInterval { start_ms, end_ms })
}
fn estimate(
    local: &LocalInterval,
    clock: Option<&Clock>,
    expected: &Clock,
) -> std::result::Result<ClockEstimate, ClockEvidenceIssue> {
    use ClockEvidenceIssue::*;
    let clock = clock
        .filter(|c| c.validate().is_ok())
        .ok_or(MissingOrInvalidClock)?;
    if clock != expected {
        return Err(ClockConflict);
    }
    if clock.epoch.trim().is_empty()
        || clock.epoch == "offline"
        || clock.epoch.chars().any(char::is_control)
    {
        return Err(UnknownEpoch);
    }
    if clock.samples < 3 {
        return Err(InsufficientSamples);
    }
    if clock.uncertainty_ms > 50. {
        return Err(UncertainClock);
    }
    if !(0.999..=1.001).contains(&clock.drift) {
        return Err(UnsupportedDrift);
    }
    let distance = (local.start_ms - clock.local_ms)
        .abs()
        .max((local.end_ms - clock.local_ms).abs());
    if !(0. ..=MAX_TIME).contains(&clock.local_ms) || distance > RADIUS {
        return Err(OutsideProjectionWindow);
    }
    let project = |value| clock.local_ms + clock.offset_ms + (value - clock.local_ms) * clock.drift;
    let start_ms = project(local.start_ms);
    let end_ms = project(local.end_ms);
    if !(0. ..=MAX_TIME).contains(&start_ms)
        || !(0. ..=MAX_TIME).contains(&end_ms)
        || end_ms <= start_ms
    {
        return Err(InvalidProjection);
    }
    Ok(ClockEstimate {
        epoch: clock.epoch.clone(),
        start_ms,
        end_ms,
        reference_local_ms: clock.local_ms,
        drift: clock.drift,
        uncertainty_ms: clock.uncertainty_ms,
        samples: clock.samples,
        projection_distance_ms: distance,
    })
}
struct BoundObservation<'a> {
    clock: &'a Clock,
    path: &'a str,
}
fn observations<'a>(
    report: &Report,
    metadata: &'a [MetadataCopy],
    clocks: &BTreeMap<Uuid, &'a Clock>,
    tracks: &BTreeMap<(Uuid, Uuid), &Track>,
    cancel: &AtomicBool,
) -> Result<BTreeMap<(Uuid, Uuid), Vec<BoundObservation<'a>>>> {
    let mut bound = BTreeMap::<_, Vec<_>>::new();
    for m in metadata {
        output::check(cancel)?;
        let Some(StructuredMetadata::Event(value)) = &m.parsed else {
            continue;
        };
        if !m.valid
            || !m
                .path
                .strip_prefix("events/")
                .and_then(|s| s.strip_suffix(".json"))
                .is_some_and(|s| Uuid::parse_str(s).is_ok())
        {
            continue;
        }
        let Ok(observation) = serde_json::from_value::<ClockObservation>(value.clone()) else {
            continue;
        };
        let key = (observation.track_id, observation.epoch_id);
        let Some(track) = tracks.get(&key) else {
            continue;
        };
        let Some(clock) = clocks.get(&observation.mapping_id) else {
            continue;
        };
        if observation.matches(&report.recording, track, clock) {
            bound.entry(key).or_default().push(BoundObservation {
                clock,
                path: &m.path,
            });
        }
    }
    for values in bound.values_mut() {
        values.sort_by(|a, b| {
            a.clock
                .local_ms
                .total_cmp(&b.clock.local_ms)
                .then(a.clock.id.cmp(&b.clock.id))
                .then(a.path.cmp(b.path))
        });
        values.dedup_by(|a, b| a.clock.id == b.clock.id);
    }
    Ok(bound)
}
fn nearby(
    local: &LocalInterval,
    values: &[BoundObservation<'_>],
) -> Option<(ClockEstimate, ClockObservationRef)> {
    // Distance to both interval ends is minimized by the nearest midpoint.
    // Two binary-search neighbours avoid scanning every observation per segment.
    let midpoint = local.start_ms + (local.end_ms - local.start_ms) / 2.;
    let at = values.partition_point(|v| v.clock.local_ms < midpoint);
    [at.checked_sub(1), (at < values.len()).then_some(at)]
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let o = &values[i];
            estimate(local, Some(o.clock), o.clock).ok().map(|e| {
                (
                    e,
                    ClockObservationRef {
                        clock_mapping_id: o.clock.id,
                        metadata_path: o.path.into(),
                    },
                )
            })
        })
        .min_by(|a, b| {
            a.0.projection_distance_ms
                .total_cmp(&b.0.projection_distance_ms)
                .then(a.1.clock_mapping_id.cmp(&b.1.clock_mapping_id))
        })
}
pub(super) fn plan<'a>(
    sources: impl IntoIterator<Item = (&'a Report, &'a [MetadataCopy])>,
    cancel: &AtomicBool,
) -> Result<SessionClockEvidence> {
    let mut segments = Vec::new();
    let mut budget = 1024u64;
    let mut domains = BTreeMap::<String, (BTreeSet<Uuid>, usize, f64, f64)>::new();
    for (report, metadata) in sources {
        output::check(cancel)?;
        let clocks: BTreeMap<_, _> = metadata
            .iter()
            .filter_map(|m| match &m.parsed {
                Some(StructuredMetadata::Clock(c))
                    if m.valid && m.path == format!("clocks/{}.json", c.id) =>
                {
                    Some((c.id, c))
                }
                _ => None,
            })
            .collect();
        let tracks: BTreeMap<_, _> = report
            .tracks
            .iter()
            .map(|t| ((t.track_id, t.epoch_id), t))
            .collect();
        let bound = observations(report, metadata, &clocks, &tracks, cancel)?;
        for s in &report.segments {
            output::check(cancel)?;
            let t = tracks
                .get(&(s.track_id, s.epoch_id))
                .ok_or(Error::Invalid)?;
            let local = interval(t, s);
            let mut projection = local
                .as_ref()
                .ok_or(ClockEvidenceIssue::InvalidLocalRange)
                .and_then(|local| {
                    estimate(local, clocks.get(&s.clock_mapping_id).copied(), &t.clock)
                });
            let mut observation = None;
            if matches!(projection, Err(ClockEvidenceIssue::OutsideProjectionWindow))
                && let Some((e, witness)) = local.as_ref().and_then(|local| {
                    bound
                        .get(&(s.track_id, s.epoch_id))
                        .and_then(|values| nearby(local, values))
                })
            {
                projection = Ok(e);
                observation = Some(witness);
            }
            let (estimate, issue) = match projection {
                Ok(e) => (Some(e), None),
                Err(e) => (None, Some(e)),
            };
            let entry = SegmentClockEvidence {
                participant_id: report.recording.participant_id,
                track_id: s.track_id,
                epoch_id: s.epoch_id,
                sequence: s.sequence,
                clock_mapping_id: s.clock_mapping_id,
                media_start_us: s.media_start_us,
                media_duration_us: s.media_duration_us,
                local,
                estimate,
                observation,
                issue,
            };
            budget = budget
                .checked_add(output::encode(&entry, std::io::sink())?.0 + 1)
                .ok_or(Error::Limit)?;
            if budget > BUDGET || segments.len() >= 100_000 {
                return Err(Error::Limit);
            }
            if let Some(e) = &entry.estimate {
                let d = domains
                    .entry(e.epoch.clone())
                    .or_insert_with(|| (BTreeSet::new(), 0, e.start_ms, e.end_ms));
                d.0.insert(entry.participant_id);
                d.1 += 1;
                d.2 = d.2.min(e.start_ms);
                d.3 = d.3.max(e.end_ms);
            }
            segments.push(entry);
        }
    }
    segments.sort_by_key(|s| (s.participant_id, s.track_id, s.epoch_id, s.sequence));
    let domains: Vec<_> = domains
        .into_iter()
        .map(
            |(epoch, (participants, segments, start_ms, end_ms))| ClockDomain {
                epoch,
                participants: participants.into_iter().collect(),
                segments,
                start_ms,
                end_ms,
            },
        )
        .collect();
    let mapped_segments = segments.iter().filter(|s| s.estimate.is_some()).count();
    let all_segments_mapped = !segments.is_empty() && mapped_segments == segments.len();
    let format_version = if segments.iter().any(|s| s.observation.is_some()) {
        2
    } else {
        1
    };
    let result = SessionClockEvidence { format_version,
        policy:ClockEvidencePolicy { min_samples:3,max_uncertainty_ms:50.,min_drift:0.999,max_drift:1.001,
            projection_radius_ms:RADIUS,sample_freshness_verified:false,input_latency_calibrated:false,drift_correction_applied:false,
            formula:"local = track.localStartMs + mediaUs/1000; epoch = clock.localMs + clock.offsetMs + (local-clock.localMs)*clock.drift; separate exact stored epochs, no bridge".into() },
        mapped_segments,unmapped_segments:segments.len()-mapped_segments,all_segments_mapped,
        single_domain:all_segments_mapped && domains.len()==1,domains,segments };
    output::check(cancel)?;
    if output::encode(&result, std::io::sink())?.0 > BUDGET {
        return Err(Error::Limit);
    }
    output::check(cancel)?;
    Ok(result)
}
