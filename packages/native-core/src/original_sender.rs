//! Blocking source side of the existing original protocol. Reads at most one
//! 16-KiB wire block at a time. Receipt persistence never removes originals.
use crate::{
    original_format::TrackHeader,
    original_transfer::Entry,
    originals::{
        Archive, Completion, OriginalError as Error, Recording, Result, entries, hash_file,
        immutable_json, io, ordinary, read_json, verify,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct SendContext {
    pub room_id: Uuid,
    pub source_id: Uuid,
    pub destination_id: Uuid,
}

pub enum Input {
    Discover,
    Start(Uuid),
    Next,
    Control(String),
}
pub enum Output {
    Recordings(Vec<Uuid>),
    Started(Option<Uuid>), // None: this exact inventory has a durable target receipt
    Frame(Option<Frame>),
    Completed(Recording),
    Cancelled,
    Idle,
}
pub enum Frame {
    Control(String),
    Marker(String),
    Bytes(Vec<u8>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendStage {
    SourceVerified,
    BeforeReceipt,
    ReceiptPublished,
}
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Control {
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
    #[serde(rename = "cancel")]
    Cancel { id: Uuid, reason: String },
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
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
struct Stream {
    file: File,
    index: usize,
    offset: u64,
    hash: Sha256,
    began: bool,
}
struct Transfer {
    id: Uuid,
    recording: Recording,
    files: Vec<Entry>,
    receipt: Receipt,
    header: bool,
    page: usize,
    offered: bool,
    acknowledged: usize,
    requested: Option<usize>,
    ended: bool,
    stream: Option<Stream>,
    _lease: File,
}
pub struct Sender {
    archive: Arc<Archive>,
    context: SendContext,
    active: Option<Transfer>,
    retired: Vec<Uuid>,
}
impl Sender {
    pub fn new(archive: Arc<Archive>, context: SendContext) -> Result<Self> {
        if context.source_id == context.destination_id {
            return Err(Error::Invalid);
        }
        Ok(Self {
            archive,
            context,
            active: None,
            retired: Vec::new(),
        })
    }
    pub fn cancel(&mut self) {
        if let Some(active) = self.active.take() {
            if self.retired.len() == 32 {
                self.retired.remove(0);
            }
            self.retired.push(active.id);
        }
    }
    pub fn work(&mut self, input: Input, mut progress: impl FnMut(SendStage)) -> Result<Output> {
        let result = match input {
            Input::Discover => self.discover().map(Output::Recordings),
            Input::Start(recording) => self.start(recording, &mut progress).map(Output::Started),
            Input::Next => self.next(&mut progress).map(Output::Frame),
            Input::Control(text) => self.control(&text, &mut progress),
        };
        if result.is_err() {
            self.cancel();
        }
        result
    }
    fn discover(&self) -> Result<Vec<Uuid>> {
        Ok(self
            .archive
            .catalog()?
            .into_iter()
            .filter_map(|entry| entry.recording)
            .filter(|r| {
                r.room_id == Some(self.context.room_id)
                    && r.participant_id == self.context.source_id
                    && r.purpose.as_deref() != Some("check")
            })
            .map(|r| r.recording_id)
            .collect())
    }
    fn start(
        &mut self,
        recording_id: Uuid,
        progress: &mut impl FnMut(SendStage),
    ) -> Result<Option<Uuid>> {
        if self.active.is_some() {
            return Err(Error::Busy);
        }
        // Do not create a missing source namespace as a side effect of locking.
        self.archive
            .participant(recording_id, self.context.source_id, false)?;
        let lease = self
            .archive
            .recording_lease(recording_id, self.context.source_id, true)?;
        let report = self.archive.scan(recording_id, self.context.source_id)?;
        let recording = report.recording;
        if recording.room_id != Some(self.context.room_id)
            || recording.participant_id != self.context.source_id
            || recording.purpose.as_deref() == Some("check")
        {
            return Err(Error::Invalid);
        }
        if report.segments.is_empty() {
            return Err(Error::Empty);
        }
        let base = self
            .archive
            .participant(recording_id, self.context.source_id, false)?;
        let mut files = Vec::<Entry>::new();
        let mut paths = HashSet::new();
        let mut budget = 0usize;
        let mut total = 0u64;
        let mut add = |path: String| -> Result<(u64, String)> {
            if !paths.insert(path.clone()) {
                return Err(Error::Conflict);
            }
            let probe = Entry {
                path: path.clone(),
                bytes: 1,
                hash: "0".repeat(64),
            };
            let full = source_path(&self.archive, &recording, &probe)?;
            ordinary(&full, false)?;
            let (bytes, hash) = hash_file(&mut io(File::open(full))?)?;
            let entry = Entry { path, bytes, hash };
            entry.parts(&recording)?;
            budget += entry.path.len() + 128;
            total = total.checked_add(bytes).ok_or(Error::Limit)?;
            if files.len() >= 300_000 || budget > 64 * 1024 * 1024 || total > 1 << 40 {
                return Err(Error::Limit);
            }
            let result = (entry.bytes, entry.hash.clone());
            files.push(entry);
            Ok(result)
        };
        add("recording.json".into())?;
        let mut tracks = HashSet::new();
        for track in &report.tracks {
            if tracks.insert(track.track_id) {
                let header: TrackHeader = read_json(
                    &base
                        .join("tracks")
                        .join(track.track_id.to_string())
                        .join("track.json"),
                )?;
                header.validate(track.track_id)?;
                add(format!("tracks/{}/track.json", track.track_id))?;
            }
            add(format!(
                "tracks/{}/{}/epoch.json",
                track.track_id, track.epoch_id
            ))?;
        }
        for area in ["clocks", "events"] {
            let dir = base.join(area);
            if !dir.try_exists().map_err(|_| Error::Storage)? {
                continue;
            }
            ordinary(&dir, true)?;
            for name in entries(&dir, 100_000)? {
                if name
                    .strip_suffix(".json")
                    .and_then(|s| Uuid::parse_str(s).ok().filter(|id| id.to_string() == s))
                    .is_some()
                {
                    add(format!("{area}/{name}"))?;
                }
            }
        }
        for segment in &report.segments {
            let path = format!(
                "tracks/{}/{}/{}",
                segment.track_id, segment.epoch_id, segment.file_name
            );
            let current = add(path)?;
            // scan() and this fresh source read must describe the same bytes.
            if current != (segment.byte_length, segment.sha256.clone()) {
                return Err(Error::Checksum);
            }
            add(format!(
                "tracks/{}/{}/{}",
                segment.track_id,
                segment.epoch_id,
                segment.receipt_name()
            ))?;
        }
        if let Ok(completion) = read_json::<Completion>(&base.join("completion.json")) {
            if completion.recording_id == recording_id
                && completion.participant_id == self.context.source_id
            {
                add("completion.json".into())?;
            }
        }
        let mut digest = Sha256::new();
        for file in &files {
            digest.update((file.path.len() as u32).to_le_bytes());
            digest.update(file.path.as_bytes());
            digest.update(file.bytes.to_le_bytes());
            digest.update(file.hash.as_bytes());
        }
        let receipt = Receipt {
            format_version: 1,
            room_id: self.context.room_id,
            recording_id,
            participant_id: self.context.source_id,
            destination_id: self.context.destination_id,
            manifest_sha256: format!("{:x}", digest.finalize()),
            files: files.len(),
            bytes: total,
            complete: report.complete,
        };
        progress(SendStage::SourceVerified);
        if acknowledged(&base, &receipt)? {
            return Ok(None);
        }
        let id = Uuid::new_v4();
        self.active = Some(Transfer {
            id,
            recording,
            files,
            receipt,
            header: false,
            page: 0,
            offered: false,
            acknowledged: 0,
            requested: None,
            ended: false,
            stream: None,
            _lease: lease,
        });
        Ok(Some(id))
    }
    fn next(&mut self, progress: &mut impl FnMut(SendStage)) -> Result<Option<Frame>> {
        let Some(active) = &mut self.active else {
            return Ok(None);
        };
        if !active.header {
            active.header = true;
            return Ok(Some(Frame::Control(json!({"type":"offer","id":active.id,"recording":active.recording,"count":active.files.len(),"total":active.receipt.bytes,"complete":active.receipt.complete}).to_string())));
        }
        if active.page < active.files.len() {
            let end = (active.page + 8).min(active.files.len());
            let text = json!({"type":"page","id":active.id,"files":active.files[active.page..end]})
                .to_string();
            active.page = end;
            return Ok(Some(Frame::Control(text)));
        }
        if !active.offered {
            active.offered = true;
            return Ok(Some(Frame::Control(
                json!({"type":"offer-end","id":active.id}).to_string(),
            )));
        }
        let Some(stream) = &mut active.stream else {
            return Ok(None);
        };
        if !stream.began {
            stream.began = true;
            return Ok(Some(Frame::Marker(
                json!({"type":"begin","id":active.id,"index":stream.index}).to_string(),
            )));
        }
        let entry = &active.files[stream.index];
        if stream.offset < entry.bytes {
            let mut bytes = vec![0; (entry.bytes - stream.offset).min(16_384) as usize];
            io(stream.file.read_exact(&mut bytes))?;
            stream.offset += bytes.len() as u64;
            stream.hash.update(&bytes);
            return Ok(Some(Frame::Bytes(bytes)));
        }
        let stream = active.stream.take().unwrap();
        if format!("{:x}", stream.hash.finalize()) != entry.hash {
            return Err(Error::Checksum);
        }
        verify(
            &source_path(&self.archive, &active.recording, entry)?,
            entry.bytes,
            &entry.hash,
        )?;
        progress(SendStage::SourceVerified);
        active.ended = true;
        Ok(Some(Frame::Marker(
            json!({"type":"end","id":active.id,"index":stream.index}).to_string(),
        )))
    }
    fn control(&mut self, text: &str, progress: &mut impl FnMut(SendStage)) -> Result<Output> {
        if text.len() > 16_384 {
            return Err(Error::Limit);
        }
        let message: Control = serde_json::from_str(text).map_err(|_| Error::Invalid)?;
        let id = match &message {
            Control::Get { id, .. }
            | Control::Stored { id, .. }
            | Control::Complete { id }
            | Control::Cancel { id, .. } => *id,
        };
        if self.retired.contains(&id) {
            return Ok(Output::Idle);
        }
        let Some(active) = self.active.as_mut() else {
            return Ok(Output::Idle);
        };
        if active.id != id {
            return Ok(Output::Idle);
        }
        if let Control::Cancel { reason, .. } = &message {
            if reason.encode_utf16().count() > 300 {
                return Err(Error::Limit);
            }
            self.cancel();
            return Ok(Output::Cancelled);
        }
        if !active.offered {
            return Err(Error::Invalid);
        }
        match message {
            Control::Get { index, .. } => {
                if index != active.acknowledged
                    || index >= active.files.len()
                    || active.requested.is_some()
                {
                    return Err(Error::Invalid);
                }
                let entry = &active.files[index];
                let path = source_path(&self.archive, &active.recording, entry)?;
                verify(&path, entry.bytes, &entry.hash)?;
                let mut file = io(File::open(path))?;
                if hash_file(&mut file)? != (entry.bytes, entry.hash.clone()) {
                    return Err(Error::Checksum);
                }
                io(file.seek(SeekFrom::Start(0)))?;
                active.requested = Some(index);
                active.ended = false;
                active.stream = Some(Stream {
                    file,
                    index,
                    offset: 0,
                    hash: Sha256::new(),
                    began: false,
                });
                Ok(Output::Idle)
            }
            Control::Stored { index, hash, .. } => {
                if index > active.acknowledged
                    || active
                        .files
                        .get(index)
                        .is_none_or(|entry| entry.hash != hash)
                {
                    return Err(Error::Invalid);
                }
                if index < active.acknowledged {
                    return Ok(Output::Idle);
                }
                if active.requested.is_some() && (!active.ended || active.stream.is_some()) {
                    return Err(Error::Invalid);
                }
                active.acknowledged += 1;
                active.requested = None;
                active.ended = false;
                Ok(Output::Idle)
            }
            Control::Complete { .. } => {
                if active.acknowledged != active.files.len() || active.stream.is_some() {
                    return Err(Error::Invalid);
                }
                progress(SendStage::BeforeReceipt);
                for entry in &active.files {
                    verify(
                        &source_path(&self.archive, &active.recording, entry)?,
                        entry.bytes,
                        &entry.hash,
                    )?;
                }
                let report = self
                    .archive
                    .scan(active.recording.recording_id, self.context.source_id)?;
                if report.recording != active.recording
                    || report.complete != active.receipt.complete
                {
                    return Err(Error::Conflict);
                }
                let directory = self.archive.directory(
                    &[
                        "local".into(),
                        active.recording.recording_id.to_string(),
                        self.context.source_id.to_string(),
                        "metadata".into(),
                        "transfers".into(),
                    ],
                    true,
                )?;
                immutable_json(&directory, &receipt_name(&active.receipt), &active.receipt)?;
                progress(SendStage::ReceiptPublished);
                if read_json::<Receipt>(&directory.join(receipt_name(&active.receipt)))?
                    != active.receipt
                {
                    return Err(Error::Conflict);
                }
                let recording = active.recording.clone();
                self.cancel();
                Ok(Output::Completed(recording))
            }
            Control::Cancel { .. } => unreachable!(),
        }
    }
}
fn acknowledged(base: &Path, receipt: &Receipt) -> Result<bool> {
    let mut directory = base.to_path_buf();
    for component in ["metadata", "transfers"] {
        directory.push(component);
        match fs::symlink_metadata(&directory) {
            Ok(_) => ordinary(&directory, true)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(_) => return Err(Error::Storage),
        }
    }
    let path = directory.join(receipt_name(receipt));
    match fs::symlink_metadata(&path) {
        Ok(_) if read_json::<Receipt>(&path)? == *receipt => Ok(true),
        Ok(_) => Err(Error::Conflict),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Error::Storage),
    }
}
fn receipt_name(receipt: &Receipt) -> String {
    format!(
        "{}-{}.json",
        receipt.destination_id, receipt.manifest_sha256
    )
}
pub(crate) fn source_path(
    archive: &Archive,
    recording: &Recording,
    entry: &Entry,
) -> Result<PathBuf> {
    let mut parts = entry.parts(recording)?;
    let name = parts.pop().ok_or(Error::Invalid)?;
    let mut namespace = vec![
        "local".into(),
        recording.recording_id.to_string(),
        recording.participant_id.to_string(),
    ];
    namespace.extend(parts);
    Ok(archive.directory(&namespace, false)?.join(name))
}
