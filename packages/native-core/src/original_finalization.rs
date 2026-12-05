use crate::{
    original_format::{JS_INTEGER, bounded, valid_time},
    originals::{
        Archive, Kind, OriginalError as Error, Recording, Report, Result, TrackWindow,
        immutable_json, io, read_json, sync_directory,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    path::Path,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceState {
    Recording,
    Finalizing,
    Saved,
    Failed,
    Partial,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceStatus {
    pub track_id: Uuid,
    pub label: String,
    pub kind: Kind,
    pub state: SourceState,
    pub saved_seconds: f64,
    pub captured_seconds: f64,
    pub bytes: u64,
    pub segments: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptureWindow {
    pub start_ms: f64,
    pub stop_ms: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Completion {
    pub format_version: u8,
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub finished_at: String,
    pub sources: Vec<SourceStatus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<CaptureWindow>,
}
/// Schema-checked local evidence, not a verified common clock, capture latency
/// calibration, delivery receipt or original retirement permission.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "data",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub enum StructuredMetadata {
    Clock(crate::originals::Clock),
    // Preserve every event extension accepted by the existing Web passthrough
    // schema. A file contains one event object, never a newly accepted batch.
    Event(serde_json::Value),
    Completion(Completion),
}
impl Completion {
    pub(crate) fn validate(&self, recording: &Recording) -> Result<()> {
        recording.validate()?;
        if self.format_version != 1
            || self.recording_id != recording.recording_id
            || self.participant_id != recording.participant_id
            || !valid_time(&self.finished_at)
            || self.sources.len() > 16
            || self.issues.len() > 1000
            || self.issues.iter().any(|s| !bounded(s, 500))
            || self
                .sources
                .iter()
                .map(|s| s.track_id)
                .collect::<HashSet<_>>()
                .len()
                != self.sources.len()
            || self.sources.iter().any(|s| {
                !recording.track_ids.contains(&s.track_id)
                    || !bounded(&s.label, 120)
                    || !s.saved_seconds.is_finite()
                    || s.saved_seconds < 0.0
                    || !s.captured_seconds.is_finite()
                    || s.captured_seconds < 0.0
                    || s.bytes > JS_INTEGER
                    || s.segments > 100_000
                    || s.error.as_ref().is_some_and(|s| !bounded(s, 300))
                    || s.warning.as_ref().is_some_and(|s| !bounded(s, 300))
            })
            || (self.timing.is_none() && !recording.track_windows.is_empty())
            || self.timing.is_some_and(|t| {
                !t.start_ms.is_finite()
                    || !t.stop_ms.is_finite()
                    || t.stop_ms < t.start_ms
                    || t.start_ms.abs() > JS_INTEGER as f64
                    || t.stop_ms.abs() > JS_INTEGER as f64
                    || recording.track_windows.iter().any(|track| {
                        track.start_ms < t.start_ms || track.stop_ms > t.stop_ms
                    })
            })
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
impl Archive {
    /// Wait for all source workers before calling. An active source or receiver
    /// holds a recording lease, so finalization cannot overtake pending I/O.
    /// A marker is evidence of the attempted stop, not permission to erase data.
    pub fn finish(&self, recording: &Recording, completion: &Completion) -> Result<Report> {
        self.finish_with_track_windows(recording, completion, &recording.track_windows)
    }

    /// Seal intentionally shortened tracks after all capture and writer owners
    /// have joined. Only the expected unfinished manifest may be revised.
    pub fn finish_with_track_windows(
        &self,
        recording: &Recording,
        completion: &Completion,
        windows: &[TrackWindow],
    ) -> Result<Report> {
        if !recording.track_windows.is_empty() && recording.track_windows != windows {
            return Err(Error::Conflict);
        }
        let mut final_recording = recording.clone();
        final_recording.track_windows = windows.to_vec();
        completion.validate(&final_recording)?;
        let _lease =
            self.recording_lease(recording.recording_id, recording.participant_id, true)?;
        let base = self.participant(recording.recording_id, recording.participant_id, false)?;
        let path = base.join("recording.json");
        let stored: Recording = read_json(&path)?;
        if stored != final_recording {
            if stored != *recording || io(base.join("completion.json").try_exists())? {
                return Err(Error::Conflict);
            }
            let data = serde_json::to_vec(&final_recording).map_err(|_| Error::Invalid)?;
            let mut temporary = io(tempfile::NamedTempFile::new_in(&base))?;
            io(temporary.write_all(&data))?;
            io(temporary.as_file().sync_all())?;
            let published = temporary.persist(&path).map_err(|_| Error::Storage)?;
            io(published.sync_all())?;
            sync_directory(&base)?;
            if read_json::<Recording>(&path)? != final_recording {
                return Err(Error::Conflict);
            }
        }
        immutable_json(&base, "completion.json", completion)?;
        self.scan(recording.recording_id, recording.participant_id)
    }
    pub(crate) fn check_completion(&self, base: &Path, report: &mut Report) {
        let completion = read_json::<Completion>(&base.join("completion.json")).and_then(|c| {
            c.validate(&report.recording)?;
            Ok(c)
        });
        let Ok(completion) = completion else {
            report.issue("Kein gültiger Aufnahmeabschluss: gesicherter Teilbestand.".into());
            return;
        };
        for issue in completion.issues {
            report.issue(issue);
        }
        // Validate every auxiliary JSON, including otherwise unused clocks and
        // event batches. A good media hash cannot conceal broken timing evidence.
        self.check_auxiliary(base, report);
        let Some(window) = completion.timing else {
            report.issue("Aufnahmezeitraum nicht belegt: Abschluss ohne Timing.".into());
            return;
        };
        // This draft marker always means unqualified acquisition time. Even a
        // Saved source plus matching proposed intervals cannot certify capture.
        let unqualified = report
            .tracks
            .iter()
            .any(|t| t.settings.contains_key("nativeIosScreenDraft"));
        report.coverage_verified = !unqualified;
        if unqualified {
            report.issue(
                "iOS-Screen-Entwurf: Aufnahmeuhr nicht qualifiziert; gesicherter Teilbestand."
                    .into(),
            );
        }
        if report
            .tracks
            .iter()
            .map(|t| t.clock.epoch.as_str())
            .collect::<HashSet<_>>()
            .len()
            > 1
        {
            report.issue("Zeitbasenwechsel innerhalb der Aufnahme: gemeinsamer Zeitraum nicht eindeutig belegt.".into());
        }
        let tracks = report
            .tracks
            .iter()
            .map(|t| ((t.track_id, t.epoch_id), t))
            .collect::<HashMap<_, _>>();
        let mut issues = Vec::new();
        for id in &report.recording.track_ids {
            let window = report
                .recording
                .track_windows
                .iter()
                .find(|t| t.track_id == *id)
                .map_or(window, |t| CaptureWindow {
                    start_ms: t.start_ms,
                    stop_ms: t.stop_ms,
                });
            let source = completion.sources.iter().find(|s| s.track_id == *id);
            let media = report
                .segments
                .iter()
                .filter(|s| s.track_id == *id)
                .collect::<Vec<_>>();
            let bytes = media.iter().map(|s| s.byte_length).sum::<u64>();
            let duration = media.iter().map(|s| s.media_duration_us).sum::<u64>() as f64 / 1e6;
            let valid_source = source.is_some_and(|s| {
                s.state == SourceState::Saved
                    && s.segments as usize == media.len()
                    && s.bytes == bytes
                    && (s.saved_seconds - duration).abs() < 0.001
                    && s.captured_seconds + 0.001 >= s.saved_seconds
                    && report
                        .tracks
                        .iter()
                        .filter(|t| t.track_id == *id)
                        .all(|t| t.kind == s.kind)
            });
            if !valid_source {
                issues.push(format!("Spur {id}: kein vollständiger Abschluss."));
            }
            if let Some(source) = source {
                if let Some(error) = &source.error {
                    issues.push(format!("Spur {id}: {error}"));
                }
                if let Some(warning) = &source.warning
                    && report.warnings.len() < 128
                {
                    report.warnings.push(format!("Spur {id}: {warning}"));
                }
            }
            let mut intervals = media
                .iter()
                .filter_map(|s| {
                    tracks.get(&(s.track_id, s.epoch_id)).map(|t| {
                        let start = t.local_start_ms + s.media_start_us as f64 / 1000.0;
                        (start, start + s.media_duration_us as f64 / 1000.0)
                    })
                })
                .collect::<Vec<_>>();
            intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let tolerance = report
                .tracks
                .iter()
                .filter(|t| t.track_id == *id)
                .map(|t| t.frame_rate.map_or(250.0, |fps| (2000.0 / fps).max(250.0)))
                .fold(250.0, f64::max);
            let mut end = window.start_ms;
            let mut missing = 0.0;
            for (start, stop) in intervals {
                let start = start.max(window.start_ms);
                let stop = stop.min(window.stop_ms);
                if stop <= start {
                    continue;
                }
                if start < end - tolerance {
                    issues.push(format!("Spur {id}: überlappende Medienepochen."));
                }
                missing += (start - end).max(0.0);
                end = end.max(stop);
            }
            missing += (window.stop_ms - end).max(0.0);
            if media.is_empty() || missing > tolerance {
                issues.push(format!(
                    "Spur {id}: Aufnahmezeitraum nicht vollständig belegt."
                ));
            }
        }
        for issue in issues {
            report.issue(issue);
        }
        report.complete = report.issues.is_empty();
    }
    fn check_auxiliary(&self, base: &Path, report: &mut Report) {
        use crate::originals::entries;
        for category in ["clocks", "events"] {
            let parent = base.join(category);
            let names = match parent
                .try_exists()
                .map_err(|_| Error::Storage)
                .and_then(|exists| {
                    if exists {
                        entries(&parent, 4096)
                    } else {
                        Ok(Vec::new())
                    }
                }) {
                Ok(names) => names,
                Err(_) => {
                    report.issue(format!("{category}: Zusatzmetadaten nicht lesbar."));
                    continue;
                }
            };
            for name in names {
                let Some(id) = name
                    .strip_suffix(".json")
                    .and_then(|s| Uuid::parse_str(s).ok())
                else {
                    continue;
                };
                let path = parent.join(&name);
                let valid = auxiliary(&path, category, id);
                if valid.is_err() {
                    report.issue(format!("{category}/{id}: Zusatzmetadaten ungültig."));
                }
            }
        }
    }
}

pub(crate) fn auxiliary(path: &Path, category: &str, id: Uuid) -> Result<()> {
    auxiliary_data(&crate::originals::read_json_bytes(path)?, category, id).map(|_| ())
}
pub(crate) fn auxiliary_data(data: &[u8], category: &str, id: Uuid) -> Result<StructuredMetadata> {
    use crate::originals::Clock;
    match category {
        "clocks" => {
            let clock: Clock = serde_json::from_slice(data).map_err(|_| Error::Invalid)?;
            clock.validate()?;
            if clock.id != id {
                return Err(Error::Invalid);
            }
            Ok(StructuredMetadata::Clock(clock))
        }
        "events" => {
            let event: serde_json::Value =
                serde_json::from_slice(data).map_err(|_| Error::Invalid)?;
            if !event["type"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && bounded(s, 100))
                || !event["localMs"].as_f64().is_some_and(f64::is_finite)
            {
                return Err(Error::Invalid);
            }
            Ok(StructuredMetadata::Event(event))
        }
        _ => Err(Error::Invalid),
    }
}
