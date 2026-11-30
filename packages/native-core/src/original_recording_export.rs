//! One participant's media and known original metadata under one exclusive
//! source lease. No session membership claim, transfer ACK or retirement.
use super::export_io as output;
use super::*;
use OriginalError as Error;
use std::sync::atomic::AtomicBool;
#[path = "original_recording_export_metadata.rs"]
mod metadata;
const FINGERPRINT_DOMAIN: &str = "localtake-recording-export-v2";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingExportStage {
    SourceVerified,
    MediaSynced,
    MediaPublished,
    MetadataSynced,
    MetadataPublished,
    ManifestSynced,
    ManifestPublished,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportFile {
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetadataCopy {
    pub path: String,
    pub output: ExportFile,
    pub valid: bool,
    pub issue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsed: Option<StructuredMetadata>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordingExportManifest {
    pub format_version: u8,
    pub scope: String,
    pub fingerprint: String,
    pub report: Report,
    pub source_complete: bool,
    pub metadata_verified: bool,
    pub session_membership_verified: bool,
    pub uncommitted_copied: bool,
    pub retirement_allowed: bool,
    pub metadata_policy: String,
    pub audio_timeline: Option<ExportFile>,
    pub video_timeline: Option<ExportFile>,
    pub media: Vec<ExportFile>,
    pub metadata: Vec<MetadataCopy>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingExport {
    pub directory: PathBuf,
    pub manifest: RecordingExportManifest,
}
fn fingerprint(report: &Report, metadata: &[MetadataCopy]) -> Result<String> {
    Ok(output::encode(&(FINGERPRINT_DOMAIN, report, metadata), std::io::sink())?.1)
}
/// Only callers holding the participant's exclusive source lease may build or
/// consume this plan. Session export additionally owns the roster and all other
/// expected participant leases until its final verification has returned.
pub(super) struct RecordingPlan {
    pub(super) report: Report,
    pub(super) copies: Vec<MetadataCopy>,
    pub(super) fingerprint: String,
    pub(super) bytes: u64,
}
pub(super) fn plan(a: &Archive, report: Report, cancel: &AtomicBool) -> Result<RecordingPlan> {
    let copies = metadata::plan(a, &report, cancel)?;
    let (bytes, fingerprint) =
        output::encode(&(FINGERPRINT_DOMAIN, &report, &copies), std::io::sink())?;
    Ok(RecordingPlan {
        report,
        copies,
        fingerprint,
        bytes,
    })
}
pub(super) fn verify_package(result: &RecordingExport, cancel: &AtomicBool) -> Result<()> {
    let root = &result.directory;
    let m = &result.manifest;
    for file in &m.media {
        verify_file(root, file, output::MEDIA, cancel)?;
    }
    for file in m.audio_timeline.iter().chain(m.video_timeline.iter()) {
        verify_file(root, file, output::METADATA, cancel)?;
    }
    for entry in &m.metadata {
        verify_file(root, &entry.output, metadata::AUX_LIMIT, cancel)?;
    }
    let path = root.join("recording-export.json");
    ordinary(root, true)?;
    ordinary(&path, false)?;
    if output::hash(&mut io(File::open(path))?, output::METADATA, cancel)?
        != output::encode(m, std::io::sink())?
    {
        return Err(Error::Conflict);
    }
    Ok(())
}
fn directory(parent: &Path, name: &str) -> Result<PathBuf> {
    ordinary(parent, true)?;
    let path = parent.join(name);
    match fs::create_dir(&path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(_) => return Err(Error::Storage),
    }
    ordinary(&path, true)?;
    sync_directory(parent)?;
    Ok(path)
}
fn package_file(root: &Path, file: &str) -> Result<PathBuf> {
    let parts: Vec<_> = file.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|p| {
            p.is_empty()
                || *p == "."
                || *p == ".."
                || p.len() > 255
                || !p
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
    {
        return Err(Error::Invalid);
    }
    ordinary(root, true)?;
    let parent = root.join(parts[0]);
    ordinary(&parent, true)?;
    let path = parent.join(parts[1]);
    ordinary(&path, false)?;
    Ok(path)
}
fn verify_file(root: &Path, file: &ExportFile, limit: u64, cancel: &AtomicBool) -> Result<()> {
    if output::hash(
        &mut io(File::open(package_file(root, &file.file)?))?,
        limit,
        cancel,
    )? != (file.bytes, file.sha256.clone())
    {
        return Err(Error::Conflict);
    }
    Ok(())
}
fn timeline_file(
    root: &Path,
    child: &Path,
    name: &str,
    timeline: &impl Serialize,
    cancel: &AtomicBool,
) -> Result<ExportFile> {
    let sub = child
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::Invalid)?;
    let (bytes, sha256) = output::encode(timeline, std::io::sink())?;
    let file = ExportFile {
        file: format!("{sub}/{name}"),
        bytes,
        sha256,
    };
    verify_file(root, &file, output::METADATA, cancel)?;
    Ok(file)
}
fn media_progress(progress: &mut impl FnMut(RecordingExportStage), stage: ExportStage) {
    match stage {
        ExportStage::OutputSynced => progress(RecordingExportStage::MediaSynced),
        ExportStage::OutputPublished => progress(RecordingExportStage::MediaPublished),
        _ => (), // Child timelines never announce the combined final commit.
    }
}
impl Archive {
    /// Export the selected participant's confirmed media and known metadata.
    /// This blocking call owns all I/O until return. An existing ordinary target
    /// outside the archive is required; every conflict and original is retained.
    pub fn export_recording(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
        progress: impl FnMut(RecordingExportStage),
    ) -> Result<RecordingExport> {
        output::check(cancel)?;
        self.participant(recording, participant, false)?;
        let _source = self.recording_lease(recording, participant, true)?;
        let report = self.scan(recording, participant)?;
        if report.segments.is_empty() {
            return Err(Error::Empty);
        }
        self.export_recording_snapshot(
            plan(self, report, cancel)?,
            destination,
            cancel,
            false,
            progress,
        )
    }
    pub(super) fn export_recording_snapshot(
        &self,
        plan: RecordingPlan,
        destination: &Path,
        cancel: &AtomicBool,
        allow_empty: bool,
        mut progress: impl FnMut(RecordingExportStage),
    ) -> Result<RecordingExport> {
        output::check(cancel)?;
        let RecordingPlan {
            report,
            copies,
            fingerprint,
            ..
        } = plan;
        let recording = report.recording.recording_id;
        let participant = report.recording.participant_id;
        if report.segments.is_empty() && !allow_empty {
            return Err(Error::Empty);
        }
        ordinary(destination, true)?;
        let destination = io(fs::canonicalize(destination))?;
        if destination.starts_with(&self.root) {
            return Err(Error::Invalid);
        }
        progress(RecordingExportStage::SourceVerified);
        output::check(cancel)?;
        let directory = directory(&destination, &format!("recording-{fingerprint}"))?;
        let lock = directory.join("export.lock");
        if lock.try_exists().map_err(|_| Error::Storage)? {
            ordinary(&lock, false)?;
        }
        let lease = io(OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock))?;
        lease.try_lock().map_err(|_| Error::Busy)?;
        let mut media = Vec::new();
        let audio_timeline = if report.segments.iter().any(|s| s.sample_count.is_some()) {
            let audio =
                self.export_audio_snapshot(report.clone(), &directory, cancel, |stage| {
                    media_progress(&mut progress, stage)
                })?;
            let name = audio
                .directory
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or(Error::Invalid)?;
            media.extend(audio.timeline.outputs.iter().map(|o| ExportFile {
                file: format!("{name}/{}", o.file),
                bytes: o.bytes,
                sha256: o.sha256.clone(),
            }));
            Some(timeline_file(
                &directory,
                &audio.directory,
                "audio-timeline.json",
                &audio.timeline,
                cancel,
            )?)
        } else {
            None
        };
        let video_timeline = if report.segments.iter().any(|s| s.frame_count.is_some()) {
            let video =
                self.export_video_snapshot(report.clone(), &directory, cancel, |stage| {
                    media_progress(&mut progress, stage)
                })?;
            let name = video
                .directory
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or(Error::Invalid)?;
            media.extend(video.timeline.outputs.iter().map(|o| ExportFile {
                file: format!("{name}/{}", o.file),
                bytes: o.bytes,
                sha256: o.sha256.clone(),
            }));
            Some(timeline_file(
                &directory,
                &video.directory,
                "video-timeline.json",
                &video.timeline,
                cancel,
            )?)
        } else {
            None
        };
        if media.is_empty() && !allow_empty {
            return Err(Error::Empty);
        }
        self::directory(&directory, "metadata")?;
        for entry in &copies {
            metadata::copy(
                self,
                &report.recording,
                entry,
                &directory,
                cancel,
                &mut progress,
            )?;
        }
        let current = self.scan(recording, participant)?;
        let current_metadata = metadata::plan(self, &current, cancel)?;
        if self::fingerprint(&current, &current_metadata)? != fingerprint {
            return Err(Error::Conflict);
        }
        // Recheck all derived files after both media scopes and metadata. A
        // later edit of the first scope cannot obtain the combined marker.
        for file in &media {
            verify_file(&directory, file, output::MEDIA, cancel)?;
        }
        for file in audio_timeline.iter().chain(video_timeline.iter()) {
            verify_file(&directory, file, output::METADATA, cancel)?;
        }
        for entry in &copies {
            verify_file(&directory, &entry.output, metadata::AUX_LIMIT, cancel)?;
        }
        let metadata_verified = copies.iter().all(|m| m.valid);
        let manifest = RecordingExportManifest {
            format_version: 2, scope: "recording".into(), fingerprint,
            source_complete: report.complete && report.coverage_verified && metadata_verified,
            metadata_verified, session_membership_verified: false, uncommitted_copied: false,
            retirement_allowed: false,
            metadata_policy: "byte-exact recording, track/epoch, committed segment receipts, completion, canonical clock/event JSON; schema-checked clock/event/completion data within 64 KiB and 64 collection levels also parsed inline, without common clock/latency calibration; no internal staging, transfer receipts or session roster".into(),
            report, audio_timeline, video_timeline, media, metadata: copies,
        };
        let mut marker = output::temporary(&directory)?;
        let expected = output::encode(&manifest, marker.as_file_mut())?;
        io(marker.as_file().sync_all())?;
        if output::hash(marker.as_file_mut(), output::METADATA, cancel)? != expected {
            return Err(Error::Checksum);
        }
        progress(RecordingExportStage::ManifestSynced);
        output::check(cancel)?;
        output::publish(
            marker,
            &directory,
            "recording-export.json",
            &expected,
            output::METADATA,
            &AtomicBool::new(false),
        )?;
        progress(RecordingExportStage::ManifestPublished);
        Ok(RecordingExport {
            directory,
            manifest,
        })
    }
}

#[cfg(test)]
#[path = "original_recording_export_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "original_structured_metadata_tests.rs"]
mod structured_tests;
