//! Explicit check of the files listed in a Web archive catalog. This is not an
//! coverage, delivery or original-retirement proof.
use super::*;
use crate::originals::export_io::check;
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebArchiveCheckStage {
    CatalogRead,
    InventoryFingerprintVerified,
    MediaFileVerified,
    MetadataFileVerified,
    RecheckingFiles,
    CatalogRechecked,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArchiveFileCheck {
    pub path: [String; 2],
    pub catalog_file: String,
    pub catalog_sha256: String,
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub declared_inventory_fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint_profile: Option<String>,
    pub declared_complete: bool,
    pub media_files: usize,
    pub media_bytes: u64,
    pub metadata_files: usize,
    pub metadata_bytes: u64,
    pub listed_file_hashes_verified: bool,
    pub inventory_fingerprint_verified: bool,
    pub coverage_verified: bool,
    pub originals_verified: bool,
    pub delivery_verified: bool,
    pub retirement_allowed: bool,
}
pub(super) fn component(s: &str) -> bool {
    !s.is_empty()
        && bounded(s, 255)
        && s != "."
        && s != ".."
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
}
pub(super) fn directories(a: &Archive, path: &[String; 2]) -> Result<(PathBuf, PathBuf)> {
    ordinary(&a.root, true)?;
    let room = a.root.join(&path[0]);
    ordinary(&room, true)?;
    let take = room.join(&path[1]);
    ordinary(&take, true)?;
    let metadata = take.join("metadata");
    ordinary(&metadata, true)?;
    Ok((take, metadata))
}
// Stream one declared file. No allocation depends on the declared file size;
// the same 64 KiB buffer also spans 16 MiB Web media chunk boundaries.
pub(super) fn file_hashes(
    path: &Path,
    bytes: u64,
    chunks: &[String],
    chunk_size: u64,
    cancel: &AtomicBool,
) -> Result<()> {
    check(cancel)?;
    ordinary(path, false)?;
    let mut file = io(File::open(path))?;
    let before = io(file.metadata())?;
    if before.len() != bytes {
        return Err(OriginalError::Checksum);
    }
    let mut buffer = [0u8; 64 * 1024];
    let mut remaining = bytes;
    for expected in chunks {
        let mut left = remaining.min(chunk_size);
        let mut hash = Sha256::new();
        while left > 0 {
            check(cancel)?;
            let n = left.min(buffer.len() as u64) as usize;
            let n = io(file.read(&mut buffer[..n]))?;
            if n == 0 {
                return Err(OriginalError::Checksum);
            }
            hash.update(&buffer[..n]);
            left -= n as u64;
            remaining -= n as u64;
        }
        if format!("{:x}", hash.finalize()) != *expected {
            return Err(OriginalError::Checksum);
        }
    }
    check(cancel)?;
    if remaining != 0 || io(file.read(&mut buffer[..1]))? != 0 {
        return Err(OriginalError::Checksum);
    }
    ordinary(path, false)?;
    let after = io(file.metadata())?;
    let named = io(std::fs::metadata(path))?;
    for m in [&after, &named] {
        if m.len() != before.len() || io(m.modified())? != io(before.modified())? {
            return Err(OriginalError::Conflict);
        }
    }
    check(cancel)
}
impl Archive {
    /// Blocking, read-only check of listed archive outputs against their stored
    /// sizes/hashes, with a second complete file pass and exact catalog reread.
    /// Call on an owned file worker. Results describe observations, are not saved
    /// or cached in discovery, and never authorize import, sending or deletion.
    pub fn check_web_archive_files(
        &self,
        path: &[String; 2],
        catalog_file: &str,
        cancel: &AtomicBool,
        mut progress: impl FnMut(WebArchiveCheckStage),
    ) -> Result<WebArchiveFileCheck> {
        check(cancel)?;
        if !component(&path[0])
            || !take_name(&path[1])
            || ["local", "temp", "localtake"]
                .iter()
                .any(|s| path[0].eq_ignore_ascii_case(s))
        {
            return Err(OriginalError::Invalid);
        }
        let (id, kind) = candidate(catalog_file).ok_or(OriginalError::Invalid)?;
        if kind != WebCatalogKind::Archive {
            return Err(OriginalError::Unsupported);
        }
        let (take, metadata) = directories(self, path)?;
        let catalog_path = metadata.join(catalog_file);
        let mut budget = Budget::default();
        let raw = read_raw(&catalog_path, &mut budget)?;
        check(cancel)?;
        let c: Catalog = serde_json::from_slice(&raw).map_err(|_| OriginalError::Invalid)?;
        let media_bytes = validate(&c, path, id, kind)?;
        let mut metadata_bytes = 0u64;
        let mut names = BTreeSet::new();
        for f in &c.metadata_files {
            check(cancel)?;
            if !names.insert(&f.file) {
                return Err(OriginalError::Invalid);
            }
            metadata_bytes = metadata_bytes
                .checked_add(f.bytes)
                .ok_or(OriginalError::Limit)?;
            if f.bytes > MAX_JSON || metadata_bytes > TOTAL_JSON {
                return Err(OriginalError::Limit);
            }
        }
        progress(WebArchiveCheckStage::CatalogRead);
        let fingerprint = super::fingerprint::candidate(&raw, cancel).map_err(|error| {
            if error == OriginalError::Unsupported {
                OriginalError::Fingerprint
            } else {
                error
            }
        })?;
        if fingerprint != c.fingerprint {
            return Err(OriginalError::Fingerprint);
        }
        progress(WebArchiveCheckStage::InventoryFingerprintVerified);
        // Two bounded-memory passes catch an earlier output changed while a
        // later output was being checked. Foreign writers can still race any
        // observation; the returned report is not a durable snapshot guarantee.
        for pass in 0..2 {
            if pass == 1 {
                progress(WebArchiveCheckStage::RecheckingFiles);
            }
            for f in &c.files {
                directories(self, path)?;
                file_hashes(&take.join(&f.name), f.bytes, &f.chunks, CHUNK, cancel)?;
                if pass == 0 {
                    progress(WebArchiveCheckStage::MediaFileVerified);
                }
            }
            for f in &c.metadata_files {
                directories(self, path)?;
                file_hashes(
                    &metadata.join(&f.file),
                    f.bytes,
                    std::slice::from_ref(&f.hash),
                    f.bytes,
                    cancel,
                )?;
                if pass == 0 {
                    progress(WebArchiveCheckStage::MetadataFileVerified);
                }
            }
        }
        check(cancel)?;
        directories(self, path)?;
        if read_raw(&catalog_path, &mut budget)? != raw {
            return Err(OriginalError::Conflict);
        }
        progress(WebArchiveCheckStage::CatalogRechecked);
        check(cancel)?;
        Ok(WebArchiveFileCheck {
            path: path.clone(),
            catalog_file: catalog_file.to_owned(),
            catalog_sha256: format!("{:x}", Sha256::digest(&raw)),
            recording_id: c.inventory.recording.recording_id,
            participant_id: id,
            declared_inventory_fingerprint: c.fingerprint,
            fingerprint_profile: (c.fingerprint_profile == FingerprintProfile::Canonical)
                .then(|| CANONICAL_PROFILE.to_owned()),
            declared_complete: c.inventory.complete,
            media_files: c.files.len(),
            media_bytes,
            metadata_files: c.metadata_files.len(),
            metadata_bytes,
            listed_file_hashes_verified: true,
            inventory_fingerprint_verified: true,
            coverage_verified: false,
            originals_verified: false,
            delivery_verified: false,
            retirement_allowed: false,
        })
    }
}
