//! Explicit binding of a Web snapshot to the selected, still present native
//! originals. No media coverage, import, transfer ACK or deletion authority.
use super::*;
use crate::originals::{export_io::check, recording_export};
use std::{collections::BTreeMap, sync::atomic::AtomicBool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebArchiveOriginalCheckStage {
    ArchiveFiles(WebArchiveCheckStage),
    SourceVerified,
    OriginalFileVerified,
    RecheckingOriginals,
    RecheckingArchive,
    SourceRechecked,
    CatalogBound,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArchiveOriginalCheck {
    pub archive: WebArchiveFileCheck,
    pub source_fingerprint: String,
    pub original_files: usize,
    pub original_media_files: usize,
    pub original_metadata_files: usize,
    pub original_bytes: u64,
    pub source_uncommitted_files: usize,
    pub source_complete: bool,
    pub source_inventory_matches: bool,
    pub original_file_hashes_verified: bool,
    pub coverage_verified: bool,
    pub delivery_verified: bool,
    pub retirement_allowed: bool,
}

type Descriptors = BTreeMap<String, (u64, String)>;

fn projection(mut i: Inventory) -> Result<serde_json::Value> {
    i.tracks.sort_by_key(|t| (t.track_id, t.epoch_id));
    i.segments
        .sort_by_key(|s| (s.track_id, s.epoch_id, s.sequence));
    serde_json::to_value(i).map_err(|_| OriginalError::Invalid)
}

fn expected(plan: &recording_export::RecordingPlan) -> Result<Descriptors> {
    let r = &plan.report;
    if r.segments.is_empty() {
        return Err(OriginalError::Empty);
    }
    if plan.copies.iter().any(|m| !m.valid || m.output.bytes == 0) {
        return Err(OriginalError::Unsupported);
    }
    let mut files = Descriptors::new();
    for s in &r.segments {
        files.insert(
            format!("tracks/{}/{}/{}", s.track_id, s.epoch_id, s.file_name),
            (s.byte_length, s.sha256.clone()),
        );
    }
    for m in &plan.copies {
        if files
            .insert(m.path.clone(), (m.output.bytes, m.output.sha256.clone()))
            .is_some()
        {
            return Err(OriginalError::Conflict);
        }
    }
    Ok(files)
}

impl Archive {
    /// UI worker adapter. Open and retain the selected Web root on this same
    /// actual file thread; alias the existing owner for one canonical root.
    #[cfg(feature = "rtc")]
    pub(crate) fn check_web_archive_originals_at(
        &self,
        recording: Uuid,
        participant: Uuid,
        destination: &Path,
        path: &[String; 2],
        cancel: &AtomicBool,
        progress: impl FnMut(WebArchiveOriginalCheckStage),
    ) -> Result<WebArchiveOriginalCheck> {
        check(cancel)?;
        ordinary(destination, true)?;
        let destination = io(std::fs::canonicalize(destination))?;
        let other = (destination != self.root)
            .then(|| Archive::open(&destination))
            .transpose()?;
        self.check_web_archive_originals(
            recording,
            participant,
            other.as_ref().unwrap_or(self),
            path,
            &format!("{participant}.archive.json"),
            cancel,
            progress,
        )
    }

    /// Blocking observation of a matching native-normalized participant
    /// snapshot. Both Archive owners and the exclusive source participant lease
    /// remain held until return. `web` may be this same Archive. No source paths
    /// supplied by a catalog are opened: the complete allowlisted descriptor set
    /// is rebuilt from the native scan and known metadata first.
    #[allow(clippy::too_many_arguments)]
    pub fn check_web_archive_originals(
        &self,
        recording: Uuid,
        participant: Uuid,
        web: &Archive,
        path: &[String; 2],
        catalog_file: &str,
        cancel: &AtomicBool,
        mut progress: impl FnMut(WebArchiveOriginalCheckStage),
    ) -> Result<WebArchiveOriginalCheck> {
        use WebArchiveOriginalCheckStage as Stage;
        check(cancel)?;
        if recording.is_nil()
            || participant.is_nil()
            || catalog_file != format!("{participant}.archive.json")
            || !file_check::component(&path[0])
            || !take_name(&path[1])
            || ["local", "temp", "localtake"]
                .iter()
                .any(|s| path[0].eq_ignore_ascii_case(s))
        {
            return Err(OriginalError::Invalid);
        }
        let (_, metadata) = file_check::directories(web, path)?;
        let catalog_path = metadata.join(catalog_file);
        let mut budget = Budget::default();
        let raw = read_raw(&catalog_path, &mut budget)?;
        let c: Catalog = serde_json::from_slice(&raw).map_err(|_| OriginalError::Invalid)?;
        validate(&c, path, participant, WebCatalogKind::Archive)?;
        if c.inventory.recording.recording_id != recording {
            return Err(OriginalError::Invalid);
        }
        // Check existence before locking; a typo never creates a source tree.
        self.participant(recording, participant, false)?;
        let _source = self.recording_lease(recording, participant, true)?;
        let first = web.check_web_archive_files(path, catalog_file, cancel, |s| {
            progress(Stage::ArchiveFiles(s));
        })?;
        if first.catalog_sha256 != format!("{:x}", Sha256::digest(&raw)) {
            return Err(OriginalError::Conflict);
        }
        check(cancel)?;
        let plan = recording_export::plan(self, self.scan(recording, participant)?, cancel)?;
        let files = expected(&plan)?;
        let declared: Descriptors = c
            .originals
            .iter()
            .map(|f| (f.path.clone(), (f.bytes, f.hash.clone())))
            .collect();
        let r = &plan.report;
        let source_complete = r.complete && r.coverage_verified;
        let inventory = Inventory {
            recording: r.recording.clone(),
            tracks: r.tracks.clone(),
            segments: r.segments.clone(),
            complete: source_complete,
            coverage_verified: Some(r.coverage_verified),
            issues: r.issues.clone(),
            warnings: r.warnings.clone(),
        };
        if declared.len() != c.originals.len()
            || declared != files
            || projection(c.inventory)? != projection(inventory)?
        {
            return Err(OriginalError::Conflict);
        }
        progress(Stage::SourceVerified);
        let mut original_bytes = 0u64;
        for (bytes, _) in files.values() {
            original_bytes = original_bytes
                .checked_add(*bytes)
                .filter(|n| *n <= JS_INTEGER)
                .ok_or(OriginalError::Limit)?;
        }
        // These are raw file hashes, separately from parsed/validated segments
        // and the fresh native metadata plan. Catalog paths cannot widen scope.
        for pass in 0..2 {
            if pass == 1 {
                progress(Stage::RecheckingOriginals);
            }
            for (path, (bytes, hash)) in &files {
                check(cancel)?;
                let full = crate::original_sender::source_path(
                    self,
                    &r.recording,
                    &crate::original_transfer::Entry {
                        path: path.clone(),
                        bytes: *bytes,
                        hash: hash.clone(),
                    },
                )?;
                file_check::file_hashes(&full, *bytes, std::slice::from_ref(hash), *bytes, cancel)?;
                if pass == 0 {
                    progress(Stage::OriginalFileVerified);
                }
            }
        }
        progress(Stage::RecheckingArchive);
        let archive = web.check_web_archive_files(path, catalog_file, cancel, |s| {
            progress(Stage::ArchiveFiles(s));
        })?;
        if archive.catalog_sha256 != first.catalog_sha256 {
            return Err(OriginalError::Conflict);
        }
        check(cancel)?;
        let current = recording_export::plan(self, self.scan(recording, participant)?, cancel)?;
        if current.fingerprint != plan.fingerprint {
            return Err(OriginalError::Conflict);
        }
        progress(Stage::SourceRechecked);
        check(cancel)?;
        file_check::directories(web, path)?;
        if read_raw(&catalog_path, &mut budget)? != raw {
            return Err(OriginalError::Conflict);
        }
        progress(Stage::CatalogBound);
        check(cancel)?;
        Ok(WebArchiveOriginalCheck {
            archive,
            source_fingerprint: plan.fingerprint,
            original_files: files.len(),
            original_media_files: r.segments.len(),
            original_metadata_files: plan.copies.len(),
            original_bytes,
            source_uncommitted_files: r.uncommitted.len(),
            source_complete,
            source_inventory_matches: true,
            original_file_hashes_verified: true,
            coverage_verified: false,
            delivery_verified: false,
            retirement_allowed: false,
        })
    }
}

#[cfg(test)]
#[path = "original_web_originals_check_tests.rs"]
mod tests;
