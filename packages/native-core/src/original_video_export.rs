//! Local AVC remux, with bounded source snapshots and deterministic publication.
//! Flat, single-track, microsecond MP4 without edit lists or frame reordering.
use super::export_io as output;
use super::*;
use OriginalError as Error;
use std::sync::atomic::AtomicBool;
#[path = "original_video_color.rs"]
mod color;
#[path = "original_video_index.rs"]
mod index;
pub use super::export_io::ExportStage as VideoExportStage;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VideoOutput {
    pub file: String,
    pub track_id: Uuid,
    pub epoch_id: Uuid,
    pub media_start_us: u64,
    pub duration_us: u64,
    pub frame_count: u32,
    pub local_start_ms: f64,
    pub timescale: u32,
    pub decoder_configuration_sha256: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VideoTimeline {
    pub format_version: u8,
    pub scope: String,
    pub profile: String,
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
    pub outputs: Vec<VideoOutput>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoExport {
    pub directory: PathBuf,
    pub timeline: VideoTimeline,
}
struct Proof {
    hash: [u8; 32],
    size: u32,
    duration: u32,
    key: bool,
}
struct Group {
    writer: mp4::Mp4Writer<NamedTempFile>,
    config: index::Config,
    proofs: Vec<Proof>,
    start: u64,
    duration: u64,
    payload: u64,
}
impl Group {
    fn new(directory: &Path, config: index::Config, start: u64) -> Result<Self> {
        let mut writer = mp4::Mp4Writer::write_start(
            output::temporary(directory)?,
            &mp4::Mp4Config {
                major_brand: "isom".parse().unwrap(),
                minor_version: 512,
                compatible_brands: vec![
                    "isom".parse().unwrap(),
                    "iso2".parse().unwrap(),
                    "avc1".parse().unwrap(),
                    "mp41".parse().unwrap(),
                ],
                timescale: 1_000_000,
            },
        )
        .map_err(|_| Error::Storage)?;
        let mut track = mp4::TrackConfig::from(config.mp4());
        track.timescale = 1_000_000;
        writer.add_track(&track).map_err(|_| Error::Storage)?;
        Ok(Self {
            writer,
            config,
            proofs: Vec::new(),
            start,
            duration: 0,
            payload: 0,
        })
    }
    fn fits(&self, part: &index::Index) -> bool {
        self.config == part.config
            && self.proofs.len() + part.samples.len() <= index::MAX_FRAMES
            && self.payload + part.payload <= index::MAX_PAYLOAD
    }
    fn append(
        &mut self,
        source: &mut File,
        part: &index::Index,
        cancel: &AtomicBool,
    ) -> Result<()> {
        for sample in &part.samples {
            let bytes = index::packet(source, sample, &self.config, cancel)?;
            self.proofs.push(Proof {
                hash: Sha256::digest(&bytes).into(),
                size: sample.size,
                duration: sample.duration,
                key: sample.key,
            });
            self.writer
                .write_sample(
                    1,
                    &mp4::Mp4Sample {
                        start_time: self.duration,
                        duration: sample.duration,
                        rendering_offset: 0,
                        is_sync: sample.key,
                        bytes,
                    },
                )
                .map_err(|_| Error::Storage)?;
            self.duration += u64::from(sample.duration);
            self.payload += u64::from(sample.size);
        }
        Ok(())
    }
    fn finish(
        mut self,
        directory: &Path,
        track: &Track,
        number: usize,
        cancel: &AtomicBool,
        progress: &mut impl FnMut(VideoExportStage),
    ) -> Result<VideoOutput> {
        output::check(cancel)?;
        self.writer.write_end().map_err(|_| Error::Storage)?;
        let mut temporary = self.writer.into_writer();
        color::write(temporary.as_file_mut(), self.config.color, cancel)?;
        io(temporary.as_file().sync_all())?;
        let frames = u32::try_from(self.proofs.len()).map_err(|_| Error::Limit)?;
        // Read the actual written container, timings, sync flags and every AU.
        // This is independent of the muxer's in-memory track tables.
        let checked = index::read(
            temporary.as_file_mut(),
            track,
            frames,
            self.duration,
            cancel,
        )?;
        if checked.config != self.config || checked.payload != self.payload {
            return Err(Error::Checksum);
        }
        for (s, p) in checked.samples.iter().zip(&self.proofs) {
            let bytes = index::packet(temporary.as_file_mut(), s, &checked.config, cancel)?;
            if s.size != p.size
                || s.duration != p.duration
                || s.key != p.key
                || <[u8; 32]>::from(Sha256::digest(&bytes)) != p.hash
            {
                return Err(Error::Checksum);
            }
        }
        let expected = output::hash(temporary.as_file_mut(), 128 * 1024 * 1024, cancel)?;
        progress(VideoExportStage::OutputSynced);
        let file = format!("{}-{}-{:05}.mp4", track.track_id, track.epoch_id, number);
        output::publish(
            temporary,
            directory,
            &file,
            &expected,
            128 * 1024 * 1024,
            cancel,
        )?;
        progress(VideoExportStage::OutputPublished);
        Ok(VideoOutput {
            file,
            track_id: track.track_id,
            epoch_id: track.epoch_id,
            media_start_us: self.start,
            duration_us: self.duration,
            frame_count: frames,
            local_start_ms: track.local_start_ms,
            timescale: 1_000_000,
            decoder_configuration_sha256: self.config.hash(),
            bytes: expected.0,
            sha256: expected.1,
        })
    }
}
fn check_plan(report: &Report) -> Result<()> {
    let mut count = 0usize;
    for t in report.tracks.iter().filter(|t| t.kind != Kind::Audio) {
        t.validate(&report.recording)?;
        let mut prior = None;
        for s in report
            .segments
            .iter()
            .filter(|s| s.track_id == t.track_id && s.epoch_id == t.epoch_id)
        {
            s.validate(&report.recording, t)?;
            count += 1;
            if s.frame_count.unwrap() as usize > index::MAX_FRAMES {
                return Err(Error::Limit);
            }
            if prior.is_some_and(|end| s.media_start_us < end) {
                return Err(Error::Conflict);
            }
            prior = Some(
                s.media_start_us
                    .checked_add(s.media_duration_us)
                    .ok_or(Error::Limit)?,
            );
        }
    }
    if count == 0 {
        return Err(Error::Empty);
    }
    Ok(())
}
impl Archive {
    /// Explicit video/screen-only export. Original clocks and encoded AU bytes
    /// are preserved; output groups start at zero with their original position
    /// in video-timeline.json. No conversion, filler, retirement or networking.
    pub fn export_video(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
        progress: impl FnMut(VideoExportStage),
    ) -> Result<VideoExport> {
        output::check(cancel)?;
        self.participant(recording, participant, false)?;
        let _source = self.recording_lease(recording, participant, true)?;
        let report = self.scan(recording, participant)?;
        self.export_video_snapshot(report, destination, cancel, progress)
    }
    pub(super) fn export_video_snapshot(
        &self,
        report: Report,
        destination: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(VideoExportStage),
    ) -> Result<VideoExport> {
        let recording = report.recording.recording_id;
        let participant = report.recording.participant_id;
        output::check(cancel)?;
        check_plan(&report)?;
        ordinary(destination, true)?;
        let destination = io(fs::canonicalize(destination))?;
        if destination.starts_with(&self.root) {
            return Err(Error::Invalid);
        }
        let fingerprint = output::fingerprint(&report)?;
        progress(VideoExportStage::SourceVerified);
        output::check(cancel)?;
        let directory = destination.join(format!("video-{fingerprint}"));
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
            .open(lock))?;
        lease.try_lock().map_err(|_| Error::Busy)?;
        let mut outputs = Vec::new();
        for track in report.tracks.iter().filter(|t| t.kind != Kind::Audio) {
            let mut group: Option<Group> = None;
            let mut prior: Option<(u32, u64)> = None;
            for segment in report
                .segments
                .iter()
                .filter(|s| s.track_id == track.track_id && s.epoch_id == track.epoch_id)
            {
                output::check(cancel)?;
                // Stream a verified, private on-disk snapshot first. Copying
                // media out of a seekable live source alone would not bind
                // those copied AUs to the receipt's whole-file SHA256.
                let mut snapshot =
                    self.video_snapshot(&report.recording, track, segment, &directory, cancel)?;
                let part = index::read(
                    snapshot.as_file_mut(),
                    track,
                    segment.frame_count.unwrap(),
                    segment.media_duration_us,
                    cancel,
                )?;
                let continuous = prior.is_some_and(|(seq, end)| {
                    seq.checked_add(1) == Some(segment.sequence) && end == segment.media_start_us
                });
                if group
                    .as_ref()
                    .is_some_and(|g| !continuous || !g.fits(&part))
                {
                    outputs.push(group.take().unwrap().finish(
                        &directory,
                        track,
                        outputs.len() + 1,
                        cancel,
                        &mut progress,
                    )?);
                }
                if group.is_none() {
                    group = Some(Group::new(
                        &directory,
                        part.config.clone(),
                        segment.media_start_us,
                    )?);
                }
                group
                    .as_mut()
                    .unwrap()
                    .append(snapshot.as_file_mut(), &part, cancel)?;
                prior = Some((segment.sequence, segment.media_start_us + part.duration));
            }
            if let Some(g) = group {
                outputs.push(g.finish(
                    &directory,
                    track,
                    outputs.len() + 1,
                    cancel,
                    &mut progress,
                )?);
            }
        }
        output::check(cancel)?;
        if output::fingerprint(&self.scan(recording, participant)?)? != fingerprint {
            return Err(Error::Conflict);
        }
        let timeline = VideoTimeline {
            format_version: 1,
            scope: "video".into(),
            profile: "flat-avc-microseconds-no-reordering".into(),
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
                .filter(|t| t.kind == Kind::Audio)
                .map(|t| t.track_id)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            tracks: report.tracks,
            auxiliary_copied: false,
            outputs,
        };
        let mut marker = output::temporary(&directory)?;
        let expected = output::encode(&timeline, marker.as_file_mut())?;
        io(marker.as_file().sync_all())?;
        if output::hash(marker.as_file_mut(), output::METADATA, cancel)? != expected {
            return Err(Error::Checksum);
        }
        progress(VideoExportStage::TimelineSynced);
        output::check(cancel)?;
        output::publish(
            marker,
            &directory,
            "video-timeline.json",
            &expected,
            output::METADATA,
            &AtomicBool::new(false),
        )?;
        progress(VideoExportStage::TimelinePublished);
        Ok(VideoExport {
            directory,
            timeline,
        })
    }
    fn video_snapshot(
        &self,
        r: &Recording,
        t: &Track,
        s: &Segment,
        directory: &Path,
        cancel: &AtomicBool,
    ) -> Result<NamedTempFile> {
        let path = self.epoch(r, t, false)?.join(&s.file_name);
        ordinary(&path, false)?;
        let mut source = io(File::open(path))?;
        if io(source.metadata())?.len() != s.byte_length {
            return Err(Error::Checksum);
        }
        let mut snapshot = io(tempfile::Builder::new()
            .prefix(".pending-video-source-")
            .tempfile_in(directory))?;
        let mut remaining = s.byte_length;
        let mut hash = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        while remaining > 0 {
            output::check(cancel)?;
            let n = remaining.min(buffer.len() as u64) as usize;
            io(source.read_exact(&mut buffer[..n]))?;
            io(snapshot.write_all(&buffer[..n]))?;
            hash.update(&buffer[..n]);
            remaining -= n as u64;
        }
        let mut extra = [0];
        if io(source.read(&mut extra))? != 0 || format!("{:x}", hash.finalize()) != s.sha256 {
            return Err(Error::Checksum);
        }
        Ok(snapshot)
    }
}
#[cfg(test)]
#[path = "original_video_export_tests.rs"]
mod tests;
