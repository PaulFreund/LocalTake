//! One bounded historical completion per saved room/participant. This is only
//! a coordinator status handoff, never an archive check or capture instruction.
use super::*;
use crate::{
    file_job::Owned,
    originals::{Archive, OriginalError, SourceState, ordinary},
    recording::TakeStatus,
};
use std::{
    collections::HashSet,
    sync::{Arc, atomic::Ordering},
};
use uuid::Uuid;

const MAX_COMPLETION_BYTES: u64 = 65_536;
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Completion {
    version: u8,
    room_key: String,
    participant_id: Uuid,
    status: TakeStatus,
}
fn terminal(state: SourceState) -> bool {
    matches!(
        state,
        SourceState::Saved | SourceState::Partial | SourceState::Failed
    )
}
fn valid_status(status: &TakeStatus) -> bool {
    !status.recording_id.is_nil()
        && terminal(status.state)
        && status.sources.len() <= 16
        && status
            .sources
            .iter()
            .map(|s| s.track_id)
            .collect::<HashSet<_>>()
            .len()
            == status.sources.len()
        && status.sources.iter().all(|s| {
            !s.track_id.is_nil()
                && terminal(s.state)
                && s.label.encode_utf16().count() <= 120
                && s.saved_seconds.is_finite()
                && s.saved_seconds >= 0.0
                && s.captured_seconds.is_finite()
                && s.captured_seconds >= 0.0
                && s.bytes <= 9_007_199_254_740_991
                && s.segments <= 100_000
                && s.error
                    .as_ref()
                    .is_none_or(|s| s.encode_utf16().count() <= 300)
                && s.warning
                    .as_ref()
                    .is_none_or(|s| s.encode_utf16().count() <= 300)
        })
}
impl Store {
    fn completion_path(&self, room: &SavedRoom) -> Result<PathBuf, Error> {
        room.validate()?;
        if self.load(&room.key())? != *room {
            return Err(Error::IdentityConflict);
        }
        Ok(self
            .directory
            .join("recording-completions")
            .join(format!("{}.json", room.key())))
    }
    fn completion_bytes(&self, path: &Path) -> Result<Vec<u8>, Error> {
        ordinary(path.parent().ok_or(Error::Storage)?, true).map_err(|_| Error::Storage)?;
        ordinary(path, false).map_err(|_| Error::Storage)?;
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(|_| Error::Storage)?
            .take(MAX_COMPLETION_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Error::Storage)?;
        if bytes.len() as u64 > MAX_COMPLETION_BYTES {
            return Err(Error::Storage);
        }
        Ok(bytes)
    }
    fn recording_completion(&self, room: &SavedRoom) -> Result<Option<TakeStatus>, Error> {
        let path = self.completion_path(room)?;
        for (entry, directory) in [
            (path.parent().ok_or(Error::Storage)?, true),
            (path.as_path(), false),
        ] {
            match fs::symlink_metadata(entry) {
                Ok(_) => ordinary(entry, directory).map_err(|_| Error::Storage)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(Error::Storage),
            }
        }
        let completion: Completion =
            serde_json::from_slice(&self.completion_bytes(&path)?).map_err(|_| Error::Storage)?;
        if completion.version != 1
            || completion.room_key != room.key()
            || completion.participant_id != room.credentials.participant_id
            || !valid_status(&completion.status)
        {
            return Err(Error::Storage);
        }
        Ok(Some(completion.status))
    }
    fn save_recording_completion(
        &self,
        room: &SavedRoom,
        status: &TakeStatus,
    ) -> Result<(), Error> {
        if !valid_status(status) {
            return Err(Error::Storage);
        }
        let path = self.completion_path(room)?;
        // Read/validate the predecessor before replacing it. Malformed or
        // conflicting same-take evidence is preserved for explicit inspection.
        let previous = self.recording_completion(room)?;
        let bytes = serde_json::to_vec(&Completion {
            version: 1,
            room_key: room.key(),
            participant_id: room.credentials.participant_id,
            status: status.clone(),
        })
        .map_err(|_| Error::Storage)?;
        if bytes.len() as u64 > MAX_COMPLETION_BYTES {
            return Err(Error::Storage);
        }
        if previous
            .as_ref()
            .is_some_and(|s| s.recording_id == status.recording_id)
        {
            return if self.completion_bytes(&path)? == bytes {
                Ok(())
            } else {
                Err(Error::Storage)
            };
        }
        let parent = path.parent().ok_or(Error::Storage)?;
        private_directory(parent)?;
        ordinary(parent, true).map_err(|_| Error::Storage)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| Error::Storage)?;
        temporary.write_all(&bytes).map_err(|_| Error::Storage)?;
        temporary.as_file().sync_all().map_err(|_| Error::Storage)?;
        let committed = temporary.persist(&path).map_err(|_| Error::Storage)?;
        committed.sync_all().map_err(|_| Error::Storage)?;
        #[cfg(unix)]
        File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|_| Error::Storage)?;
        if self.completion_bytes(&path)? != bytes {
            return Err(Error::Storage);
        }
        Ok(())
    }
    /// The file owner retains profile, identity and optional archive until the
    /// real thread joins, including cancelled waits and Drop. No actor disk I/O.
    pub(crate) async fn recording_completion_io(
        self: &Arc<Self>,
        room: SavedRoom,
        identity: Arc<IdentityLease>,
        archive: Option<Arc<Archive>>,
        status: Option<TakeStatus>,
    ) -> Result<Option<TakeStatus>, Error> {
        let mut job = Owned::spawn_profile(
            self.clone(),
            (identity, archive),
            move |profile, cancelled| {
                if cancelled.load(Ordering::Acquire) {
                    return Err(OriginalError::Cancelled);
                }
                if let Some(status) = status {
                    profile
                        .save_recording_completion(&room, &status)
                        .map_err(|_| OriginalError::Storage)?;
                    Ok(Some(status))
                } else {
                    profile
                        .recording_completion(&room)
                        .map_err(|_| OriginalError::Storage)
                }
            },
        )
        .map_err(|_| Error::RecordingCompletion)?;
        job.wait().await.map_err(|_| Error::RecordingCompletion)
    }
}

#[cfg(test)]
#[path = "store_recording_tests.rs"]
mod tests;
