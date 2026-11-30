//! Receive side of the existing two-channel original protocol. The caller must
//! supply the authenticated current room/source/host IDs and own this blocking
//! receiver on a joined I/O worker. This module opens no network connection.
use crate::{
    original_format::{JS_INTEGER, TrackHeader, bounded},
    originals::{
        Archive, Completion, MAX_SEGMENT_BYTES, OriginalError as Error, Recording, Result, Segment,
        Track, immutable_json, io, ordinary, read_json, sync_directory, verify,
    },
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::{NamedTempFile, TempPath};
use uuid::Uuid;

const MAX_FILES: usize = 300_000;
const MAX_MANIFEST_BYTES: usize = 64 * 1024 * 1024;
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReceiveContext {
    pub room_id: Uuid,
    pub source_id: Uuid,
    pub destination_id: Uuid,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub bytes: u64,
    pub hash: String,
}
impl Entry {
    pub(crate) fn parts(&self, recording: &Recording) -> Result<Vec<String>> {
        if self.path.len() > 200
            || self.bytes > MAX_SEGMENT_BYTES
            || self.hash.len() != 64
            || !self
                .hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(Error::Invalid);
        }
        let parts = self.path.split('/').map(str::to_owned).collect::<Vec<_>>();
        let uuid = |s: &str| Uuid::parse_str(s).ok().filter(|id| id.to_string() == s);
        let aux = parts.len() == 2
            && matches!(parts[0].as_str(), "clocks" | "events")
            && parts[1].strip_suffix(".json").and_then(uuid).is_some();
        let top =
            parts.len() == 1 && matches!(parts[0].as_str(), "recording.json" | "completion.json");
        let mut track_path = false;
        if matches!(parts.len(), 3 | 4)
            && parts[0] == "tracks"
            && uuid(&parts[1]).is_some_and(|id| recording.track_ids.contains(&id))
        {
            track_path = parts.len() == 3 && parts[2] == "track.json";
            if parts.len() == 4 && uuid(&parts[2]).is_some() {
                track_path = parts[3] == "epoch.json" || media_name(&parts[3]);
            }
        }
        if !(aux || top || track_path) || (self.bytes == 0 && !aux) {
            return Err(Error::Invalid);
        }
        let media = self.path.ends_with(".wav") || self.path.ends_with(".mp4");
        if !media && self.bytes > if aux { 1_000_000 } else { 64 * 1024 } {
            return Err(Error::Limit);
        }
        Ok(parts)
    }
}
fn media_name(name: &str) -> bool {
    let stem = [".mp4", ".wav", ".segment.json"]
        .into_iter()
        .find_map(|suffix| name.strip_suffix(suffix));
    let Some((seq, time)) = stem
        .and_then(|s| s.strip_suffix("us"))
        .and_then(|s| s.split_once('_'))
    else {
        return false;
    };
    !seq.is_empty()
        && !time.is_empty()
        && seq.bytes().all(|c| c.is_ascii_digit())
        && time.bytes().all(|c| c.is_ascii_digit())
        && seq.parse::<u32>().is_ok_and(|n| n <= 10_000_000)
        && time.parse::<u64>().is_ok_and(|n| n <= JS_INTEGER)
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    id: Uuid,
    recording: Recording,
    count: usize,
    total: u64,
    complete: bool,
}
#[derive(Deserialize)]
#[serde(tag = "type")]
enum Control {
    #[serde(rename = "offer")]
    Offer {
        #[serde(flatten)]
        offer: Offer,
    },
    #[serde(rename = "page")]
    Page { id: Uuid, files: Vec<Entry> },
    #[serde(rename = "offer-end")]
    End { id: Uuid },
    #[serde(rename = "cancel")]
    Cancel { id: Uuid, reason: String },
}
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Marker {
    #[serde(rename = "begin")]
    Begin { id: Uuid, index: usize },
    #[serde(rename = "end")]
    End { id: Uuid, index: usize },
}
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type")]
pub enum Reply {
    #[serde(rename = "get")]
    Get { id: Uuid, index: usize },
    #[serde(rename = "stored")]
    Stored {
        id: Uuid,
        index: usize,
        hash: String,
    },
    #[serde(rename = "complete")]
    Complete { id: Uuid },
}
impl Reply {
    pub fn needs_advance(&self) -> bool {
        matches!(self, Self::Stored { .. })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiveStage {
    FileSynced,
    FilePublished,
    InventoryPublished,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Receipt {
    format_version: u8,
    room_id: Uuid,
    recording_id: Uuid,
    participant_id: Uuid,
    destination_id: Uuid,
    manifest_sha256: String,
    files: usize,
    bytes: u64,
    complete: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Pending<'a> {
    format_version: u8,
    recording_id: Uuid,
    participant_id: Uuid,
    destination_id: Uuid,
    entry: &'a Entry,
}
struct Incoming {
    entry: Entry,
    file: File,
    path: TempPath,
    journal: PathBuf,
    final_path: PathBuf,
    bytes: u64,
    hash: Sha256,
}
pub struct Receiver {
    archive: Arc<Archive>,
    context: ReceiveContext,
    offer: Option<Offer>,
    files: Vec<Entry>,
    paths: HashSet<String>,
    manifest_bytes: usize,
    ready: bool,
    done: bool,
    index: usize,
    requested: bool,
    incoming: Option<Incoming>,
    lease: Option<File>,
    retired: Vec<Uuid>,
}
impl Receiver {
    /// Explicit opt-in to this archive; neither this constructor nor media
    /// readiness grants permission to receive for a different source/room.
    pub fn new(archive: Arc<Archive>, context: ReceiveContext) -> Result<Self> {
        if context.source_id == context.destination_id {
            return Err(Error::Invalid);
        }
        Ok(Self {
            archive,
            context,
            offer: None,
            files: Vec::new(),
            paths: HashSet::new(),
            manifest_bytes: 0,
            ready: false,
            done: false,
            index: 0,
            requested: false,
            incoming: None,
            lease: None,
            retired: Vec::new(),
        })
    }
    pub fn cancel(&mut self) {
        self.incoming.take();
        self.lease.take();
        self.ready = false;
        self.done = true;
    }
    pub fn control(&mut self, text: &str) -> Result<()> {
        let result = self.control_inner(text);
        if result.is_err() {
            self.cancel();
        }
        result
    }
    fn control_inner(&mut self, text: &str) -> Result<()> {
        if text.len() > 16_384 {
            return Err(Error::Limit);
        }
        let message: Control = serde_json::from_str(text).map_err(|_| Error::Invalid)?;
        match message {
            Control::Offer { offer } => {
                if self.offer.is_some() && !self.done || self.retired.contains(&offer.id) {
                    return Err(Error::Conflict);
                }
                offer.recording.validate()?;
                if offer.recording.room_id != Some(self.context.room_id)
                    || offer.recording.participant_id != self.context.source_id
                    || offer.recording.purpose.as_deref() == Some("check")
                    || offer.count == 0
                    || offer.count > MAX_FILES
                    || offer.total == 0
                    || offer.total > 1 << 40
                {
                    return Err(Error::Invalid);
                }
                if let Some(old) = self.offer.take() {
                    if old.id == offer.id {
                        return Err(Error::Conflict);
                    }
                    if self.retired.len() >= 32 {
                        return Err(Error::Limit);
                    }
                    self.retired.push(old.id);
                }
                self.files.clear();
                self.paths.clear();
                self.manifest_bytes = 0;
                self.index = 0;
                self.ready = false;
                self.done = false;
                self.requested = false;
                self.offer = Some(offer);
            }
            Control::Page { id, files } => {
                let offer = self.offer.as_ref().ok_or(Error::Invalid)?;
                if offer.id != id
                    || self.ready
                    || self.done
                    || files.is_empty()
                    || files.len() > 8
                    || self.files.len() + files.len() > offer.count
                {
                    return Err(Error::Invalid);
                }
                for file in files {
                    file.parts(&offer.recording)?;
                    self.manifest_bytes = self
                        .manifest_bytes
                        .checked_add(file.path.len() + 128)
                        .ok_or(Error::Limit)?;
                    if self.manifest_bytes > MAX_MANIFEST_BYTES
                        || !self.paths.insert(file.path.clone())
                    {
                        return Err(Error::Limit);
                    }
                    self.files.push(file);
                }
            }
            Control::End { id } => {
                let offer = self.offer.as_ref().ok_or(Error::Invalid)?;
                if offer.id != id
                    || self.ready
                    || self.done
                    || self.files.len() != offer.count
                    || self.files.iter().map(|f| f.bytes).sum::<u64>() != offer.total
                    || !self.paths.contains("recording.json")
                {
                    return Err(Error::Invalid);
                }
                self.lease = Some(self.archive.recording_lease(
                    offer.recording.recording_id,
                    offer.recording.participant_id,
                    true,
                )?);
                self.ready = true;
            }
            Control::Cancel { id, reason } => {
                if self.offer.as_ref().map(|o| o.id) != Some(id) || !bounded(&reason, 300) {
                    return Err(Error::Invalid);
                }
                self.cancel();
            }
        }
        Ok(())
    }
    fn path(&self, entry: &Entry, create: bool) -> Result<PathBuf> {
        let recording = &self.offer.as_ref().ok_or(Error::Invalid)?.recording;
        let mut parts = entry.parts(recording)?;
        let name = parts.pop().ok_or(Error::Invalid)?;
        let mut namespace = vec![
            "local".into(),
            recording.recording_id.to_string(),
            recording.participant_id.to_string(),
        ];
        namespace.extend(parts);
        Ok(self.archive.directory(&namespace, create)?.join(name))
    }
    /// One output at a time, so re-ACKing a large inventory cannot build an
    /// unbounded output queue. Call again only after draining a Stored reply.
    pub fn advance(&mut self, mut progress: impl FnMut(ReceiveStage)) -> Result<Option<Reply>> {
        let result = self.advance_inner(&mut progress);
        if result.is_err() {
            self.cancel();
        }
        result
    }
    fn advance_inner(&mut self, mut progress: impl FnMut(ReceiveStage)) -> Result<Option<Reply>> {
        if !self.ready || self.done || self.requested || self.incoming.is_some() {
            return Ok(None);
        }
        let offer = self.offer.as_ref().ok_or(Error::Invalid)?;
        if self.index < self.files.len() {
            let entry = &self.files[self.index];
            let path = self.path(entry, true)?;
            if path.try_exists().map_err(|_| Error::Storage)? {
                verify(&path, entry.bytes, &entry.hash).map_err(|_| Error::Conflict)?;
                let reply = Reply::Stored {
                    id: offer.id,
                    index: self.index,
                    hash: entry.hash.clone(),
                };
                self.index += 1;
                return Ok(Some(reply));
            }
            self.requested = true;
            return Ok(Some(Reply::Get {
                id: offer.id,
                index: self.index,
            }));
        }
        // A persisted receipt alone never suffices for another final ACK.
        // Recheck every offered byte inventory and the recording's semantics.
        let mut digest = Sha256::new();
        for entry in &self.files {
            verify(&self.path(entry, false)?, entry.bytes, &entry.hash)?;
            digest.update((entry.path.len() as u32).to_le_bytes());
            digest.update(entry.path.as_bytes());
            digest.update(entry.bytes.to_le_bytes());
            digest.update(entry.hash.as_bytes());
        }
        let inventory = self
            .archive
            .scan(offer.recording.recording_id, offer.recording.participant_id)?;
        if inventory.recording != offer.recording || offer.complete && !inventory.complete {
            return Err(Error::Invalid);
        }
        let receipt = Receipt {
            format_version: 1,
            room_id: self.context.room_id,
            recording_id: offer.recording.recording_id,
            participant_id: self.context.source_id,
            destination_id: self.context.destination_id,
            manifest_sha256: format!("{:x}", digest.finalize()),
            files: self.files.len(),
            bytes: offer.total,
            complete: inventory.complete,
        };
        let directory = self.archive.directory(
            &[
                "local".into(),
                offer.recording.recording_id.to_string(),
                offer.recording.participant_id.to_string(),
                "metadata".into(),
                "received".into(),
            ],
            true,
        )?;
        immutable_json(
            &directory,
            &format!(
                "{}-{}.json",
                self.context.destination_id, receipt.manifest_sha256
            ),
            &receipt,
        )?;
        progress(ReceiveStage::InventoryPublished);
        self.done = true;
        self.lease.take();
        Ok(Some(Reply::Complete { id: offer.id }))
    }
    pub fn file_marker(
        &mut self,
        text: &str,
        mut progress: impl FnMut(ReceiveStage),
    ) -> Result<Option<Reply>> {
        let result = self.file_marker_inner(text, &mut progress);
        if result.is_err() {
            self.cancel();
        }
        result
    }
    fn file_marker_inner(
        &mut self,
        text: &str,
        mut progress: impl FnMut(ReceiveStage),
    ) -> Result<Option<Reply>> {
        if text.len() > 1024 {
            return Err(Error::Limit);
        }
        let marker: Marker = serde_json::from_str(text).map_err(|_| Error::Invalid)?;
        let (id, index) = match marker {
            Marker::Begin { id, index } | Marker::End { id, index } => (id, index),
        };
        let offer = self.offer.as_ref().ok_or(Error::Invalid)?;
        if offer.id != id || self.index != index || !self.ready || self.done || !self.requested {
            return Err(Error::Invalid);
        }
        match marker {
            Marker::Begin { .. } => {
                if self.incoming.is_some() {
                    return Err(Error::Conflict);
                }
                let entry = self.files.get(index).ok_or(Error::Invalid)?.clone();
                let final_path = self.path(&entry, true)?;
                let dir = final_path.parent().ok_or(Error::Invalid)?;
                let mut temporary = io(tempfile::Builder::new()
                    .prefix(".uncommitted-incoming-")
                    .suffix(".part")
                    .tempfile_in(dir))?;
                temporary.disable_cleanup(true);
                let journal = temporary.path().with_extension("part.pending.json");
                immutable_json(
                    dir,
                    journal
                        .file_name()
                        .and_then(|s| s.to_str())
                        .ok_or(Error::Invalid)?,
                    &Pending {
                        format_version: 1,
                        recording_id: offer.recording.recording_id,
                        participant_id: offer.recording.participant_id,
                        destination_id: self.context.destination_id,
                        entry: &entry,
                    },
                )?;
                let (file, path) = temporary.into_parts();
                self.incoming = Some(Incoming {
                    entry,
                    file,
                    path,
                    journal,
                    final_path,
                    bytes: 0,
                    hash: Sha256::new(),
                });
                Ok(None)
            }
            Marker::End { .. } => {
                let mut incoming = self.incoming.take().ok_or(Error::Invalid)?;
                if incoming.bytes != incoming.entry.bytes
                    || format!("{:x}", incoming.hash.finalize()) != incoming.entry.hash
                {
                    return Err(Error::Checksum);
                }
                io(incoming.file.flush())?;
                io(incoming.file.sync_all())?;
                drop(incoming.file);
                verify(&incoming.path, incoming.entry.bytes, &incoming.entry.hash)?;
                validate_metadata(
                    &self.archive,
                    &offer.recording,
                    &incoming.entry,
                    &incoming.path,
                )?;
                progress(ReceiveStage::FileSynced);
                let duplicate = publish(
                    incoming.path,
                    &incoming.final_path,
                    incoming.entry.bytes,
                    &incoming.entry.hash,
                )?;
                verify(
                    &incoming.final_path,
                    incoming.entry.bytes,
                    &incoming.entry.hash,
                )?;
                progress(ReceiveStage::FilePublished);
                verify(
                    &incoming.final_path,
                    incoming.entry.bytes,
                    &incoming.entry.hash,
                )?;
                // Source bytes and published bytes are now independently read
                // back. Only this verified file may yield Stored on the wire.
                if let Some(path) = duplicate {
                    let _ = fs::remove_file(path);
                }
                let _ = fs::remove_file(incoming.journal);
                self.index += 1;
                self.requested = false;
                Ok(Some(Reply::Stored {
                    id,
                    index,
                    hash: incoming.entry.hash,
                }))
            }
        }
    }
    pub fn bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let result = self.bytes_inner(bytes);
        if result.is_err() {
            self.cancel();
        }
        result
    }
    fn bytes_inner(&mut self, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() || bytes.len() > 16_384 {
            return Err(Error::Limit);
        }
        let incoming = self.incoming.as_mut().ok_or(Error::Invalid)?;
        let count = incoming
            .bytes
            .checked_add(bytes.len() as u64)
            .ok_or(Error::Limit)?;
        if count > incoming.entry.bytes {
            return Err(Error::Limit);
        }
        io(incoming.file.write_all(bytes))?;
        incoming.hash.update(bytes);
        incoming.bytes = count;
        Ok(())
    }
}
fn publish(path: TempPath, destination: &Path, bytes: u64, hash: &str) -> Result<Option<TempPath>> {
    ordinary(path.as_ref(), false)?;
    let file = io(OpenOptions::new().read(true).write(true).open(&path))?;
    let temporary = NamedTempFile::from_parts(file, path);
    let duplicate = match temporary.persist_noclobber(destination) {
        Ok(file) => {
            io(file.sync_all())?;
            drop(file);
            None
        }
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            verify(destination, bytes, hash).map_err(|_| Error::Conflict)?;
            Some(error.file.into_temp_path())
        }
        Err(_) => return Err(Error::Storage),
    };
    sync_directory(destination.parent().ok_or(Error::Invalid)?)?;
    Ok(duplicate)
}
fn validate_metadata(
    archive: &Archive,
    recording: &Recording,
    entry: &Entry,
    path: &Path,
) -> Result<()> {
    let parts = entry.parts(recording)?;
    match parts[0].as_str() {
        "recording.json" => {
            if read_json::<Recording>(path)? != *recording {
                return Err(Error::Conflict);
            }
        }
        "completion.json" => {
            read_json::<Completion>(path)?.validate(recording)?;
        }
        "tracks" => {
            let track_id = Uuid::parse_str(&parts[1]).map_err(|_| Error::Invalid)?;
            if parts.len() == 3 {
                let header: TrackHeader = read_json(path)?;
                header.validate(track_id)?;
            } else if parts[3] == "epoch.json" {
                let track: Track = read_json(path)?;
                track.validate(recording)?;
                if track.track_id != track_id || track.epoch_id.to_string() != parts[2] {
                    return Err(Error::Invalid);
                }
            } else if parts[3].ends_with(".segment.json") {
                let segment: Segment = read_json(path)?;
                let directory = archive.directory(
                    &[
                        "local".into(),
                        recording.recording_id.to_string(),
                        recording.participant_id.to_string(),
                        "tracks".into(),
                        parts[1].clone(),
                        parts[2].clone(),
                    ],
                    false,
                )?;
                let track: Track = read_json(&directory.join("epoch.json"))?;
                segment.validate(recording, &track)?;
                if segment.receipt_name() != parts[3]
                    || segment.track_id != track_id
                    || segment.epoch_id.to_string() != parts[2]
                {
                    return Err(Error::Invalid);
                }
                verify(
                    &directory.join(&segment.file_name),
                    segment.byte_length,
                    &segment.sha256,
                )?;
            }
        }
        _ => (), // Malformed auxiliary files remain byte-exact partial evidence.
    }
    Ok(())
}
