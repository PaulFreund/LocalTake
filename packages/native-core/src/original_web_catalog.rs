//! Bounded discovery of the existing Web archive/transfer catalog format.
//! Declarations are not fresh media, fingerprint, delivery or retirement proof.
use crate::original_format::{JS_INTEGER, bounded};
use crate::originals::*;
use crate::originals::{entries, io, ordinary};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};
#[path = "original_web_archive_check.rs"]
mod file_check;
#[path = "original_web_originals_check.rs"]
mod original_check;
pub use original_check::{WebArchiveOriginalCheck, WebArchiveOriginalCheckStage};
#[path = "original_web_publish.rs"]
mod publish;
pub use publish::{WebArchivePublication, WebArchivePublishStage, web_archive_path};
#[path = "original_web_fingerprint.rs"]
pub(super) mod fingerprint;
pub use file_check::{WebArchiveCheckStage, WebArchiveFileCheck};

const MAX_JSON: u64 = 8 * 1024 * 1024;
const TOTAL_JSON: u64 = 16 * 1024 * 1024;
const CHUNK: u64 = 16 * 1024 * 1024;
const CANONICAL_PROFILE: &str = "json-canonical-ordinal-v1";
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum FingerprintProfile {
    #[default]
    #[serde(skip)]
    Legacy,
    #[serde(rename = "json-canonical-ordinal-v1")]
    Canonical,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebCatalogKind {
    Archive,
    Transfer,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArchiveEntry {
    pub path: [String; 2],
    pub catalog_file: String,
    pub participant_id: uuid::Uuid,
    pub kind: WebCatalogKind,
    pub recording: Option<Recording>,
    pub declared_complete: Option<bool>,
    pub declared_coverage_verified: Option<bool>,
    pub declared_fingerprint: Option<String>,
    pub destination_id: Option<uuid::Uuid>,
    pub declared_media_files: usize,
    pub declared_media_bytes: u64,
    pub declared_metadata_files: usize,
    pub issue: Option<String>,
}
#[derive(Clone, Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArchiveCatalog {
    pub entries: Vec<WebArchiveEntry>,
    pub issues: Vec<String>,
    pub limited: bool,
    pub integrity_verified: bool,
    pub fingerprints_verified: bool,
}
impl WebArchiveCatalog {
    fn issue(&mut self, path: &str, error: OriginalError) {
        self.limited |= error == OriginalError::Limit;
        if self.issues.len() < 128 {
            self.issues.push(format!(
                "{path}: Web-Belege nicht vollständig lesbar ({error})."
            ));
        } else {
            self.limited = true;
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Inventory {
    recording: Recording,
    tracks: Vec<Track>,
    segments: Vec<Segment>,
    complete: bool,
    coverage_verified: Option<bool>,
    issues: Vec<String>,
    #[serde(default)]
    warnings: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Media {
    name: String,
    bytes: u64,
    chunks: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Original {
    path: String,
    bytes: u64,
    hash: String,
}
#[derive(Serialize, Deserialize)]
struct Metadata {
    path: String,
    file: String,
    bytes: u64,
    hash: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    format_version: u8,
    #[serde(rename = "type")]
    kind: WebCatalogKind,
    path: [String; 2],
    inventory: Inventory,
    fingerprint: String,
    #[serde(default)]
    fingerprint_profile: FingerprintProfile,
    files: Vec<Media>,
    originals: Vec<Original>,
    #[serde(default)]
    metadata_files: Vec<Metadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    destination_id: Option<uuid::Uuid>,
}
fn hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn name(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.len() <= 255
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn relative(value: &str) -> bool {
    bounded(value, 2048)
        && !value.contains(['\\', ':'])
        && !value.chars().any(char::is_control)
        && value
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}
fn take_name(value: &str) -> bool {
    let b = value.as_bytes();
    if b.len() != 41 || !value.starts_with("Aufnahme-") {
        return false;
    }
    (9..29).all(|i| match i {
        13 | 16 | 22 | 25 | 28 => b[i] == b'-',
        19 => b[i] == b'_',
        _ => b[i].is_ascii_digit(),
    }) && b[29..]
        .iter()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b) || *b == b'-')
}
fn candidate(value: &str) -> Option<(uuid::Uuid, WebCatalogKind)> {
    for (suffix, kind) in [
        (".archive.json", WebCatalogKind::Archive),
        (".transfer.json", WebCatalogKind::Transfer),
    ] {
        if let Some(id) = value.strip_suffix(suffix) {
            let parsed = uuid::Uuid::parse_str(id).ok()?;
            return (!parsed.is_nil() && parsed.to_string() == id).then_some((parsed, kind));
        }
    }
    None
}
fn validate(c: &Catalog, path: &[String; 2], id: uuid::Uuid, kind: WebCatalogKind) -> Result<u64> {
    let i = &c.inventory;
    i.recording.validate()?;
    if c.format_version != 1
        || c.kind != kind
        || c.path != *path
        || i.recording.recording_id.is_nil()
        || i.recording.participant_id != id
        || !hash(&c.fingerprint)
        || i.tracks.len() > 64
        || i.segments.len() > 100_000
        || i.issues.len() > 1000
        || i.warnings.len() > 1000
        || i.issues.iter().chain(&i.warnings).any(|s| !bounded(s, 500))
        || c.files.len() > 1024
        || c.originals.len() > 100_000
        || c.metadata_files.len() > 8192
        || c.destination_id.is_some_and(|id| id.is_nil())
        || (kind == WebCatalogKind::Transfer
            && (c.destination_id.is_none()
                || !c.files.is_empty()
                || !c.originals.is_empty()
                || !c.metadata_files.is_empty()))
    {
        return Err(OriginalError::Invalid);
    }
    let mut tracks = BTreeMap::new();
    for t in &i.tracks {
        t.validate(&i.recording)?;
        if tracks.insert((t.track_id, t.epoch_id), t).is_some() {
            return Err(OriginalError::Invalid);
        }
    }
    let mut segments = std::collections::BTreeSet::new();
    for s in &i.segments {
        s.validate(
            &i.recording,
            tracks
                .get(&(s.track_id, s.epoch_id))
                .ok_or(OriginalError::Invalid)?,
        )?;
        if !segments.insert((s.track_id, s.epoch_id, s.sequence)) {
            return Err(OriginalError::Invalid);
        }
    }
    let mut bytes = 0u64;
    let mut chunks = 0usize;
    let mut names = std::collections::BTreeSet::new();
    for f in &c.files {
        chunks = chunks
            .checked_add(f.chunks.len())
            .ok_or(OriginalError::Limit)?;
        bytes = bytes
            .checked_add(f.bytes)
            .filter(|n| *n <= JS_INTEGER)
            .ok_or(OriginalError::Limit)?;
        if !name(&f.name)
            || !names.insert(&f.name)
            || f.bytes == 0
            || f.bytes > JS_INTEGER
            || chunks > 32768
            || f.chunks.len() as u64 != (f.bytes - 1) / CHUNK + 1
            || f.chunks.iter().any(|h| !hash(h))
        {
            return Err(OriginalError::Invalid);
        }
    }
    for f in &c.originals {
        if !relative(&f.path) || f.bytes == 0 || f.bytes > JS_INTEGER || !hash(&f.hash) {
            return Err(OriginalError::Invalid);
        }
    }
    for f in &c.metadata_files {
        if !relative(&f.path)
            || !name(&f.file)
            || f.bytes == 0
            || f.bytes > JS_INTEGER
            || !hash(&f.hash)
        {
            return Err(OriginalError::Invalid);
        }
    }
    Ok(bytes)
}
#[derive(Default)]
struct Budget {
    bytes: u64,
    exhausted: bool,
}
fn read_raw(path: &Path, budget: &mut Budget) -> Result<Vec<u8>> {
    ordinary(path.parent().ok_or(OriginalError::Invalid)?, true)?;
    ordinary(path, false)?;
    let file = io(File::open(path))?;
    let before = io(file.metadata())?;
    if before.len() > MAX_JSON {
        return Err(OriginalError::Limit);
    }
    if budget
        .bytes
        .checked_add(before.len())
        .is_none_or(|n| n > TOTAL_JSON)
    {
        budget.exhausted = true;
        return Err(OriginalError::Limit);
    }
    let mut raw = Vec::new();
    let mut reader = file.take(MAX_JSON + 1);
    io(reader.read_to_end(&mut raw))?;
    budget.bytes = budget
        .bytes
        .checked_add(raw.len() as u64)
        .ok_or(OriginalError::Limit)?;
    if raw.len() as u64 > MAX_JSON || budget.bytes > TOTAL_JSON {
        budget.exhausted = budget.bytes > TOTAL_JSON;
        return Err(OriginalError::Limit);
    }
    let after = io(reader.get_ref().metadata())?;
    if before.len() != after.len()
        || after.len() != raw.len() as u64
        || io(before.modified())? != io(after.modified())?
    {
        return Err(OriginalError::Conflict);
    }
    Ok(raw)
}
fn read(path: &Path, budget: &mut Budget) -> Result<Catalog> {
    serde_json::from_slice(&read_raw(path, budget)?).map_err(|_| OriginalError::Invalid)
}
fn scan(a: &Archive, out: &mut WebArchiveCatalog) -> Result<()> {
    let mut budget = Budget::default();
    let mut takes = 0usize;
    for room in entries(&a.root, 1024)? {
        if ["local", "temp", "localtake"]
            .iter()
            .any(|s| room.eq_ignore_ascii_case(s))
        {
            continue;
        }
        let room_path = a.root.join(&room);
        let m = io(std::fs::symlink_metadata(&room_path))?;
        if !m.is_dir() && !m.file_type().is_symlink() {
            continue;
        }
        let rooms = ordinary(&room_path, true).and_then(|_| entries(&room_path, 256));
        let names = match rooms {
            Ok(n) => n,
            Err(e) => {
                out.issue(&room, e);
                continue;
            }
        };
        for take in names.into_iter().filter(|s| take_name(s)) {
            takes += 1;
            if takes > 1024 {
                out.issue("Web-Bestandsübersicht", OriginalError::Limit);
                return Ok(());
            }
            let path = [room.clone(), take.clone()];
            let take_path = room_path.join(&take);
            let metadata = take_path.join("metadata");
            if let Err(e) = ordinary(&take_path, true) {
                out.issue(&path.join("/"), e);
                continue;
            }
            match metadata.try_exists() {
                Ok(false) => continue,
                Err(_) => {
                    out.issue(&path.join("/"), OriginalError::Storage);
                    continue;
                }
                _ => {}
            }
            let names = match ordinary(&metadata, true).and_then(|_| entries(&metadata, 1024)) {
                Ok(n) => n,
                Err(e) => {
                    out.issue(&path.join("/"), e);
                    continue;
                }
            };
            for file in names {
                let Some((id, kind)) = candidate(&file) else {
                    continue;
                };
                if out.entries.len() >= 512 {
                    out.issue("Web-Bestandsübersicht", OriginalError::Limit);
                    return Ok(());
                }
                let mut entry = WebArchiveEntry {
                    path: path.clone(),
                    catalog_file: file.clone(),
                    participant_id: id,
                    kind,
                    recording: None,
                    declared_complete: None,
                    declared_coverage_verified: None,
                    declared_fingerprint: None,
                    destination_id: None,
                    declared_media_files: 0,
                    declared_media_bytes: 0,
                    declared_metadata_files: 0,
                    issue: None,
                };
                match read(&metadata.join(&file), &mut budget)
                    .and_then(|c| Ok((validate(&c, &path, id, kind)?, c)))
                {
                    Ok((bytes, c)) => {
                        entry.declared_media_bytes = bytes;
                        entry.declared_media_files = c.files.len();
                        entry.declared_metadata_files = c.metadata_files.len();
                        entry.declared_complete = Some(c.inventory.complete);
                        entry.declared_coverage_verified = c.inventory.coverage_verified;
                        entry.declared_fingerprint = Some(c.fingerprint);
                        entry.destination_id = c.destination_id;
                        entry.recording = Some(c.inventory.recording);
                    }
                    Err(e) => {
                        out.limited |= e == OriginalError::Limit;
                        entry.issue = Some(format!(
                            "Web-Beleg nicht gelesen oder ungültig ({e}); Dateien bleiben erhalten."
                        ));
                    }
                }
                out.entries.push(entry);
                if budget.exhausted {
                    out.issue("Gesamtbudget der Web-Belege", OriginalError::Limit);
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}
impl Archive {
    /// Read catalog metadata only. It never opens listed media/metadata paths,
    /// authorizes deletion, or makes archived exports into original inputs.
    /// Errors are isolated from healthy native originals and remain visible.
    pub fn web_archives(&self) -> WebArchiveCatalog {
        let mut out = WebArchiveCatalog::default();
        if let Err(e) = scan(self, &mut out) {
            out.issue("Web-Bestandsübersicht", e);
        }
        out.entries
            .sort_by(|a, b| (&a.path, &a.catalog_file).cmp(&(&b.path, &b.catalog_file)));
        out
    }
}
