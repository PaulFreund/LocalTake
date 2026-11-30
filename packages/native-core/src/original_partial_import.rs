//! Explicit confirmed subset of a partial participant. The original completion
//! and unconfirmed evidence remain at source; no complete target is announced.
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialOriginalImport {
    #[serde(flatten)]
    pub originals: OriginalImport,
    pub destination_fingerprint: String,
    pub source_issues: Vec<String>,
    pub source_uncommitted: Vec<String>,
    pub source_warnings: Vec<String>,
    pub destination_issues: Vec<String>,
    pub destination_uncommitted: Vec<String>,
    pub destination_warnings: Vec<String>,
    pub completion_copied: bool,
    pub uncommitted_copied: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PartialReceipt<'a> {
    format_version: u8,
    scope: &'static str,
    recording_id: Uuid,
    participant_id: Uuid,
    source_fingerprint: &'a str,
    destination_fingerprint: &'a str,
    manifest_sha256: &'a str,
    original_files: usize,
    original_bytes: u64,
    confirmed_segments: usize,
    source_complete: bool,
    destination_complete: bool,
    original_file_hashes_verified: bool,
    completion_copied: bool,
    uncommitted_copied: bool,
    source_issues: &'a [String],
    source_uncommitted: &'a [String],
    source_warnings: &'a [String],
    destination_issues: &'a [String],
    destination_uncommitted: &'a [String],
    destination_warnings: &'a [String],
    network_delivery_verified: bool,
    retirement_allowed: bool,
}

fn partial_plan(
    a: &Archive,
    recording: Uuid,
    participant: Uuid,
    cancel: &AtomicBool,
) -> Result<recording_export::RecordingPlan> {
    output::check(cancel)?;
    let mut p = recording_export::plan(a, a.scan(recording, participant)?, cancel)?;
    if p.report.complete || p.copies.iter().any(|m| !m.valid || m.output.bytes == 0) {
        return Err(OriginalError::Invalid);
    }
    if p.report.segments.is_empty() {
        return Err(OriginalError::Empty);
    }
    // Scan validates each epoch and accepted receipt. Its track-header errors
    // are otherwise only report notes: this first subset requires valid headers.
    for t in &p.report.tracks {
        let entry = Entry {
            path: format!("tracks/{}/track.json", t.track_id),
            bytes: 1,
            hash: "0".repeat(64),
        };
        let header: crate::original_format::TrackHeader =
            read_json(&source_path(a, &p.report.recording, &entry)?)?;
        header.validate(t.track_id)?;
        if header.kind != t.kind {
            return Err(OriginalError::Invalid);
        }
    }
    // Keep the fingerprint of the entire observed source plan, including its
    // completion evidence. Never import a completion into this partial subset.
    p.copies.retain(|m| m.path != "completion.json");
    Ok(p)
}
fn no_completion(a: &Archive, r: &Recording, cancel: &AtomicBool) -> Result<()> {
    output::check(cancel)?;
    let entry = Entry {
        path: "completion.json".into(),
        bytes: 1,
        hash: "0".repeat(64),
    };
    if let Some(path) = target(a, r, &entry, false)? {
        match fs::symlink_metadata(path) {
            Ok(_) => return Err(OriginalError::Conflict),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(OriginalError::Storage),
        }
    }
    Ok(())
}
fn recheck(
    source: &Archive,
    destination: &Archive,
    first: &recording_export::RecordingPlan,
    entries: &[Entry],
    cancel: &AtomicBool,
) -> Result<recording_export::RecordingPlan> {
    let r = &first.report.recording;
    for a in [source, destination] {
        for e in entries {
            verify_entry(a, r, e, cancel)?;
        }
    }
    let current = partial_plan(source, r.recording_id, r.participant_id, cancel)?;
    if current.fingerprint != first.fingerprint || files(&current, cancel)? != entries {
        return Err(OriginalError::Conflict);
    }
    no_completion(destination, r, cancel)?;
    let target = partial_plan(destination, r.recording_id, r.participant_id, cancel)?;
    // Source notes about unconfirmed bytes need not match the target: those
    // bytes were deliberately left behind. The known copied subset must match.
    if files(&target, cancel)? != entries {
        return Err(OriginalError::Conflict);
    }
    Ok(target)
}

impl Archive {
    #[cfg(feature = "rtc")]
    pub(crate) fn import_partial_originals_into(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
        progress: impl FnMut(OriginalImportStage),
    ) -> Result<PartialOriginalImport> {
        let target = self.import_destination(recording, participant, destination, cancel)?;
        target.import_partial_originals(self, recording, participant, cancel, progress)
    }

    /// Import only confirmed media and supported valid metadata from a partial
    /// participant. Requires both archive owners through actual return. The
    /// completion, corrupt/unconfirmed files and unknown evidence stay at source.
    /// This never weakens import_originals or grants transfer/retirement rights.
    pub fn import_partial_originals(
        &self,
        source: &Archive,
        recording: Uuid,
        participant: Uuid,
        cancel: &AtomicBool,
        mut progress: impl FnMut(OriginalImportStage),
    ) -> Result<PartialOriginalImport> {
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
        let first = partial_plan(source, recording, participant, cancel)?;
        let r = &first.report.recording;
        let entries = files(&first, cancel)?;
        let original_bytes = entries.iter().map(|e| e.bytes).sum();
        let manifest_sha256 = output::encode(
            &(
                "localtake-partial-original-import-v1",
                &first.fingerprint,
                &entries,
            ),
            std::io::sink(),
        )?
        .1;
        for e in &entries {
            verify_entry(source, r, e, cancel)?;
        }
        no_completion(self, r, cancel)?;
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
        let destination = recheck(source, self, &first, &entries, cancel)?;
        progress(Stage::DestinationVerified);
        let directory = self.directory(
            &[
                "local".into(),
                recording.to_string(),
                participant.to_string(),
                "metadata".into(),
                "partial-imports".into(),
            ],
            true,
        )?;
        for parent in directory.ancestors().take(6) {
            sync_directory(parent)?;
        }
        let receipt = PartialReceipt {
            format_version: 1,
            scope: "participant-originals-partial",
            recording_id: recording,
            participant_id: participant,
            source_fingerprint: &first.fingerprint,
            destination_fingerprint: &destination.fingerprint,
            manifest_sha256: &manifest_sha256,
            original_files: entries.len(),
            original_bytes,
            confirmed_segments: first.report.segments.len(),
            source_complete: false,
            destination_complete: false,
            original_file_hashes_verified: true,
            completion_copied: false,
            uncommitted_copied: false,
            source_issues: &first.report.issues,
            source_uncommitted: &first.report.uncommitted,
            source_warnings: &first.report.warnings,
            destination_issues: &destination.report.issues,
            destination_uncommitted: &destination.report.uncommitted,
            destination_warnings: &destination.report.warnings,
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
        if recheck(source, self, &first, &entries, cancel)?.fingerprint != destination.fingerprint {
            return Err(OriginalError::Conflict);
        }
        output::check(cancel)?;
        let name = format!("{manifest_sha256}.json");
        output::publish(
            temporary,
            &directory,
            &name,
            &expected,
            output::METADATA,
            &AtomicBool::new(false),
        )?;
        progress(Stage::ReceiptPublished);
        let originals = OriginalImport {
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
            source_complete: false,
            destination_complete: false,
            original_file_hashes_verified: true,
            receipt: directory.join(name),
            receipt_sha256: expected.1,
            network_delivery_verified: false,
            retirement_allowed: false,
        };
        Ok(PartialOriginalImport {
            originals,
            destination_fingerprint: destination.fingerprint,
            source_issues: first.report.issues,
            source_uncommitted: first.report.uncommitted,
            source_warnings: first.report.warnings,
            destination_issues: destination.report.issues,
            destination_uncommitted: destination.report.uncommitted,
            destination_warnings: destination.report.warnings,
            completion_copied: false,
            uncommitted_copied: false,
        })
    }
}

#[cfg(test)]
#[path = "original_partial_import_tests.rs"]
mod tests;
