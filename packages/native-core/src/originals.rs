//! Native local-file originals. Blocking I/O belongs on an owned worker;
//! capture and the session transport must explicitly supply their adapters.
pub use crate::original_finalization::{
    CaptureWindow, Completion, SourceState, SourceStatus, StructuredMetadata,
};
pub use crate::original_format::{Clock, Codec, Kind, Recording, Segment, Track, TrackWindow};
pub use crate::original_clock_observation::{ClockObservation, MeasuredClock};
pub use crate::original_media::{AudioSegment, AvcSegment};
pub use crate::original_session::{
    SessionEntry, SessionManifest, SessionParticipant, SessionStage,
};
#[path = "original_export.rs"]
mod export;
pub use export::{AudioExport, AudioExportStage, AudioOutput, AudioTimeline};
#[path = "original_export_io.rs"]
mod export_io;
pub use export_io::ExportStage;
#[path = "original_recording_export.rs"]
mod recording_export;
pub use recording_export::{
    ExportFile, MetadataCopy, RecordingExport, RecordingExportManifest, RecordingExportStage,
};
#[path = "original_session_export.rs"]
mod session_export;
pub use session_export::{
    ClockDomain, ClockEstimate, ClockEvidenceIssue, ClockEvidencePolicy, ClockObservationRef, LocalInterval,
    SegmentClockEvidence, SessionClockEvidence, SessionExport, SessionExportManifest,
    SessionExportParticipant, SessionExportStage, SessionExportStatus,
};
#[path = "original_video_export.rs"]
mod video_export;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, atomic::AtomicBool},
};
use tempfile::{NamedTempFile, TempPath};
use uuid::Uuid;
pub use video_export::{VideoExport, VideoExportStage, VideoOutput, VideoTimeline};
#[path = "original_import.rs"]
mod original_import;
pub use original_import::{OriginalImport, OriginalImportStage, PartialOriginalImport};
#[path = "original_web_catalog.rs"]
mod web_catalog;
#[cfg(test)]
pub(crate) use web_catalog::fingerprint::candidate as web_fingerprint_fixture;
pub use web_catalog::{
    WebArchiveCatalog, WebArchiveCheckStage, WebArchiveEntry, WebArchiveFileCheck,
    WebArchiveOriginalCheck, WebArchiveOriginalCheckStage, WebArchivePublication,
    WebArchivePublishStage, WebCatalogKind, web_archive_path,
};

pub const MAX_SEGMENT_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_RECORDING_TRACKS: usize = 16;
const MAX_JSON: usize = 64 * 1024;
const MAX_SEGMENTS: usize = 100_000;
const RESUME_START: &str = ".resume-start.json";
// With the probe disabled this expands to the original expression: no clock,
// TLS, allocation or observer in normal media/file workers.
#[cfg(feature = "originals-profiling")]
macro_rules! profile {
    ($phase:ident, $operation:expr) => {
        crate::original_profiling::measure(crate::original_profiling::Phase::$phase, || $operation)
    };
}
#[cfg(not(feature = "originals-profiling"))]
macro_rules! profile {
    ($phase:ident, $operation:expr) => {
        $operation
    };
}
pub(crate) use profile;
pub type Result<T> = std::result::Result<T, OriginalError>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginalError {
    Invalid,
    Storage,
    Conflict,
    Busy,
    Limit,
    Checksum,
    Fingerprint,
    Empty,
    Cancelled,
    Unsupported,
    Incomplete,
    /// The folder's file system refuses file locks (e.g. Android shared
    /// storage); distinct from a lock actually held elsewhere (Busy).
    Locking,
}
impl fmt::Display for OriginalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "Ungültige Originalmetadaten oder Medienpakete.",
            Self::Storage => "Originalablage nicht bestätigt. Vorhandene Dateien bleiben erhalten.",
            Self::Conflict => "Originalkonflikt. Vorhandene Dateien werden nicht ersetzt.",
            Self::Busy => "Diese Originalablage ist bereits geöffnet.",
            Self::Limit => "Originalsegment oder Inventar überschreitet das Prüfbudget.",
            Self::Checksum => "Originalgröße oder Prüfsumme stimmt nicht. Keine Bestätigung.",
            Self::Fingerprint => {
                "Web-Inventarfingerprint mit dem unterstützten Profil nicht bestätigt."
            }
            Self::Empty => "Keine vollständigen Mediendaten. Keine Segmentbestätigung.",
            Self::Cancelled => "Übernahme beendet. Gesicherte Dateien bleiben erhalten.",
            Self::Unsupported => {
                "Dieses Medienformat wird vom nativen Export noch nicht unterstützt."
            }
            Self::Incomplete => {
                "Originalübernahme braucht einen vollständigen, geprüften Bestand samt bekannten Metadaten. Teilbestände bleiben erhalten."
            }
            Self::Locking => {
                "Dieser Ordner erlaubt keine sichere Dateisperre (z. B. geteilter Android-Speicher). Bitte den App-Speicher oder einen anderen Ordner wählen."
            }
        })
    }
}
impl std::error::Error for OriginalError {}
pub(crate) fn io<T>(result: std::io::Result<T>) -> Result<T> {
    result.map_err(|_| OriginalError::Storage)
}
/// Only a lock that is actually held elsewhere means "already open"
/// (TASK-0260: an unsupported lock in Android shared storage was reported as
/// "bereits geöffnet").
pub(crate) fn lock_error(error: std::fs::TryLockError) -> OriginalError {
    match error {
        std::fs::TryLockError::WouldBlock => OriginalError::Busy,
        std::fs::TryLockError::Error(_) => OriginalError::Locking,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommitStage {
    MediaSynced,
    MediaPublished,
    ReceiptPublished,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub recording: Recording,
    pub tracks: Vec<Track>,
    pub segments: Vec<Segment>,
    pub issues: Vec<String>,
    pub uncommitted: Vec<String>,
    pub warnings: Vec<String>,
    pub coverage_verified: bool,
    pub complete: bool,
}
/// Bounded discovery of a stop report. No media, hashes, coverage or pending
/// files are checked, so SourcesSaved never means the originals are verified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompletionMetadata {
    #[default]
    Unchecked,
    Missing,
    Unreadable,
    Partial,
    SourcesSaved,
}
impl CompletionMetadata {
    fn read(base: &Path, recording: &Recording) -> Self {
        let path = base.join("completion.json");
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Self::Missing,
            Err(_) => return Self::Unreadable,
            Ok(_) => {}
        }
        let completion = read_json::<Completion>(&path).and_then(|completion| {
            completion.validate(recording)?;
            Ok(completion)
        });
        let Ok(completion) = completion else {
            return Self::Unreadable;
        };
        if completion.timing.is_some()
            && completion.issues.is_empty()
            && completion.sources.len() == recording.track_ids.len()
            && completion
                .sources
                .iter()
                .all(|source| source.state == SourceState::Saved && source.error.is_none())
        {
            Self::SourcesSaved
        } else {
            Self::Partial
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalEntry {
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub recording: Option<Recording>,
    pub issue: Option<String>,
    #[serde(default)]
    pub completion: CompletionMetadata,
    /// Take markers stored in this recording's events (take_markers).
    #[serde(default)]
    pub markers: Vec<crate::recorder::TakeMarker>,
}
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recovery {
    pub repaired: usize,
    pub issues: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryStage {
    InventoryScanned,
    ReceiptRecovered,
    CandidateChecked,
    SourceRechecked,
}
/// The report is read under the same exclusive recording lease as the repair.
/// A repaired segment receipt does not manufacture a take completion.
pub struct Recovered {
    pub recovery: Recovery,
    pub report: Report,
}
#[derive(PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pending {
    format_version: u8,
    recording_id: Uuid,
    participant_id: Uuid,
    track_id: Uuid,
    epoch_id: Uuid,
    clock_mapping_id: Uuid,
    sequence: u32,
    media_start_us: u64,
    sample_start: Option<u64>,
    file_name: String,
}
impl Pending {
    fn new(
        recording: &Recording,
        track: &Track,
        sequence: u32,
        start: u64,
        sample_start: Option<u64>,
        file_name: String,
    ) -> Self {
        Self {
            format_version: 1,
            recording_id: recording.recording_id,
            participant_id: recording.participant_id,
            track_id: track.track_id,
            epoch_id: track.epoch_id,
            clock_mapping_id: track.clock.id,
            sequence,
            media_start_us: start,
            sample_start,
            file_name,
        }
    }
    fn matches(
        &self,
        recording: &Recording,
        track: &Track,
        segment: &Segment,
        journal: &str,
    ) -> bool {
        let suffix = if track.kind == Kind::Audio {
            ".wav"
        } else {
            ".mp4"
        };
        let random = self
            .file_name
            .strip_prefix(".uncommitted-")
            .and_then(|s| s.strip_suffix(suffix));
        random.is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric()))
            && journal == format!("{}.pending.json", self.file_name)
            && *self
                == Self::new(
                    recording,
                    track,
                    segment.sequence,
                    segment.media_start_us,
                    segment.sample_start,
                    self.file_name.clone(),
                )
    }
}
impl Report {
    pub(crate) fn issue(&mut self, value: String) {
        if self.issues.len() < 128 {
            self.issues.push(value);
        }
    }
}
pub struct Archive {
    root: PathBuf,
    _lease: File,
    layout: Mutex<()>,
    lease_gate: Mutex<()>,
}
/// Hold across preparation, idle capture and segment rotation. Segment writers
/// also hold shared leases; finalization requires every capture owner to exit.
pub struct CaptureLease {
    _lease: File,
}
/// An exclusive reservation of an unfinished participant recording. Dropping
/// it before start leaves the manifest and all track files untouched.
pub struct PendingResume<'a> {
    archive: &'a Archive,
    lease: File,
    base: PathBuf,
    recording: Recording,
    tracks: Vec<Track>,
}
impl PendingResume<'_> {
    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    pub fn start(self) -> Result<(Recording, CaptureLease)> {
        let Self {
            archive,
            lease,
            base,
            recording,
            tracks,
        } = self;
        for track in &tracks {
            archive.prepare_track_files(&recording, track)?;
        }
        // The fence becomes effective when its track appears in the manifest.
        // A crash before publishing the manifest leaves the old fence in force.
        let first = tracks[0].track_id;
        let parent = base.join("tracks").join(first.to_string());
        immutable_json(&parent, RESUME_START, &first)?;
        match replace_recording(&base, &recording) {
            Err(OriginalError::Storage) => replace_recording(&base, &recording)?,
            result => result?,
        }
        // Archive::open excludes other processes. Serialize local acquisitions
        // across the unlock and relock so there is no gap for another owner.
        let _gate = archive.lease_gate.lock().map_err(|_| OriginalError::Storage)?;
        io(lease.unlock())?;
        lease.try_lock_shared().map_err(lock_error)?;
        Ok((recording, CaptureLease { _lease: lease }))
    }
}
pub(crate) struct Staging {
    pub file: File,
    pub path: TempPath,
    pub _writer_lease: File,
    pub _recording_lease: File,
}
pub(crate) struct Timing {
    pub start_us: u64,
    pub duration_us: u64,
    pub sample_start: Option<u64>,
    pub sample_count: Option<u64>,
    pub frames: Option<u32>,
}
impl Archive {
    pub fn root_path(&self) -> &Path {
        &self.root
    }

    /// Prevent an external completion from overtaking an active capture even
    /// when no individual segment writer is currently open. Drop only after
    /// draining/sealing every writer and before this owner's own `finish`.
    pub fn capture_lease(&self, recording: &Recording) -> Result<CaptureLease> {
        recording.validate()?;
        let lease =
            self.recording_lease(recording.recording_id, recording.participant_id, false)?;
        let base = self.participant(recording.recording_id, recording.participant_id, false)?;
        if base
            .join("completion.json")
            .try_exists()
            .map_err(|_| OriginalError::Storage)?
        {
            return Err(OriginalError::Conflict);
        }
        Ok(CaptureLease { _lease: lease })
    }
    /// Check the selected ordinary directory with an owned temporary file.
    /// Later writes still revalidate every file; this is no future guarantee.
    pub fn check_writable(&self) -> Result<()> {
        ordinary(&self.root, true)?;
        let mut temporary = io(NamedTempFile::new_in(&self.root))?;
        let bytes = b"LocalTake archive write check\n";
        io(temporary.write_all(bytes))?;
        io(temporary.as_file().sync_all())?;
        verify(
            temporary.path(),
            bytes.len() as u64,
            &format!("{:x}", Sha256::digest(bytes)),
        )
    }

    /// The selected root must be an ordinary local filesystem directory. SAF,
    /// cloud providers and user folder permissions need explicit OS adapters.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        private_directory(root.as_ref())?;
        let root = io(fs::canonicalize(root))?;
        let lock = root.join("archive.lock");
        if lock.try_exists().map_err(|_| OriginalError::Storage)? {
            ordinary(&lock, false)?;
        }
        let lease = io(OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock))?;
        lease.try_lock().map_err(lock_error)?;
        Ok(Self {
            root,
            _lease: lease,
            layout: Mutex::new(()),
            lease_gate: Mutex::new(()),
        })
    }
    /// Discover metadata without hashing every original on startup. Unreadable
    /// takes remain visible by their IDs and do not hide healthy recordings.
    pub fn catalog(&self) -> Result<Vec<OriginalEntry>> {
        let local = self.root.join("local");
        if !local.try_exists().map_err(|_| OriginalError::Storage)? {
            return Ok(Vec::new());
        }
        ordinary(&local, true)?;
        let mut result = Vec::new();
        for name in entries(&local, 1024)? {
            let Ok(recording_id) = Uuid::parse_str(&name) else {
                continue;
            };
            let recording_path = local.join(name);
            ordinary(&recording_path, true)?;
            // Roster/lock and bounded crash leftovers are not participants.
            let mut participants = 0usize;
            for participant in entries(&recording_path, 128)? {
                let Ok(participant_id) = Uuid::parse_str(&participant) else {
                    continue;
                };
                participants += 1;
                if participants > 32 {
                    return Err(OriginalError::Limit);
                }
                if result.len() >= 512 {
                    return Err(OriginalError::Limit);
                }
                let path = recording_path.join(participant);
                let recording = ordinary(&path, true)
                    .and_then(|_| read_json::<Recording>(&path.join("recording.json")))
                    .and_then(|recording| {
                        recording.validate()?;
                        if recording.recording_id != recording_id
                            || recording.participant_id != participant_id
                        {
                            return Err(OriginalError::Invalid);
                        }
                        Ok(recording)
                    });
                let completion = recording
                    .as_ref()
                    .map_or(CompletionMetadata::Unchecked, |r| {
                        CompletionMetadata::read(&path, r)
                    });
                result.push(OriginalEntry {
                    recording_id,
                    participant_id,
                    issue: recording.as_ref().err().map(|_| {
                        "Aufnahmemetadaten nicht lesbar. Originaldateien bleiben erhalten.".into()
                    }),
                    recording: recording.ok(),
                    completion,
                    markers: crate::take_markers::read(&path),
                });
            }
        }
        result.sort_by_key(|entry| (entry.recording_id, entry.participant_id));
        Ok(result)
    }
    pub(crate) fn directory(&self, parts: &[String], create: bool) -> Result<PathBuf> {
        ordinary(&self.root, true)?;
        let mut path = self.root.clone();
        for part in parts {
            if part.is_empty()
                || part.len() > 101
                || !part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            {
                return Err(OriginalError::Invalid);
            }
            path.push(part);
            if create && !path.try_exists().map_err(|_| OriginalError::Storage)? {
                private_directory(&path)?;
            }
            ordinary(&path, true)?;
        }
        Ok(path)
    }
    pub(crate) fn participant(
        &self,
        recording: Uuid,
        participant: Uuid,
        create: bool,
    ) -> Result<PathBuf> {
        self.directory(
            &[
                "local".into(),
                recording.to_string(),
                participant.to_string(),
            ],
            create,
        )
    }
    pub(crate) fn recording_lease(
        &self,
        recording: Uuid,
        participant: Uuid,
        exclusive: bool,
    ) -> Result<File> {
        let base = self.participant(recording, participant, true)?;
        let path = base.join("recording-writer.lock");
        if path.try_exists().map_err(|_| OriginalError::Storage)? {
            ordinary(&path, false)?;
        }
        let file = io(OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path))?;
        let _gate = self.lease_gate.lock().map_err(|_| OriginalError::Storage)?;
        if exclusive {
            file.try_lock()
        } else {
            file.try_lock_shared()
        }
        .map_err(lock_error)?;
        Ok(file)
    }
    fn epoch(&self, recording: &Recording, track: &Track, create: bool) -> Result<PathBuf> {
        self.directory(
            &[
                "local".into(),
                recording.recording_id.to_string(),
                recording.participant_id.to_string(),
                "tracks".into(),
                track.track_id.to_string(),
                track.epoch_id.to_string(),
            ],
            create,
        )
    }
    pub fn prepare(&self, recording: &Recording, track: &Track) -> Result<()> {
        track.validate(recording)?;
        let _lease =
            self.recording_lease(recording.recording_id, recording.participant_id, false)?;
        let base = self.participant(recording.recording_id, recording.participant_id, true)?;
        immutable_json(&base, "recording.json", recording)?;
        Self::require_writable_track(&base, recording, track.track_id)?;
        self.prepare_track_files(recording, track)
    }

    /// Append to exactly the expected unfinished capture. Publish the track's
    /// immutable headers before the manifest that makes it visible to readers.
    pub fn append_capture_track(&self, expected: &Recording, track: &Track) -> Result<Recording> {
        let tracks = std::slice::from_ref(track);
        let next = Self::recording_with_tracks(expected, tracks)?;
        let _lease = self.recording_lease(expected.recording_id, expected.participant_id, false)?;
        let _layout = self.layout.lock().map_err(|_| OriginalError::Storage)?;
        let base = self.participant(expected.recording_id, expected.participant_id, false)?;
        if io(base.join("completion.json").try_exists())? {
            return Err(OriginalError::Conflict);
        }
        let stored: Recording = read_json(&base.join("recording.json"))?;
        if stored != *expected && stored != next {
            return Err(OriginalError::Conflict);
        }
        Self::require_writable_track(&base, &stored, *expected.track_ids.last().unwrap())?;
        // A marker from an interrupted publication belongs to a resume. A
        // regular append must never publish it as part of the current capture.
        if Self::starts_resume(&base, track.track_id)? {
            return Err(OriginalError::Conflict);
        }
        self.prepare_track_files(&next, track)?;
        if stored != next {
            replace_recording(&base, &next)?;
        } else {
            // A retry can follow a replacement whose directory sync failed.
            sync_directory(&base)?;
        }
        Ok(next)
    }

    /// Register fresh tracks under the same authenticated take after all
    /// predecessor capture owners have gone. Preserve every committed file
    /// and publish the expanded manifest only after writing the new headers.
    pub(crate) fn interrupted_capture(
        &self,
        room_id: Uuid,
        participant_id: Uuid,
        take: &crate::RecorderTake,
    ) -> Option<bool> {
        let Ok(base) = self.participant(take.id, participant_id, false) else {
            return None;
        };
        let Ok(recording) = read_json::<Recording>(&base.join("recording.json")) else {
            return None;
        };
        let matches = recording.validate().is_ok()
            && recording.recording_id == take.id
            && recording.participant_id == participant_id
            && recording.room_id == Some(room_id)
            && recording.created_at == take.created_at
            && recording.purpose.as_deref() == Some("recording")
            && !recording.track_ids.is_empty();
        matches.then(|| {
            recording.track_windows.is_empty()
                && matches!(
                    CompletionMetadata::read(&base, &recording),
                    CompletionMetadata::Missing
                )
        })
    }

    pub fn resume_capture(&self, request: &Recording, tracks: &[Track]) -> Result<Recording> {
        self.prepare_resume_capture(request, tracks)?
            .start()
            .map(|(recording, _)| recording)
    }

    /// Validate a resume before preparing its sources. Only an authenticated
    /// start may publish the tracks and freeze writes to the previous capture.
    pub fn prepare_resume_capture(
        &self,
        request: &Recording,
        tracks: &[Track],
    ) -> Result<PendingResume<'_>> {
        request.validate()?;
        if request.room_id.is_none_or(|id| id.is_nil())
            || request.purpose.as_deref() != Some("recording")
            || tracks
                .iter()
                .map(|t| t.track_id)
                .ne(request.track_ids.iter().copied())
        {
            return Err(OriginalError::Invalid);
        }
        let (id, participant) = (request.recording_id, request.participant_id);
        let base = self.participant(id, participant, false)?;
        let lease = self.recording_lease(id, participant, true)?;
        let previous: Recording = read_json(&base.join("recording.json"))?;
        if previous.recording_id != id
            || previous.participant_id != participant
            || previous.room_id != request.room_id
            || previous.created_at != request.created_at
            || previous.purpose != request.purpose
            || !matches!(
                CompletionMetadata::read(&base, &previous),
                CompletionMetadata::Missing
            )
        {
            return Err(OriginalError::Conflict);
        }
        Ok(PendingResume {
            archive: self,
            lease,
            base,
            recording: Self::recording_with_tracks(&previous, tracks)?,
            tracks: tracks.to_vec(),
        })
    }

    fn recording_with_tracks(expected: &Recording, tracks: &[Track]) -> Result<Recording> {
        expected.validate()?;
        if !expected.track_windows.is_empty() || tracks.is_empty() {
            return Err(OriginalError::Conflict);
        }
        if expected.track_ids.len() + tracks.len() > MAX_RECORDING_TRACKS {
            return Err(OriginalError::Limit);
        }
        let mut next = expected.clone();
        for track in tracks {
            if next.track_ids.contains(&track.track_id) {
                return Err(OriginalError::Conflict);
            }
            next.track_ids.push(track.track_id);
            track.validate(&next)?;
        }
        Ok(next)
    }

    fn prepare_track_files(&self, recording: &Recording, track: &Track) -> Result<()> {
        let dir = self.epoch(recording, track, true)?;
        let header = dir.parent().unwrap().join("track.json");
        if header.try_exists().map_err(|_| OriginalError::Storage)? {
            let value: serde_json::Value = read_json(&header)?;
            if value["formatVersion"] != 1
                || value["trackId"] != serde_json::json!(track.track_id)
                || value["kind"] != serde_json::json!(track.kind)
            {
                return Err(OriginalError::Conflict);
            }
        } else {
            immutable_json(
                dir.parent().unwrap(),
                "track.json",
                &serde_json::json!({"formatVersion":1,"trackId":track.track_id,"label":track.label,"kind":track.kind}),
            )?;
        }
        immutable_json(&dir, "epoch.json", track)?;
        let clocks = self.directory(
            &[
                "local".into(),
                recording.recording_id.to_string(),
                recording.participant_id.to_string(),
                "clocks".into(),
            ],
            true,
        )?;
        immutable_json(&clocks, &format!("{}.json", track.clock.id), &track.clock)?;
        Ok(())
    }

    fn prepare_writer(&self, recording: &Recording, track: &Track) -> Result<()> {
        let base = self.participant(recording.recording_id, recording.participant_id, true)?;
        let path = base.join("recording.json");
        if !io(path.try_exists())? {
            return self.prepare(recording, track);
        }
        track.validate(recording)?;
        let mut stored: Recording = read_json(&path)?;
        stored.validate()?;
        // Writers retain their original binding while new tracks are appended.
        // Accept an unchanged prefix only at the local writer boundary.
        if !stored.track_ids.starts_with(&recording.track_ids) {
            return Err(OriginalError::Conflict);
        }
        Self::require_writable_track(&base, &stored, track.track_id)?;
        stored.track_ids.truncate(recording.track_ids.len());
        if stored != *recording {
            return Err(OriginalError::Conflict);
        }
        self.prepare_track_files(recording, track)
    }
    pub(crate) fn require_writable_track(
        base: &Path,
        recording: &Recording,
        track_id: Uuid,
    ) -> Result<()> {
        let index = recording
            .track_ids
            .iter()
            .position(|&id| id == track_id)
            .ok_or(OriginalError::Conflict)?;
        for id in &recording.track_ids[index + 1..] {
            if Self::starts_resume(base, *id)? {
                return Err(OriginalError::Conflict);
            }
        }
        Ok(())
    }
    fn starts_resume(base: &Path, track_id: Uuid) -> Result<bool> {
        io(base
            .join("tracks")
            .join(track_id.to_string())
            .join(RESUME_START)
            .try_exists())
    }
    pub(crate) fn staging(
        &self,
        recording: &Recording,
        track: &Track,
        sequence: u32,
        start: u64,
        sample_start: Option<u64>,
    ) -> Result<Staging> {
        let recording_lease =
            self.recording_lease(recording.recording_id, recording.participant_id, false)?;
        let base = self.participant(recording.recording_id, recording.participant_id, false)?;
        if base
            .join("completion.json")
            .try_exists()
            .map_err(|_| OriginalError::Storage)?
        {
            return Err(OriginalError::Conflict);
        }
        self.prepare_writer(recording, track)?;
        let dir = self.epoch(recording, track, false)?;
        let lock = dir.join("segment-writer.lock");
        if lock.try_exists().map_err(|_| OriginalError::Storage)? {
            ordinary(&lock, false)?;
        }
        let writer_lease = io(OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock))?;
        writer_lease.try_lock().map_err(lock_error)?;
        let mut temporary = io(tempfile::Builder::new()
            .prefix(".uncommitted-")
            .suffix(if track.kind == Kind::Audio {
                ".wav"
            } else {
                ".mp4"
            })
            .tempfile_in(&dir))?;
        // A failed finalization or process stop must leave recoverable bytes.
        temporary.disable_cleanup(true);
        let (file, path) = temporary.into_parts();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(OriginalError::Invalid)?
            .to_owned();
        immutable_json(
            &dir,
            &format!("{file_name}.pending.json"),
            &Pending::new(
                recording,
                track,
                sequence,
                start,
                sample_start,
                file_name.clone(),
            ),
        )?;
        Ok(Staging {
            file,
            path,
            _writer_lease: writer_lease,
            _recording_lease: recording_lease,
        })
    }
    pub(crate) fn seal(
        &self,
        recording: &Recording,
        track: &Track,
        sequence: u32,
        mut staging: Staging,
        timing: Timing,
        mut progress: impl FnMut(CommitStage),
    ) -> Result<Segment> {
        profile!(SealPrepare, self.prepare_writer(recording, track))?;
        profile!(StagingSync, {
            io(staging.file.flush())?;
            io(staging.file.sync_all())
        })?;
        let (bytes, digest) = profile!(StagingHash, hash_file(&mut staging.file))?;
        if bytes == 0 {
            return Err(OriginalError::Empty);
        }
        let segment = Segment {
            format_version: 1,
            recording_id: recording.recording_id,
            participant_id: recording.participant_id,
            track_id: track.track_id,
            epoch_id: track.epoch_id,
            sequence,
            file_name: Segment::name(sequence, timing.start_us, track.kind),
            byte_length: bytes,
            sha256: digest,
            media_start_us: timing.start_us,
            media_duration_us: timing.duration_us,
            sample_start: timing.sample_start,
            sample_count: timing.sample_count,
            frame_count: timing.frames,
            first_frame_is_key: timing.frames.map(|_| true),
            clock_mapping_id: track.clock.id,
        };
        segment.validate(recording, track)?;
        // Release the writer, then read through a fresh handle before publish.
        let temporary_path = staging.path;
        let journal = pending_path(&temporary_path)?;
        drop(staging.file);
        profile!(
            StagingVerify,
            verify(&temporary_path, segment.byte_length, &segment.sha256)
        )?;
        let dir = self.epoch(recording, track, false)?;
        // O(1) sequence reservation, separate from a committed segment receipt.
        // A long recording must not rescan the epoch directory at each commit.
        profile!(
            SequencePublish,
            immutable_json(&dir, &format!(".sequence-{sequence:06}.json"), &segment)
        )?;
        progress(CommitStage::MediaSynced);
        let final_path = dir.join(&segment.file_name);
        let duplicate = profile!(MediaPublish, {
            let file = io(OpenOptions::new()
                .read(true)
                .write(true)
                .open(&temporary_path))?;
            let temporary = NamedTempFile::from_parts(file, temporary_path);
            let duplicate = match temporary.persist_noclobber(&final_path) {
                Ok(file) => {
                    io(file.sync_all())?;
                    drop(file);
                    None
                }
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    verify(&final_path, segment.byte_length, &segment.sha256)
                        .map_err(|_| OriginalError::Conflict)?;
                    Some(error.file.into_temp_path())
                }
                Err(_) => return Err(OriginalError::Storage),
            };
            sync_directory(&dir)?;
            Ok::<_, OriginalError>(duplicate)
        })?;
        profile!(
            MediaVerify,
            verify(&final_path, segment.byte_length, &segment.sha256)
        )?;
        progress(CommitStage::MediaPublished);
        profile!(ReceiptPrepare, self.prepare_writer(recording, track))?;
        profile!(
            ReceiptPublish,
            immutable_json(&dir, &segment.receipt_name(), &segment)
        )?;
        profile!(
            ReceiptVerify,
            verify(&final_path, segment.byte_length, &segment.sha256)
        )?;
        progress(CommitStage::ReceiptPublished);
        // Remove only our identical staging duplicate, after rechecking the
        // committed copy and immutable receipt. Never remove a raw original.
        if let Some(path) = duplicate {
            let _ = fs::remove_file(&path);
        }
        let _ = fs::remove_file(journal);
        Ok(segment)
    }
    /// Explicitly repair receipts only for finalized, input-verified candidates.
    /// Incomplete writers have no sequence candidate and are never promoted.
    /// This does not finalize a take, acknowledge a transfer or remove originals.
    pub fn recover(&self, recording_id: Uuid, participant_id: Uuid) -> Result<Recovery> {
        let _recording_lease = self.recording_lease(recording_id, participant_id, false)?;
        self.recover_candidates(
            recording_id,
            participant_id,
            &AtomicBool::new(false),
            &mut |_| {},
        )
    }
    /// Explicit offline repair. Excludes every recorder/sender/exporter for
    /// this participant, keeps the lease through the final scan, and observes
    /// cancellation between bounded scans/candidates. Already repaired bytes
    /// stay committed when cancelled; the caller must await actual I/O end.
    pub fn recover_checked(
        &self,
        recording_id: Uuid,
        participant_id: Uuid,
        cancel: &AtomicBool,
        mut progress: impl FnMut(RecoveryStage),
    ) -> Result<Recovered> {
        if recording_id.is_nil() || participant_id.is_nil() {
            return Err(OriginalError::Invalid);
        }
        export_io::check(cancel)?;
        self.participant(recording_id, participant_id, false)?;
        let _lease = self.recording_lease(recording_id, participant_id, true)?;
        let recovery =
            self.recover_candidates(recording_id, participant_id, cancel, &mut progress)?;
        export_io::check(cancel)?;
        let report = self.scan(recording_id, participant_id)?;
        progress(RecoveryStage::SourceRechecked);
        export_io::check(cancel)?;
        Ok(Recovered { recovery, report })
    }
    fn recover_candidates(
        &self,
        recording_id: Uuid,
        participant_id: Uuid,
        cancel: &AtomicBool,
        progress: &mut impl FnMut(RecoveryStage),
    ) -> Result<Recovery> {
        export_io::check(cancel)?;
        let inventory = self.scan(recording_id, participant_id)?;
        progress(RecoveryStage::InventoryScanned);
        export_io::check(cancel)?;
        let recording = &inventory.recording;
        let mut result = Recovery::default();
        let mut candidates = 0;
        for track in &inventory.tracks {
            export_io::check(cancel)?;
            let attempt = (|| {
                let dir = self.epoch(recording, track, false)?;
                ordinary(&dir.join("segment-writer.lock"), false)?;
                let lease = io(OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(dir.join("segment-writer.lock")))?;
                lease.try_lock().map_err(lock_error)?;
                let base = self.participant(recording_id, participant_id, false)?;
                if read_json::<Clock>(
                    &base.join("clocks").join(format!("{}.json", track.clock.id)),
                )? != track.clock
                {
                    return Err(OriginalError::Conflict);
                }
                let names = entries(&dir, MAX_SEGMENTS.saturating_mul(3) + 512)?;
                let mut pending = std::collections::HashMap::<u32, Vec<(String, Pending)>>::new();
                let mut count = 0;
                for name in &names {
                    if !name.ends_with(".pending.json") {
                        continue;
                    }
                    count += 1;
                    if count > 128 {
                        return Err(OriginalError::Limit);
                    }
                    if let Ok(value) = read_json::<Pending>(&dir.join(name)) {
                        pending
                            .entry(value.sequence)
                            .or_default()
                            .push((name.clone(), value));
                    }
                }
                for name in names {
                    export_io::check(cancel)?;
                    if !name.starts_with(".sequence-") || !name.ends_with(".json") {
                        continue;
                    }
                    candidates += 1;
                    if candidates > MAX_SEGMENTS {
                        return Err(OriginalError::Limit);
                    }
                    let repaired = (|| {
                        let segment: Segment = read_json(&dir.join(&name))?;
                        segment.validate(recording, track)?;
                        if name != format!(".sequence-{:06}.json", segment.sequence) {
                            return Err(OriginalError::Invalid);
                        }
                        let journals = pending
                            .get(&segment.sequence)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        self.recover_segment(recording, track, &dir, &segment, journals)
                    })();
                    match repaired {
                        Ok(repaired) => {
                            result.repaired += usize::from(repaired);
                            if repaired {
                                progress(RecoveryStage::ReceiptRecovered);
                            }
                        }
                        Err(error) if result.issues.len() < 128 => result
                            .issues
                            .push(format!("{}/{}: {error}", track.track_id, track.epoch_id)),
                        Err(_) => (),
                    }
                    progress(RecoveryStage::CandidateChecked);
                    export_io::check(cancel)?;
                }
                Ok(())
            })();
            if matches!(attempt, Err(OriginalError::Cancelled)) {
                return Err(OriginalError::Cancelled);
            }
            if let Err(error) = attempt
                && result.issues.len() < 128
            {
                result
                    .issues
                    .push(format!("{}/{}: {error}", track.track_id, track.epoch_id));
            }
        }
        Ok(result)
    }
    fn recover_segment(
        &self,
        recording: &Recording,
        track: &Track,
        dir: &Path,
        segment: &Segment,
        journals: &[(String, Pending)],
    ) -> Result<bool> {
        let final_path = dir.join(&segment.file_name);
        if !final_path
            .try_exists()
            .map_err(|_| OriginalError::Storage)?
        {
            let source = journals
                .iter()
                .find_map(|(name, pending)| {
                    if !pending.matches(recording, track, segment, name) {
                        return None;
                    }
                    let path = dir.join(&pending.file_name);
                    verify(&path, segment.byte_length, &segment.sha256)
                        .ok()
                        .map(|_| path)
                })
                .ok_or(OriginalError::Checksum)?;
            // Same-directory hard-link publication is atomic and never replaces
            // a name. Keep the staging link until the final receipt is verified.
            io(fs::hard_link(&source, &final_path))?;
            io(OpenOptions::new()
                .read(true)
                .write(true)
                .open(&final_path)
                .and_then(|f| f.sync_all()))?;
            sync_directory(dir)?;
        }
        verify(&final_path, segment.byte_length, &segment.sha256)?;
        // Recovery already holds the participant lease, which can be
        // exclusive. It may repair receipts for older captures whose segments
        // were finalized before the resume.
        let base = self.participant(recording.recording_id, recording.participant_id, false)?;
        if read_json::<Recording>(&base.join("recording.json"))? != *recording {
            return Err(OriginalError::Conflict);
        }
        self.prepare_track_files(recording, track)?;
        let repaired = !dir
            .join(segment.receipt_name())
            .try_exists()
            .map_err(|_| OriginalError::Storage)?;
        immutable_json(dir, &segment.receipt_name(), segment)?;
        verify(&final_path, segment.byte_length, &segment.sha256)?;
        for (name, pending) in journals {
            if pending.matches(recording, track, segment, name) {
                let path = dir.join(&pending.file_name);
                if verify(&path, segment.byte_length, &segment.sha256).is_ok() {
                    let _ = fs::remove_file(path);
                }
                // Only discard a journal after its staging name is gone.
                if !dir
                    .join(&pending.file_name)
                    .try_exists()
                    .map_err(|_| OriginalError::Storage)?
                {
                    let _ = fs::remove_file(dir.join(name));
                }
            }
        }
        Ok(repaired)
    }
    pub fn scan(&self, recording_id: Uuid, participant_id: Uuid) -> Result<Report> {
        let base = self.participant(recording_id, participant_id, false)?;
        let recording: Recording = read_json(&base.join("recording.json"))?;
        recording.validate()?;
        if recording.recording_id != recording_id || recording.participant_id != participant_id {
            return Err(OriginalError::Invalid);
        }
        let mut result = Report {
            recording: recording.clone(),
            tracks: Vec::new(),
            segments: Vec::new(),
            issues: Vec::new(),
            uncommitted: Vec::new(),
            warnings: Vec::new(),
            coverage_verified: false,
            complete: false,
        };
        for id in &recording.track_ids {
            let parent = self.directory(
                &[
                    "local".into(),
                    recording_id.to_string(),
                    participant_id.to_string(),
                    "tracks".into(),
                    id.to_string(),
                ],
                false,
            );
            let parent = match parent {
                Ok(path) => path,
                Err(_) => {
                    result.issue(format!(
                        "Spur {id}: Metadaten fehlen oder Pfad nicht freigegeben."
                    ));
                    continue;
                }
            };
            let header =
                read_json::<crate::original_format::TrackHeader>(&parent.join("track.json"))
                    .and_then(|header| {
                        header.validate(*id)?;
                        Ok(header)
                    });
            if header.is_err() {
                result.issue(format!("Spur {id}: Spurkopf fehlt oder ungültig."));
            }
            let epochs = entries(&parent, 256)?;
            for name in epochs {
                let Ok(epoch_id) = Uuid::parse_str(&name) else {
                    continue;
                };
                let dir = parent.join(&name);
                if ordinary(&dir, true).is_err() {
                    result.issue(format!(
                        "Spur {id}: umgeleiteter oder ungültiger Epochenpfad."
                    ));
                    continue;
                }
                let track: Track = match read_json(&dir.join("epoch.json")) {
                    Ok(track) => track,
                    Err(_) => {
                        result.issue(format!(
                            "Spur {id}/{epoch_id}: Epochenmetadaten fehlen oder ungültig."
                        ));
                        continue;
                    }
                };
                if track.validate(&recording).is_err()
                    || track.track_id != *id
                    || track.epoch_id != epoch_id
                {
                    result.issue(format!(
                        "Spur {id}/{epoch_id}: Metadatenidentität stimmt nicht."
                    ));
                    continue;
                }
                if header
                    .as_ref()
                    .is_ok_and(|header| header.kind != track.kind)
                {
                    result.issue(format!(
                        "Spur {id}: Spurkopf und Epochenart widersprechen sich."
                    ));
                }
                if read_json::<Clock>(&base.join("clocks").join(format!("{}.json", track.clock.id)))
                    .ok()
                    .as_ref()
                    != Some(&track.clock)
                {
                    result.issue(format!(
                        "Spur {id}/{epoch_id}: Zeitabbildung fehlt oder stimmt nicht."
                    ));
                }
                result.tracks.push(track.clone());
                let names = entries(&dir, MAX_SEGMENTS.saturating_mul(3) + 512)?;
                let mut accepted = std::collections::HashSet::new();
                for name in &names {
                    if !name.ends_with(".segment.json") {
                        continue;
                    }
                    if result.segments.len() >= MAX_SEGMENTS {
                        return Err(OriginalError::Limit);
                    }
                    let segment: Segment = match read_json(&dir.join(name)) {
                        Ok(segment) => segment,
                        Err(_) => {
                            result.issue(format!("{id}/{epoch_id}: ungültiger Segmentbeleg."));
                            continue;
                        }
                    };
                    if segment.validate(&recording, &track).is_err()
                        || segment.receipt_name() != *name
                        || verify(
                            &dir.join(&segment.file_name),
                            segment.byte_length,
                            &segment.sha256,
                        )
                        .is_err()
                    {
                        result.issue(format!(
                            "{id}/{epoch_id}: Segmentgröße, Hash oder Zuordnung nicht bestätigt."
                        ));
                        continue;
                    }
                    accepted.insert(segment.file_name.clone());
                    result.segments.push(segment);
                }
                for name in names {
                    if (name.ends_with(".wav") || name.ends_with(".mp4"))
                        && !accepted.contains(&name)
                    {
                        if result.uncommitted.len() < 128 {
                            result.uncommitted.push(format!("{id}/{epoch_id}/{name}"));
                        }
                        result.issue(format!("{id}/{epoch_id}: Mediendatei ohne gültigen Speicherbeleg, unverändert erhalten."));
                    }
                }
            }
        }
        result
            .segments
            .sort_by_key(|s| (s.track_id, s.epoch_id, s.sequence));
        let mut coverage = std::collections::HashMap::new();
        let mut timing_issues = Vec::new();
        for segment in &result.segments {
            let (next, end) = coverage
                .entry((segment.track_id, segment.epoch_id))
                .or_insert((0, None));
            if segment.sequence != *next && timing_issues.len() < 128 {
                timing_issues.push(format!(
                    "Spur {}: Segmentlücke oder doppelte Sequenz.",
                    segment.track_id
                ));
            }
            if end.is_some_and(|end: u64| {
                end.abs_diff(segment.media_start_us)
                    > if segment.sample_count.is_some() {
                        100
                    } else {
                        100_000
                    }
            }) && timing_issues.len() < 128
            {
                timing_issues.push(format!(
                    "Spur {}: Zeitlücke oder Überlappung.",
                    segment.track_id
                ));
            }
            *next = segment.sequence + 1;
            *end = Some(segment.media_start_us + segment.media_duration_us);
        }
        for track in &result.tracks {
            if !coverage.contains_key(&(track.track_id, track.epoch_id))
                && timing_issues.len() < 128
            {
                timing_issues.push(format!(
                    "Spur {}: keine bestätigten Segmente.",
                    track.track_id
                ));
            }
        }
        for issue in timing_issues {
            result.issue(issue);
        }
        self.check_completion(&base, &mut result);
        Ok(result)
    }
}
fn pending_path(path: &Path) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(OriginalError::Invalid)?;
    Ok(path.with_file_name(format!("{name}.pending.json")))
}
pub(crate) fn entries(parent: &Path, limit: usize) -> Result<Vec<String>> {
    ordinary(parent, true)?;
    let mut result = Vec::new();
    for entry in io(fs::read_dir(parent))? {
        if result.len() >= limit {
            return Err(OriginalError::Limit);
        }
        let name = io(entry)?
            .file_name()
            .into_string()
            .map_err(|_| OriginalError::Invalid)?;
        result.push(name);
    }
    result.sort();
    Ok(result)
}
fn private_directory(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    io(builder.create(path))?;
    ordinary(path, true)
}
pub(crate) fn ordinary(path: &Path, directory: bool) -> Result<()> {
    let metadata = io(fs::symlink_metadata(path))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(OriginalError::Storage);
        }
    }
    if metadata.file_type().is_symlink()
        || (directory && !metadata.is_dir())
        || (!directory && !metadata.is_file())
    {
        return Err(OriginalError::Storage);
    }
    Ok(())
}
pub(crate) fn sync_directory(path: &Path) -> Result<()> {
    ordinary(path, true)?;
    #[cfg(unix)]
    io(File::open(path).and_then(|file| file.sync_all()))?;
    Ok(())
}
pub(crate) fn hash_file(file: &mut File) -> Result<(u64, String)> {
    io(file.seek(SeekFrom::Start(0)))?;
    let mut hash = Sha256::new();
    let mut count = 0;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = io(file.read(&mut buffer))?;
        if read == 0 {
            break;
        }
        count += read as u64;
        if count > MAX_SEGMENT_BYTES {
            return Err(OriginalError::Limit);
        }
        hash.update(&buffer[..read]);
    }
    Ok((count, format!("{:x}", hash.finalize())))
}
pub(crate) fn verify(path: &Path, bytes: u64, hash: &str) -> Result<()> {
    ordinary(path, false)?;
    let mut file = io(File::open(path))?;
    if io(file.metadata())?.len() != bytes || hash_file(&mut file)? != (bytes, hash.into()) {
        return Err(OriginalError::Checksum);
    }
    Ok(())
}
pub(crate) fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Result<T> {
    serde_json::from_slice(&read_json_bytes(path)?).map_err(|_| OriginalError::Invalid)
}

// The caller holds the recording or layout lock and has checked the old value.
pub(crate) fn replace_recording(base: &Path, recording: &Recording) -> Result<()> {
    let path = base.join("recording.json");
    let data = serde_json::to_vec(recording).map_err(|_| OriginalError::Invalid)?;
    let mut temporary = io(NamedTempFile::new_in(base))?;
    io(temporary.write_all(&data))?;
    io(temporary.as_file().sync_all())?;
    let published = temporary.persist(&path).map_err(|_| OriginalError::Storage)?;
    io(published.sync_all())?;
    sync_directory(base)?;
    if read_json::<Recording>(&path)? != *recording {
        return Err(OriginalError::Conflict);
    }
    Ok(())
}
/// The same bounded bytes can be hashed and decoded without reopening a file
/// between those operations. No allocation follows an untrusted file length.
pub(crate) fn read_json_bytes(path: &Path) -> Result<Vec<u8>> {
    if let Some(parent) = path.parent() {
        ordinary(parent, true)?;
    }
    ordinary(path, false)?;
    let file = io(File::open(path))?;
    if io(file.metadata())?.len() > MAX_JSON as u64 {
        return Err(OriginalError::Limit);
    }
    let mut data = Vec::new();
    io(file.take((MAX_JSON + 1) as u64).read_to_end(&mut data))?;
    if data.len() > MAX_JSON {
        return Err(OriginalError::Limit);
    }
    Ok(data)
}
pub(crate) fn immutable_json(parent: &Path, name: &str, value: &impl Serialize) -> Result<()> {
    ordinary(parent, true)?;
    let data = serde_json::to_vec(value).map_err(|_| OriginalError::Invalid)?;
    if data.len() > MAX_JSON {
        return Err(OriginalError::Limit);
    }
    let final_path = parent.join(name);
    if final_path
        .try_exists()
        .map_err(|_| OriginalError::Storage)?
    {
        let stored: serde_json::Value = read_json(&final_path)?;
        return if stored
            == serde_json::from_slice::<serde_json::Value>(&data)
                .map_err(|_| OriginalError::Invalid)?
        {
            Ok(())
        } else {
            Err(OriginalError::Conflict)
        };
    }
    let mut temporary = io(tempfile::Builder::new()
        .prefix(".uncommitted-meta-")
        .tempfile_in(parent))?;
    temporary.disable_cleanup(true);
    io(temporary.write_all(&data))?;
    io(temporary.as_file().sync_all())?;
    let duplicate = match temporary.persist_noclobber(&final_path) {
        Ok(file) => {
            io(file.sync_all())?;
            drop(file);
            None
        }
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            Some(error.file.into_temp_path())
        }
        Err(_) => return Err(OriginalError::Storage),
    };
    sync_directory(parent)?;
    let stored: serde_json::Value = read_json(&final_path)?;
    if stored
        != serde_json::from_slice::<serde_json::Value>(&data).map_err(|_| OriginalError::Invalid)?
    {
        return Err(OriginalError::Checksum);
    }
    if let Some(path) = duplicate {
        let _ = fs::remove_file(&path);
    }
    Ok(())
}
