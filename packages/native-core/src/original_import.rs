//! Explicit local import of a complete participant's raw originals. No network
//! ACK, source mutation, session identity change or original retirement.
use super::{export_io as output, *};
use crate::{original_sender::source_path, original_transfer::Entry};
use std::{collections::BTreeMap, sync::atomic::AtomicBool};
#[path = "original_partial_import.rs"]
mod partial;
pub use partial::PartialOriginalImport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginalImportStage {
    SourceVerified,
    FileSynced,
    FilePublished,
    RecheckingSource,
    DestinationVerified,
    ReceiptSynced,
    ReceiptPublished,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalImport {
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub source_fingerprint: String,
    pub manifest_sha256: String,
    pub original_files: usize,
    pub media_files: usize,
    pub metadata_files: usize,
    pub original_bytes: u64,
    pub copied_files: usize,
    pub reused_files: usize,
    pub source_complete: bool,
    pub destination_complete: bool,
    pub original_file_hashes_verified: bool,
    pub receipt: PathBuf,
    pub receipt_sha256: String,
    pub network_delivery_verified: bool,
    pub retirement_allowed: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Receipt<'a> {
    format_version: u8,
    scope: &'static str,
    recording_id: Uuid,
    participant_id: Uuid,
    source_fingerprint: &'a str,
    manifest_sha256: &'a str,
    original_files: usize,
    original_bytes: u64,
    destination_complete: bool,
    original_file_hashes_verified: bool,
    network_delivery_verified: bool,
    retirement_allowed: bool,
}

fn plan(
    a: &Archive,
    recording: Uuid,
    participant: Uuid,
    cancel: &AtomicBool,
) -> Result<recording_export::RecordingPlan> {
    output::check(cancel)?;
    let p = recording_export::plan(a, a.scan(recording, participant)?, cancel)?;
    if !p.report.complete
        || !p.report.coverage_verified
        || !p.report.uncommitted.is_empty()
        || p.copies.iter().any(|m| !m.valid || m.output.bytes == 0)
    {
        return Err(OriginalError::Incomplete);
    }
    if p.report.segments.is_empty() {
        return Err(OriginalError::Empty);
    }
    Ok(p)
}
fn files(p: &recording_export::RecordingPlan, cancel: &AtomicBool) -> Result<Vec<Entry>> {
    let mut result = BTreeMap::new();
    for m in &p.copies {
        if result
            .insert(m.path.clone(), (m.output.bytes, m.output.sha256.clone()))
            .is_some()
        {
            return Err(OriginalError::Conflict);
        }
    }
    for s in &p.report.segments {
        let path = format!("tracks/{}/{}/{}", s.track_id, s.epoch_id, s.file_name);
        if result
            .insert(path, (s.byte_length, s.sha256.clone()))
            .is_some()
        {
            return Err(OriginalError::Conflict);
        }
    }
    let mut bytes = 0u64;
    let mut entries = Vec::new();
    for (path, (count, hash)) in result {
        output::check(cancel)?;
        bytes = bytes
            .checked_add(count)
            .filter(|n| *n <= 1 << 40)
            .ok_or(OriginalError::Limit)?;
        let entry = Entry {
            path,
            bytes: count,
            hash,
        };
        entry.parts(&p.report.recording)?;
        entries.push(entry);
    }
    if entries.len() > 300_000 {
        return Err(OriginalError::Limit);
    }
    // Do not publish a complete participant while other files are still absent.
    entries.sort_by_key(|e| {
        (
            e.path != "recording.json",
            e.path == "completion.json",
            e.path.clone(),
        )
    });
    Ok(entries)
}
fn verify_entry(a: &Archive, r: &Recording, e: &Entry, cancel: &AtomicBool) -> Result<()> {
    let path = source_path(a, r, e)?;
    ordinary(&path, false)?;
    let mut file = io(File::open(&path))?;
    let before = io(file.metadata())?;
    if output::hash(&mut file, e.bytes, cancel)? != (e.bytes, e.hash.clone()) {
        return Err(OriginalError::Checksum);
    }
    ordinary(&path, false)?;
    for after in [io(file.metadata())?, io(fs::metadata(&path))?] {
        if after.len() != before.len() || io(after.modified())? != io(before.modified())? {
            return Err(OriginalError::Conflict);
        }
    }
    output::check(cancel)
}
// Missing target parents are observed without creating them during preflight.
// Existing parents, including dangling redirects, are always checked.
fn target(a: &Archive, r: &Recording, e: &Entry, create: bool) -> Result<Option<PathBuf>> {
    let mut parts = e.parts(r)?;
    let name = parts.pop().ok_or(OriginalError::Invalid)?;
    let mut namespace = vec![
        "local".into(),
        r.recording_id.to_string(),
        r.participant_id.to_string(),
    ];
    namespace.extend(parts);
    ordinary(&a.root, true)?;
    let mut parent = a.root.clone();
    for part in namespace {
        parent.push(part);
        match fs::symlink_metadata(&parent) {
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
                private_directory(&parent)?;
                sync_directory(parent.parent().ok_or(OriginalError::Invalid)?)?;
            }
            Err(_) => return Err(OriginalError::Storage),
        }
        ordinary(&parent, true)?;
    }
    Ok(Some(parent.join(name)))
}
fn existing(a: &Archive, r: &Recording, e: &Entry, cancel: &AtomicBool) -> Result<bool> {
    let Some(path) = target(a, r, e, false)? else {
        return Ok(false);
    };
    match fs::symlink_metadata(&path) {
        Ok(_) => {
            verify_entry(a, r, e, cancel)?;
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(OriginalError::Storage),
    }
}
fn copy(
    source: &Archive,
    destination: &Archive,
    r: &Recording,
    e: &Entry,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(OriginalImportStage),
) -> Result<bool> {
    if existing(destination, r, e, cancel)? {
        return Ok(false);
    }
    output::check(cancel)?;
    let path = source_path(source, r, e)?;
    ordinary(&path, false)?;
    let mut input = io(File::open(path))?;
    let final_path = target(destination, r, e, true)?.ok_or(OriginalError::Storage)?;
    let parent = final_path.parent().ok_or(OriginalError::Invalid)?;
    let mut temporary = io(tempfile::Builder::new()
        .prefix(".pending-original-import-")
        .tempfile_in(parent))?;
    let mut buffer = [0; 64 * 1024];
    let mut count = 0u64;
    let mut hash = Sha256::new();
    loop {
        output::check(cancel)?;
        let n = io(input.read(&mut buffer))?;
        if n == 0 {
            break;
        }
        count = count
            .checked_add(n as u64)
            .filter(|n| *n <= e.bytes)
            .ok_or(OriginalError::Conflict)?;
        io(temporary.write_all(&buffer[..n]))?;
        hash.update(&buffer[..n]);
    }
    let expected = (e.bytes, e.hash.clone());
    if (count, format!("{:x}", hash.finalize())) != expected {
        return Err(OriginalError::Checksum);
    }
    io(temporary.as_file().sync_all())?;
    if output::hash(temporary.as_file_mut(), e.bytes, cancel)? != expected {
        return Err(OriginalError::Checksum);
    }
    progress(OriginalImportStage::FileSynced);
    output::check(cancel)?;
    // Revalidate all named parents immediately before no-replace publication.
    if target(destination, r, e, false)?.as_ref() != Some(&final_path) {
        return Err(OriginalError::Conflict);
    }
    let name = final_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(OriginalError::Invalid)?;
    output::publish(temporary, parent, name, &expected, e.bytes, cancel)?;
    progress(OriginalImportStage::FilePublished);
    Ok(true)
}

impl Archive {
    /// Offline UI adapter. The source/profile are owned by the shared file job;
    /// the second Archive stays on this same thread through actual return.
    #[cfg(feature = "rtc")]
    pub(crate) fn import_originals_into(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
        progress: impl FnMut(OriginalImportStage),
    ) -> Result<OriginalImport> {
        let target = self.import_destination(recording, participant, destination, cancel)?;
        target.import_originals(self, recording, participant, cancel, progress)
    }

    #[cfg(feature = "rtc")]
    fn import_destination(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
    ) -> Result<Archive> {
        output::check(cancel)?;
        if !destination.is_absolute() {
            return Err(OriginalError::Invalid);
        }
        ordinary(destination, true)?;
        let destination = io(fs::canonicalize(destination))?;
        if destination.starts_with(&self.root) || self.root.starts_with(&destination) {
            return Err(OriginalError::Invalid);
        }
        // Resolve the full selected identity again, before opening another root.
        self.participant(recording, participant, false)?;
        Archive::open(destination)
    }

    /// Blocking import from another explicitly opened, disjoint local archive.
    /// Both Archive owners and exclusive participant leases must remain owned
    /// until actual return. Complete supported raw originals only; derived Web
    /// catalogs alone and partial/corrupt originals are never import sources.
    /// No source file, room/profile identity, network receipt or deletion changes.
    pub fn import_originals(
        &self,
        source: &Archive,
        recording: Uuid,
        participant: Uuid,
        cancel: &AtomicBool,
        mut progress: impl FnMut(OriginalImportStage),
    ) -> Result<OriginalImport> {
        use OriginalImportStage as Stage;
        output::check(cancel)?;
        if recording.is_nil()
            || participant.is_nil()
            || self.root.starts_with(&source.root)
            || source.root.starts_with(&self.root)
        {
            return Err(OriginalError::Invalid);
        }
        source.participant(recording, participant, false)?;
        let _source = source.recording_lease(recording, participant, true)?;
        let first = plan(source, recording, participant, cancel)?;
        let r = &first.report.recording;
        let entries = files(&first, cancel)?;
        let manifest_sha256 = output::encode(
            &("localtake-original-import-v1", &first.fingerprint, &entries),
            std::io::sink(),
        )?
        .1;
        let original_bytes = entries.iter().map(|e| e.bytes).sum();
        // Source verification and all existing-file conflicts precede target writes.
        for e in &entries {
            verify_entry(source, r, e, cancel)?;
        }
        for e in &entries {
            existing(self, r, e, cancel)?;
        }
        output::check(cancel)?;
        let _destination = self.recording_lease(recording, participant, true)?;
        progress(Stage::SourceVerified);
        let mut copied = 0;
        for e in &entries {
            copied += usize::from(copy(source, self, r, e, cancel, &mut progress)?);
        }
        progress(Stage::RecheckingSource);
        for a in [source, self] {
            for e in &entries {
                verify_entry(a, r, e, cancel)?;
            }
            if plan(a, recording, participant, cancel)?.fingerprint != first.fingerprint {
                return Err(OriginalError::Conflict);
            }
        }
        progress(Stage::DestinationVerified);
        let directory = self.directory(
            &[
                "local".into(),
                recording.to_string(),
                participant.to_string(),
                "metadata".into(),
                "imports".into(),
            ],
            true,
        )?;
        for parent in directory.ancestors().take(6) {
            sync_directory(parent)?;
        }
        let receipt = Receipt {
            format_version: 1,
            scope: "participant-originals",
            recording_id: recording,
            participant_id: participant,
            source_fingerprint: &first.fingerprint,
            manifest_sha256: &manifest_sha256,
            original_files: entries.len(),
            original_bytes,
            destination_complete: true,
            original_file_hashes_verified: true,
            network_delivery_verified: false,
            retirement_allowed: false,
        };
        let mut temporary = output::temporary(&directory)?;
        let expected = output::encode(&receipt, temporary.as_file_mut())?;
        io(temporary.as_file().sync_all())?;
        if output::hash(temporary.as_file_mut(), output::METADATA, cancel)? != expected {
            return Err(OriginalError::Checksum);
        }
        progress(Stage::ReceiptSynced);
        // Bind both full snapshots again, after progress/cancellation boundaries.
        for a in [source, self] {
            for e in &entries {
                verify_entry(a, r, e, cancel)?;
            }
            if plan(a, recording, participant, cancel)?.fingerprint != first.fingerprint {
                return Err(OriginalError::Conflict);
            }
        }
        output::check(cancel)?;
        let name = format!("{manifest_sha256}.json");
        // Commit has won. Await publication/readback even if late cancel races.
        output::publish(
            temporary,
            &directory,
            &name,
            &expected,
            output::METADATA,
            &AtomicBool::new(false),
        )?;
        progress(Stage::ReceiptPublished);
        Ok(OriginalImport {
            recording_id: recording,
            participant_id: participant,
            source_fingerprint: first.fingerprint,
            manifest_sha256,
            original_files: entries.len(),
            media_files: first.report.segments.len(),
            metadata_files: first.copies.len(),
            original_bytes,
            copied_files: copied,
            reused_files: entries.len() - copied,
            source_complete: true,
            destination_complete: true,
            original_file_hashes_verified: true,
            receipt: directory.join(name),
            receipt_sha256: expected.1,
            network_delivery_verified: false,
            retirement_allowed: false,
        })
    }
}

#[cfg(test)]
#[path = "original_import_tests.rs"]
mod tests;
