//! Explicit native-to-Web derived archive. Source originals and the native
//! package remain intact. A Web catalog is the last published file.
use super::*;
use crate::originals::{export_io as output, recording_export};
use serde::de::DeserializeOwned;
use std::{collections::BTreeSet, fs, io::Write, path::PathBuf, sync::atomic::AtomicBool};

/// Stable UI default in a separate native namespace. Explicit CLI paths retain
/// their caller-selected naming; this does not emulate Web's Berlin formatter.
pub fn web_archive_path(recording: &Recording) -> Result<[String; 2]> {
    recording.validate()?;
    if recording.recording_id.is_nil() || recording.participant_id.is_nil() {
        return Err(OriginalError::Invalid);
    }
    let started = chrono::DateTime::parse_from_rfc3339(
        recording
            .session_started_at
            .as_deref()
            .unwrap_or(&recording.created_at),
    )
    .map_err(|_| OriginalError::Invalid)?
    .with_timezone(&chrono::Utc);
    let path = [
        "Native-Archiv".into(),
        format!(
            "Aufnahme-{}-{}",
            started.format("%Y-%m-%d_%H-%M-%S"),
            &recording.recording_id.to_string()[..12]
        ),
    ];
    selector(&path, recording.recording_id)?;
    Ok(path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebArchivePublishStage {
    NativeExported,
    MediaPublished,
    MetadataPublished,
    CatalogSynced,
    CatalogPublished,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArchivePublication {
    pub directory: PathBuf,
    pub native_directory: PathBuf,
    pub check: WebArchiveFileCheck,
    pub source_complete: bool,
    pub retirement_allowed: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimelineOutput {
    file: String,
    track_id: uuid::Uuid,
    epoch_id: uuid::Uuid,
    media_start_us: u64,
    local_start_ms: f64,
    duration_us: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Timeline<'a> {
    format_version: u8,
    recording: &'a Recording,
    complete: bool,
    issues: &'a [String],
    warnings: &'a [String],
    tracks: &'a [Track],
    outputs: Vec<TimelineOutput>,
    note: &'static str,
}
struct Copy {
    source: PathBuf,
    name: String,
    expected: ExportFile,
    metadata: bool,
}
fn encode(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    output::encode(value, &mut bytes)?;
    Ok(bytes)
}
fn child(parent: &Path, name: &str) -> Result<PathBuf> {
    ordinary(parent, true)?;
    let path = parent.join(name);
    match fs::create_dir(&path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(_) => return Err(OriginalError::Storage),
    }
    ordinary(&path, true)?;
    sync_directory(parent)?;
    Ok(path)
}
fn selector(path: &[String; 2], recording: uuid::Uuid) -> Result<()> {
    let room = &path[0];
    let stem = room
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !file_check::component(room)
        || room.contains(['<', '>', '"', '|', '?', '*'])
        || room.ends_with([' ', '.'])
        || ["local", "temp", "localtake", "con", "prn", "aux", "nul"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.as_bytes()[3].is_ascii_digit())
        || !take_name(&path[1])
        || !path[1].ends_with(&recording.to_string()[..12])
    {
        return Err(OriginalError::Invalid);
    }
    Ok(())
}
fn package_file(root: &Path, path: &str) -> Result<PathBuf> {
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() != 2 || !parts.iter().all(|p| name(p)) {
        return Err(OriginalError::Invalid);
    }
    ordinary(root, true)?;
    let parent = root.join(parts[0]);
    ordinary(&parent, true)?;
    let full = parent.join(parts[1]);
    ordinary(&full, false)?;
    Ok(full)
}
fn timeline<T: DeserializeOwned>(root: &Path, file: &ExportFile, cancel: &AtomicBool) -> Result<T> {
    output::check(cancel)?;
    let full = package_file(root, &file.file)?;
    if file.bytes > MAX_JSON || io(fs::metadata(&full))?.len() != file.bytes {
        return Err(OriginalError::Limit);
    }
    let bytes = read_raw(&full, &mut Budget::default())?;
    if format!("{:x}", sha2::Sha256::digest(&bytes)) != file.sha256 {
        return Err(OriginalError::Conflict);
    }
    serde_json::from_slice(&bytes).map_err(|_| OriginalError::Invalid)
}
fn copies(package: &RecordingExport) -> Result<Vec<Copy>> {
    let m = &package.manifest;
    if !m.metadata_verified || m.metadata.iter().any(|f| !f.valid || f.output.bytes == 0) {
        return Err(OriginalError::Unsupported);
    }
    let id = m.report.recording.participant_id;
    let mut out = Vec::new();
    for f in &m.media {
        let source = package_file(&package.directory, &f.file)?;
        let base = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(OriginalError::Invalid)?;
        out.push(Copy {
            source: source.clone(),
            name: format!("{id}.{base}"),
            expected: f.clone(),
            metadata: false,
        });
    }
    for f in &m.metadata {
        out.push(Copy {
            source: package_file(&package.directory, &f.output.file)?,
            name: format!(
                "{id}.native-{}",
                f.output
                    .file
                    .strip_prefix("metadata/")
                    .ok_or(OriginalError::Invalid)?
            ),
            expected: f.output.clone(),
            metadata: true,
        });
    }
    // Preserve native export provenance and both native timing descriptions as
    // additional metadata. The Web timeline below is a separate format adapter.
    for (path, logical) in m
        .audio_timeline
        .iter()
        .map(|f| (f, "audio-timeline"))
        .chain(m.video_timeline.iter().map(|f| (f, "video-timeline")))
    {
        out.push(Copy {
            source: package_file(&package.directory, &path.file)?,
            name: format!("{id}.native-{logical}.json"),
            expected: path.clone(),
            metadata: true,
        });
    }
    let native = package.directory.join("recording-export.json");
    ordinary(&native, false)?;
    let (bytes, sha256) = output::encode(m, std::io::sink())?;
    out.push(Copy {
        source: native,
        name: format!("{id}.native-recording-export.json"),
        expected: ExportFile {
            file: "recording-export.json".into(),
            bytes,
            sha256,
        },
        metadata: true,
    });
    Ok(out)
}
fn web_timeline(package: &RecordingExport, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let m = &package.manifest;
    let mut outputs = Vec::new();
    let mut native_names = BTreeSet::new();
    let id = m.report.recording.participant_id;
    if let Some(file) = &m.audio_timeline {
        let value: AudioTimeline = timeline(&package.directory, file, cancel)?;
        let prefix = file.file.split_once('/').ok_or(OriginalError::Invalid)?.0;
        for f in value.outputs {
            native_names.insert(format!("{prefix}/{}", f.file));
            outputs.push(TimelineOutput {
                file: format!("{id}.{}", f.file),
                track_id: f.track_id,
                epoch_id: f.epoch_id,
                media_start_us: f.media_start_us,
                local_start_ms: f.local_start_ms,
                duration_us: f.duration_us,
            });
        }
    }
    if let Some(file) = &m.video_timeline {
        let value: VideoTimeline = timeline(&package.directory, file, cancel)?;
        let prefix = file.file.split_once('/').ok_or(OriginalError::Invalid)?.0;
        for f in value.outputs {
            native_names.insert(format!("{prefix}/{}", f.file));
            outputs.push(TimelineOutput {
                file: format!("{id}.{}", f.file),
                track_id: f.track_id,
                epoch_id: f.epoch_id,
                media_start_us: f.media_start_us,
                local_start_ms: f.local_start_ms,
                duration_us: f.duration_us,
            });
        }
    }
    if native_names != m.media.iter().map(|f| f.file.clone()).collect()
        || outputs.len() != m.media.len()
    {
        return Err(OriginalError::Conflict);
    }
    encode(&Timeline {
        format_version: 1,
        recording: &m.report.recording,
        complete: m.source_complete,
        issues: &m.report.issues,
        warnings: &m.report.warnings,
        tracks: &m.report.tracks,
        outputs,
        note: "Nativer Export. Original-Zeitstempel und geschätzte Clock-Abbildungen; keine automatische Schnitt-/Driftkorrektur oder physische Kalibrierung. Originale bleiben erhalten.",
    })
}
fn stream(copy: &Copy, parent: &Path, cancel: &AtomicBool) -> Result<Media> {
    ordinary(copy.source.parent().ok_or(OriginalError::Invalid)?, true)?;
    ordinary(&copy.source, false)?;
    let mut source = io(File::open(&copy.source))?;
    let before = io(source.metadata())?;
    if before.len() != copy.expected.bytes {
        return Err(OriginalError::Conflict);
    }
    let mut temporary = output::temporary(parent)?;
    let mut buffer = [0u8; 64 * 1024];
    let mut full = sha2::Sha256::new();
    let mut chunk = sha2::Sha256::new();
    let mut bytes = 0u64;
    let mut chunks = Vec::new();
    loop {
        output::check(cancel)?;
        let limit = (CHUNK - bytes % CHUNK).min(buffer.len() as u64) as usize;
        let n = io(source.read(&mut buffer[..limit]))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > copy.expected.bytes {
            return Err(OriginalError::Conflict);
        }
        full.update(&buffer[..n]);
        chunk.update(&buffer[..n]);
        io(temporary.write_all(&buffer[..n]))?;
        if bytes.is_multiple_of(CHUNK) {
            chunks.push(format!("{:x}", chunk.finalize_reset()));
        }
    }
    if !bytes.is_multiple_of(CHUNK) {
        chunks.push(format!("{:x}", chunk.finalize()));
    }
    if (bytes, format!("{:x}", full.finalize()))
        != (copy.expected.bytes, copy.expected.sha256.clone())
    {
        return Err(OriginalError::Conflict);
    }
    ordinary(&copy.source, false)?;
    for m in [io(source.metadata())?, io(fs::metadata(&copy.source))?] {
        if m.len() != before.len() || io(m.modified())? != io(before.modified())? {
            return Err(OriginalError::Conflict);
        }
    }
    io(temporary.as_file().sync_all())?;
    let expected = (copy.expected.bytes, copy.expected.sha256.clone());
    let limit = if copy.metadata {
        MAX_JSON
    } else {
        output::MEDIA
    };
    if output::hash(temporary.as_file_mut(), limit, cancel)? != expected {
        return Err(OriginalError::Checksum);
    }
    output::publish(temporary, parent, &copy.name, &expected, limit, cancel)?;
    Ok(Media {
        name: copy.name.clone(),
        bytes,
        chunks,
    })
}
fn publish_json(bytes: &[u8], parent: &Path, name: &str, cancel: &AtomicBool) -> Result<()> {
    let mut temporary = output::temporary(parent)?;
    io(temporary.write_all(bytes))?;
    io(temporary.as_file().sync_all())?;
    let expected = (
        bytes.len() as u64,
        format!("{:x}", sha2::Sha256::digest(bytes)),
    );
    if output::hash(temporary.as_file_mut(), MAX_JSON, cancel)? != expected {
        return Err(OriginalError::Checksum);
    }
    output::publish(temporary, parent, name, &expected, MAX_JSON, cancel)
}
fn verify_files(destination: &Archive, c: &Catalog, cancel: &AtomicBool) -> Result<()> {
    for _ in 0..2 {
        for f in &c.files {
            let (take, _) = file_check::directories(destination, &c.path)?;
            file_check::file_hashes(&take.join(&f.name), f.bytes, &f.chunks, CHUNK, cancel)?;
        }
        for f in &c.metadata_files {
            let (_, metadata) = file_check::directories(destination, &c.path)?;
            file_check::file_hashes(
                &metadata.join(&f.file),
                f.bytes,
                std::slice::from_ref(&f.hash),
                f.bytes,
                cancel,
            )?;
        }
    }
    Ok(())
}
impl Archive {
    /// Publish a native participant export in an explicitly selected Web room/
    /// take path. Requires a separate existing destination root. Owns both
    /// archives, the exclusive source participant lease and all blocking I/O
    /// until actual return. No import, transfer ACK or original retirement.
    pub fn export_web_archive(
        &self,
        recording: uuid::Uuid,
        participant: uuid::Uuid,
        destination: &Path,
        path: &[String; 2],
        cancel: &AtomicBool,
        mut progress: impl FnMut(WebArchivePublishStage),
    ) -> Result<WebArchivePublication> {
        output::check(cancel)?;
        selector(path, recording)?;
        ordinary(destination, true)?;
        let destination = io(fs::canonicalize(destination))?;
        if destination.starts_with(&self.root) || self.root.starts_with(&destination) {
            return Err(OriginalError::Invalid);
        }
        self.participant(recording, participant, false)?;
        let _source = self.recording_lease(recording, participant, true)?;
        let plan = recording_export::plan(self, self.scan(recording, participant)?, cancel)?;
        let owner = Archive::open(&destination)?;
        let internal = child(&destination, "localtake")?;
        let cache = child(&internal, "native-exports")?;
        let package = self.export_recording_snapshot(plan, &cache, cancel, false, |_| {})?;
        progress(WebArchivePublishStage::NativeExported);
        output::check(cancel)?;
        recording_export::verify_package(&package, cancel)?;
        let copies = copies(&package)?;
        let timeline = web_timeline(&package, cancel)?;
        let m = &package.manifest;
        let r = &m.report;
        let mut c = Catalog {
            format_version: 1,
            kind: WebCatalogKind::Archive,
            path: path.clone(),
            inventory: Inventory {
                recording: r.recording.clone(),
                tracks: r.tracks.clone(),
                segments: r.segments.clone(),
                complete: m.source_complete,
                coverage_verified: Some(r.coverage_verified),
                issues: r.issues.clone(),
                warnings: r.warnings.clone(),
            },
            fingerprint: "0".repeat(64),
            fingerprint_profile: FingerprintProfile::Canonical,
            files: Vec::new(),
            originals: Vec::new(),
            metadata_files: Vec::new(),
            destination_id: None,
        };
        for s in &r.segments {
            c.originals.push(Original {
                path: format!("tracks/{}/{}/{}", s.track_id, s.epoch_id, s.file_name),
                bytes: s.byte_length,
                hash: s.sha256.clone(),
            });
        }
        for f in &m.metadata {
            c.originals.push(Original {
                path: f.path.clone(),
                bytes: f.output.bytes,
                hash: f.output.sha256.clone(),
            });
        }
        let timeline_name = format!("{participant}.timeline.json");
        c.metadata_files.push(Metadata {
            path: "derived/timeline.json".into(),
            file: timeline_name.clone(),
            bytes: timeline.len() as u64,
            hash: format!("{:x}", sha2::Sha256::digest(&timeline)),
        });
        let mut names = BTreeSet::new();
        let mut metadata_bytes = timeline.len() as u64;
        for f in &copies {
            if !name(&f.name) || !names.insert(f.name.clone()) {
                return Err(OriginalError::Invalid);
            }
            if f.metadata {
                metadata_bytes = metadata_bytes
                    .checked_add(f.expected.bytes)
                    .ok_or(OriginalError::Limit)?;
                if f.expected.bytes > MAX_JSON || metadata_bytes > TOTAL_JSON {
                    return Err(OriginalError::Limit);
                }
                let logical = m
                    .metadata
                    .iter()
                    .find(|entry| entry.output.file == f.expected.file)
                    .map(|entry| entry.path.clone())
                    .unwrap_or_else(|| format!("native/{}", f.name));
                c.metadata_files.push(Metadata {
                    path: logical,
                    file: f.name.clone(),
                    bytes: f.expected.bytes,
                    hash: f.expected.sha256.clone(),
                });
            } else {
                if f.expected.bytes > output::MEDIA {
                    return Err(OriginalError::Limit);
                }
                c.files.push(Media {
                    name: f.name.clone(),
                    bytes: f.expected.bytes,
                    chunks: vec!["0".repeat(64); ((f.expected.bytes - 1) / CHUNK + 1) as usize],
                });
            }
        }
        validate(&c, path, participant, WebCatalogKind::Archive)?;
        c.fingerprint = fingerprint::candidate(&encode(&c)?, cancel)?;
        let room = child(&destination, &path[0])?;
        let take = child(&room, &path[1])?;
        let metadata = child(&take, "metadata")?;
        let catalog_file = format!("{participant}.archive.json");
        let existing = metadata.join(&catalog_file);
        if existing.try_exists().map_err(|_| OriginalError::Storage)? {
            let raw = read_raw(&existing, &mut Budget::default())?;
            let prior: Catalog =
                serde_json::from_slice(&raw).map_err(|_| OriginalError::Conflict)?;
            // A fixed Web participant filename cannot hold two snapshots. Keep
            // the earlier receipt and every referenced output unchanged.
            if prior.fingerprint != c.fingerprint
                || prior.fingerprint_profile != FingerprintProfile::Canonical
            {
                return Err(OriginalError::Conflict);
            }
        }
        for f in &copies {
            file_check::directories(&owner, path)?;
            let actual = stream(f, if f.metadata { &metadata } else { &take }, cancel)?;
            if !f.metadata {
                let entry = c
                    .files
                    .iter_mut()
                    .find(|e| e.name == f.name)
                    .ok_or(OriginalError::Invalid)?;
                *entry = actual;
            }
            progress(if f.metadata {
                WebArchivePublishStage::MetadataPublished
            } else {
                WebArchivePublishStage::MediaPublished
            });
        }
        publish_json(&timeline, &metadata, &timeline_name, cancel)?;
        let raw = encode(&c)?;
        validate(&c, path, participant, WebCatalogKind::Archive)?;
        let mut marker = output::temporary(&metadata)?;
        io(marker.write_all(&raw))?;
        io(marker.as_file().sync_all())?;
        let expected = (
            raw.len() as u64,
            format!("{:x}", sha2::Sha256::digest(&raw)),
        );
        if output::hash(marker.as_file_mut(), MAX_JSON, cancel)? != expected {
            return Err(OriginalError::Checksum);
        }
        progress(WebArchivePublishStage::CatalogSynced);
        output::check(cancel)?;
        recording_export::verify_package(&package, cancel)?;
        verify_files(&owner, &c, cancel)?;
        let current = recording_export::plan(self, self.scan(recording, participant)?, cancel)?;
        if current.fingerprint != m.fingerprint {
            return Err(OriginalError::Conflict);
        }
        file_check::directories(&owner, path)?;
        output::check(cancel)?;
        // Commit has won after this final check. Complete the bounded marker
        // publication and the actual final file join even if cancellation arrives.
        let completed = AtomicBool::new(false);
        output::publish(
            marker,
            &metadata,
            &catalog_file,
            &expected,
            MAX_JSON,
            &completed,
        )?;
        progress(WebArchivePublishStage::CatalogPublished);
        let check = owner.check_web_archive_files(path, &catalog_file, &completed, |_| {})?;
        Ok(WebArchivePublication {
            directory: take,
            native_directory: package.directory,
            source_complete: m.source_complete,
            check,
            retirement_allowed: false,
        })
    }
}

#[cfg(test)]
#[path = "original_web_publish_tests.rs"]
mod tests;
