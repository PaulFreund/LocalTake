//! Blocking, bounded IEEE-F32 audio export. No original retirement, network or
//! capture. The caller owns this operation until it actually returns.
use super::export_io as output;
use super::*;
use crate::original_format::sample_us;
use crate::original_media::wav_header;
use std::sync::atomic::AtomicBool;
#[path = "original_export_plan.rs"]
mod plan;
use OriginalError as Error;

pub use super::export_io::ExportStage as AudioExportStage;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AudioOutput {
    pub file: String,
    pub track_id: Uuid,
    pub epoch_id: Uuid,
    pub sample_start: u64,
    pub sample_count: u64,
    pub media_start_us: u64,
    pub duration_us: u64,
    pub local_start_ms: f64,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AudioTimeline {
    pub format_version: u8,
    pub scope: String,
    pub fingerprint: String,
    pub recording: Recording,
    pub source_complete: bool,
    pub coverage_verified: bool,
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
    pub uncommitted: Vec<String>,
    pub tracks: Vec<Track>,
    pub omitted_tracks: Vec<Uuid>,
    pub auxiliary_copied: bool,
    pub outputs: Vec<AudioOutput>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioExport {
    pub directory: PathBuf,
    pub timeline: AudioTimeline,
}
impl Archive {
    /// Select an existing ordinary destination outside the original archive.
    /// Publish only deterministic derived files, without replacing conflicts.
    /// Cancellation is checked between scan phases and every 64-KiB copy/hash;
    /// an ongoing original scan is awaited, never detached or abandoned.
    pub fn export_audio(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
        progress: impl FnMut(AudioExportStage),
    ) -> Result<AudioExport> {
        output::check(cancel)?;
        self.participant(recording, participant, false)?;
        let _source = self.recording_lease(recording, participant, true)?;
        let report = self.scan(recording, participant)?;
        self.export_audio_snapshot(report, destination, cancel, progress)
    }
    // The combined exporter owns the same exclusive recording lease across
    // both media scopes and metadata. Never expose this bypass publicly.
    pub(super) fn export_audio_snapshot(
        &self,
        report: Report,
        destination: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(AudioExportStage),
    ) -> Result<AudioExport> {
        let recording = report.recording.recording_id;
        let participant = report.recording.participant_id;
        output::check(cancel)?;
        let groups = plan::groups(&report)?;
        if groups.is_empty() {
            return Err(Error::Empty);
        }
        ordinary(destination, true)?;
        let destination = io(fs::canonicalize(destination))?;
        if destination.starts_with(&self.root) {
            return Err(Error::Invalid);
        }
        let fingerprint = output::fingerprint(&report)?;
        progress(AudioExportStage::SourceVerified);
        output::check(cancel)?;
        let directory = destination.join(format!("audio-{fingerprint}"));
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(Error::Storage),
        }
        ordinary(&directory, true)?;
        let lock = directory.join("export.lock");
        if lock.try_exists().map_err(|_| Error::Storage)? {
            ordinary(&lock, false)?;
        }
        let lease = io(OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock))?;
        lease.try_lock().map_err(|_| Error::Busy)?;
        let mut outputs = Vec::with_capacity(groups.len());
        for (index, group) in groups.iter().enumerate() {
            output::check(cancel)?;
            let track = &report.tracks[group.track];
            let name = format!("{}-{}-{:05}.wav", track.track_id, track.epoch_id, index + 1);
            let mut temporary = output::temporary(&directory)?;
            let header = wav_header(
                track.sample_rate.unwrap(),
                track.channels.unwrap(),
                u32::try_from(group.frames).map_err(|_| Error::Limit)?,
            )?;
            io(temporary.write_all(&header))?;
            let mut hash = Sha256::new();
            hash.update(header);
            for index in &group.parts {
                self.export_samples(
                    &report.recording,
                    track,
                    &report.segments[*index],
                    temporary.as_file_mut(),
                    &mut hash,
                    cancel,
                )?;
            }
            io(temporary.as_file().sync_all())?;
            let expected = (
                56 + group.frames * u64::from(track.channels.unwrap()) * 4,
                format!("{:x}", hash.finalize()),
            );
            if output::hash(temporary.as_file_mut(), output::MEDIA, cancel)? != expected {
                return Err(Error::Checksum);
            }
            progress(AudioExportStage::OutputSynced);
            output::publish(
                temporary,
                &directory,
                &name,
                &expected,
                output::MEDIA,
                cancel,
            )?;
            progress(AudioExportStage::OutputPublished);
            outputs.push(AudioOutput {
                file: name,
                track_id: track.track_id,
                epoch_id: track.epoch_id,
                sample_start: group.start,
                sample_count: group.frames,
                media_start_us: sample_us(group.start, track.sample_rate.unwrap())?,
                duration_us: sample_us(group.frames, track.sample_rate.unwrap())?,
                local_start_ms: track.local_start_ms,
                bytes: expected.0,
                sha256: expected.1,
            });
        }
        output::check(cancel)?;
        // A changed snapshot must never receive the earlier snapshot's marker.
        if output::fingerprint(&self.scan(recording, participant)?)? != fingerprint {
            return Err(Error::Conflict);
        }
        let timeline = AudioTimeline {
            format_version: 1,
            auxiliary_copied: false,
            scope: "audio".into(),
            fingerprint,
            recording: report.recording,
            source_complete: report.complete,
            coverage_verified: report.coverage_verified,
            issues: report.issues,
            warnings: report.warnings,
            uncommitted: report.uncommitted,
            omitted_tracks: report
                .tracks
                .iter()
                .filter(|t| t.kind != Kind::Audio)
                .map(|t| t.track_id)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            tracks: report.tracks,
            outputs,
        };
        let mut marker = output::temporary(&directory)?;
        let expected = output::encode(&timeline, marker.as_file_mut())?;
        io(marker.as_file().sync_all())?;
        if output::hash(marker.as_file_mut(), output::METADATA, cancel)? != expected {
            return Err(Error::Checksum);
        }
        progress(AudioExportStage::TimelineSynced);
        output::check(cancel)?;
        // Commit is now a short, awaited, uncancellable publication and
        // verification. A racing late cancel cannot report a committed marker
        // as an uncommitted operation.
        output::publish(
            marker,
            &directory,
            "audio-timeline.json",
            &expected,
            output::METADATA,
            &AtomicBool::new(false),
        )?;
        // Once the final marker is published, report success even if a caller
        // cancels in its completion callback. No destructive rollback.
        progress(AudioExportStage::TimelinePublished);
        Ok(AudioExport {
            directory,
            timeline,
        })
    }
    fn export_samples(
        &self,
        recording: &Recording,
        track: &Track,
        segment: &Segment,
        target: &mut File,
        output_hash: &mut Sha256,
        cancel: &AtomicBool,
    ) -> Result<()> {
        segment.validate(recording, track)?;
        let path = self
            .epoch(recording, track, false)?
            .join(&segment.file_name);
        ordinary(&path, false)?;
        let mut source = io(File::open(path))?;
        let frames =
            u32::try_from(segment.sample_count.ok_or(Error::Invalid)?).map_err(|_| Error::Limit)?;
        let expected = wav_header(track.sample_rate.unwrap(), track.channels.unwrap(), frames)?;
        if io(source.metadata())?.len() != segment.byte_length
            || segment.byte_length
                != 56 + u64::from(frames) * u64::from(track.channels.unwrap()) * 4
        {
            return Err(Error::Checksum);
        }
        let mut header = [0; 56];
        io(source.read_exact(&mut header))?;
        if header != expected {
            return Err(Error::Invalid);
        }
        let mut hash = Sha256::new();
        hash.update(header);
        let mut remaining = segment.byte_length - 56;
        let mut buffer = [0u8; 64 * 1024];
        while remaining > 0 {
            output::check(cancel)?;
            let count = remaining.min(buffer.len() as u64) as usize;
            io(source.read_exact(&mut buffer[..count]))?;
            io(target.write_all(&buffer[..count]))?;
            hash.update(&buffer[..count]);
            output_hash.update(&buffer[..count]);
            remaining -= count as u64;
        }
        let mut extra = [0];
        if io(source.read(&mut extra))? != 0 || format!("{:x}", hash.finalize()) != segment.sha256 {
            return Err(Error::Checksum);
        }
        Ok(())
    }
}
#[cfg(test)]
#[path = "original_export_tests.rs"]
mod tests;
