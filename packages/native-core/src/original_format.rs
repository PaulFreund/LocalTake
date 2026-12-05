use crate::originals::{MAX_RECORDING_TRACKS, MAX_SEGMENT_BYTES, OriginalError as Error, Result};
use crate::text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub(crate) const JS_INTEGER: u64 = 9_007_199_254_740_991;
pub(crate) const MAX_DURATION_US: u64 = 4_000_000;
pub(crate) fn valid_time(value: &str) -> bool {
    value.len() <= 80 && value.ends_with('Z') && chrono::DateTime::parse_from_rfc3339(value).is_ok()
}
pub(crate) fn bounded(value: &str, max: usize) -> bool {
    value.encode_utf16().count() <= max
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackWindow {
    pub track_id: Uuid,
    pub start_ms: f64,
    pub stop_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recording {
    pub format_version: u8,
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub participant_name: String,
    pub created_at: String,
    pub app_version: String,
    pub track_ids: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track_windows: Vec<TrackWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
}
impl Recording {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.format_version != 1
            || text(&self.participant_name, 60, false).as_ref().ok() != Some(&self.participant_name)
            || !valid_time(&self.created_at)
            || !bounded(&self.app_version, 40)
            || !(1..=MAX_RECORDING_TRACKS).contains(&self.track_ids.len())
            || self.track_ids.iter().collect::<HashSet<_>>().len() != self.track_ids.len()
            || self.track_windows.len() > self.track_ids.len()
            || self
                .track_windows
                .iter()
                .map(|t| t.track_id)
                .collect::<HashSet<_>>()
                .len()
                != self.track_windows.len()
            || self.track_windows.iter().any(|t| {
                !self.track_ids.contains(&t.track_id)
                    || !t.start_ms.is_finite()
                    || !t.stop_ms.is_finite()
                    || t.start_ms.abs() > JS_INTEGER as f64
                    || t.stop_ms.abs() > JS_INTEGER as f64
                    || t.stop_ms < t.start_ms
            })
            || self.session_name.as_ref().is_some_and(|s| !bounded(s, 80))
            || self
                .session_started_at
                .as_ref()
                .is_some_and(|s| !valid_time(s))
            || self
                .purpose
                .as_deref()
                .is_some_and(|s| !matches!(s, "recording" | "check"))
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Clock {
    pub id: Uuid,
    pub epoch: String,
    pub local_ms: f64,
    pub offset_ms: f64,
    pub drift: f64,
    pub uncertainty_ms: f64,
    pub samples: u64,
}
impl Clock {
    pub(crate) fn validate(&self) -> Result<()> {
        if !bounded(&self.epoch, 100)
            || ![
                self.local_ms,
                self.offset_ms,
                self.drift,
                self.uncertainty_ms,
            ]
            .iter()
            .all(|n| n.is_finite())
            || self.uncertainty_ms < 0.0
            || self.samples > JS_INTEGER
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Audio,
    Video,
    Screen,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Codec {
    #[serde(rename = "avc")]
    Avc,
    #[serde(rename = "pcm-f32")]
    PcmF32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TrackHeader {
    pub format_version: u8,
    pub track_id: Uuid,
    pub label: String,
    pub kind: Kind,
}
impl TrackHeader {
    pub(crate) fn validate(&self, id: Uuid) -> Result<()> {
        if self.format_version != 1 || self.track_id != id || !bounded(&self.label, 120) {
            Err(Error::Invalid)
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Track {
    pub format_version: u8,
    pub track_id: Uuid,
    pub epoch_id: Uuid,
    pub label: String,
    pub kind: Kind,
    pub codec: Codec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u16>,
    pub local_start_ms: f64,
    pub clock: Clock,
    pub settings: BTreeMap<String, serde_json::Value>,
}
impl Track {
    pub(crate) fn validate(&self, recording: &Recording) -> Result<()> {
        recording.validate()?;
        self.clock.validate()?;
        if self.format_version != 1
            || !recording.track_ids.contains(&self.track_id)
            || !bounded(&self.label, 120)
            || !self.local_start_ms.is_finite()
            || self.settings.len() > 64
            || self.settings.iter().any(|(key, value)| {
                !bounded(key, 100)
                    || match value {
                        serde_json::Value::String(s) => !bounded(s, 2048),
                        serde_json::Value::Bool(_) => false,
                        serde_json::Value::Number(n) => n.as_f64().is_none_or(|n| !n.is_finite()),
                        _ => true,
                    }
            })
        {
            return Err(Error::Invalid);
        }
        let valid = match self.kind {
            Kind::Audio => {
                self.codec == Codec::PcmF32
                    && self.sample_rate.is_some_and(|n| (1..=384_000).contains(&n))
                    && self.channels.is_some_and(|n| (1..=32).contains(&n))
                    && self.width.is_none()
                    && self.height.is_none()
            }
            Kind::Video | Kind::Screen => {
                self.codec == Codec::Avc
                    && self.width.is_some_and(|n| (1..=16_384).contains(&n))
                    && self.height.is_some_and(|n| (1..=16_384).contains(&n))
                    && self.sample_rate.is_none()
                    && self.channels.is_none()
            }
        };
        if !valid
            || self
                .frame_rate
                .is_some_and(|n| !n.is_finite() || n <= 0.0 || n > 240.0)
            || self
                .bitrate
                .is_some_and(|n| !n.is_finite() || n <= 0.0 || n > 1e9)
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Segment {
    pub format_version: u8,
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub track_id: Uuid,
    pub epoch_id: Uuid,
    pub sequence: u32,
    pub file_name: String,
    pub byte_length: u64,
    pub sha256: String,
    pub media_start_us: u64,
    pub media_duration_us: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_start: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_frame_is_key: Option<bool>,
    pub clock_mapping_id: Uuid,
}
impl Segment {
    pub(crate) fn name(sequence: u32, start: u64, kind: Kind) -> String {
        format!(
            "{sequence:06}_{start:010}us.{}",
            if kind == Kind::Audio { "wav" } else { "mp4" }
        )
    }
    pub(crate) fn receipt_name(&self) -> String {
        format!(
            "{}.segment.json",
            self.file_name.rsplit_once('.').unwrap().0
        )
    }
    pub(crate) fn validate(&self, recording: &Recording, track: &Track) -> Result<()> {
        track.validate(recording)?;
        // The Web writer pads microseconds to twelve digits; the initial
        // native writer used ten. Bind either spelling to the exact values.
        let web_name = format!(
            "{:06}_{:012}us.{}",
            self.sequence,
            self.media_start_us,
            if track.kind == Kind::Audio {
                "wav"
            } else {
                "mp4"
            }
        );
        if self.format_version != 1
            || self.recording_id != recording.recording_id
            || self.participant_id != recording.participant_id
            || self.track_id != track.track_id
            || self.epoch_id != track.epoch_id
            || self.clock_mapping_id != track.clock.id
            || self.sequence > 10_000_000
            || (self.file_name != Self::name(self.sequence, self.media_start_us, track.kind) && self.file_name != web_name)
            || !(1..=MAX_SEGMENT_BYTES).contains(&self.byte_length)
            || self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            || self.media_start_us > JS_INTEGER
            // Writer resource caps are not a reader format restriction.
            || !(1..=JS_INTEGER).contains(&self.media_duration_us)
            || self
                .media_start_us
                .checked_add(self.media_duration_us)
                .is_none_or(|n| n > JS_INTEGER)
        {
            return Err(Error::Invalid);
        }
        match track.kind {
            Kind::Audio => {
                let (Some(start), Some(count)) = (self.sample_start, self.sample_count) else {
                    return Err(Error::Invalid);
                };
                if start > JS_INTEGER
                    || count == 0
                    || start.checked_add(count).is_none_or(|n| n > JS_INTEGER)
                    || self.media_start_us != sample_us(start, track.sample_rate.unwrap())?
                    || self.media_duration_us != sample_us(count, track.sample_rate.unwrap())?
                    || self.frame_count.is_some()
                    || self.first_frame_is_key.is_some()
                {
                    return Err(Error::Invalid);
                }
            }
            _ => {
                if self.sample_start.is_some()
                    || self.sample_count.is_some()
                    || self.frame_count.is_none_or(|n| n == 0)
                    || self.first_frame_is_key != Some(true)
                {
                    return Err(Error::Invalid);
                }
            }
        }
        Ok(())
    }
}
pub(crate) fn sample_us(samples: u64, rate: u32) -> Result<u64> {
    if samples > JS_INTEGER || rate == 0 {
        return Err(Error::Invalid);
    }
    u64::try_from((u128::from(samples) * 1_000_000 + u128::from(rate) / 2) / u128::from(rate))
        .map_err(|_| Error::Limit)
}
