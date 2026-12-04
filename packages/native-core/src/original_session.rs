//! Frozen, host-observed membership. A roster is neither a receipt for media
//! nor evidence that all participants delivered or finished their originals.
use crate::originals::*;
use crate::originals::{io, ordinary, read_json, sync_directory};
use crate::{
    RoomState,
    original_format::{JS_INTEGER, bounded, valid_time},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionParticipant {
    pub id: Uuid,
    pub name: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}
/// The existing Web sessionManifestSchema, with stricter identity checks.
/// Optional progress fields can be read, but native observations freeze only
/// membership/names. They do not synthesize duration, status or received bytes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionManifest {
    pub format_version: u8,
    pub recording_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<Uuid>,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    pub participants: Vec<SessionParticipant>,
}
impl SessionManifest {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.format_version != 1
            || self.recording_id.is_nil()
            || self.room_id.is_some_and(|id| id.is_nil())
            || !valid_time(&self.started_at)
            || self
                .room_name
                .as_ref()
                .is_some_and(|s| crate::text(s, 60, false).as_ref().ok() != Some(s))
            || self.duration_ms.is_some_and(|n| !n.is_finite() || n < 0.)
            || !(1..=32).contains(&self.participants.len())
            || self
                .participants
                .iter()
                .map(|p| p.id)
                .collect::<HashSet<_>>()
                .len()
                != self.participants.len()
            || self
                .participants
                .iter()
                .filter(|p| p.role == "host")
                .count()
                > 1
            || self.participants.iter().any(|p| {
                p.id.is_nil()
                    || !bounded(&p.name, 60)
                    || !matches!(p.role.as_str(), "host" | "guest")
                    || p.state.as_ref().is_some_and(|s| {
                        !matches!(
                            s.as_str(),
                            "recording" | "finalizing" | "saved" | "partial" | "failed"
                        )
                    })
                    || p.bytes.is_some_and(|b| b > JS_INTEGER)
            })
        {
            return Err(OriginalError::Invalid);
        }
        Ok(())
    }
    fn matches(&self, state: &RoomState, own: Uuid) -> bool {
        let Some(take) = &state.take else {
            return false;
        };
        let ids: HashSet<_> = self.participants.iter().map(|p| p.id).collect();
        self.recording_id == take.id
            && self.room_id == Some(state.room_id)
            && self.started_at == take.created_at
            && ids.len() == take.participants.len()
            && take.participants.iter().all(|id| ids.contains(id))
            && self
                .participants
                .iter()
                .all(|p| (p.id == own) == (p.role == "host"))
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEntry {
    pub recording_id: Uuid,
    pub manifest: Option<SessionManifest>,
    pub issue: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionStage {
    FileSynced,
    Published,
}

/// This is admission from an already authenticated, current room snapshot.
/// It is not a cryptographic statement about arbitrary locally supplied JSON.
pub(crate) fn admitted(state: &RoomState, own: Uuid) -> Result<bool> {
    if state.peers.len() > 32 {
        return Err(OriginalError::Limit);
    }
    if state.room_id.is_nil()
        || own.is_nil()
        || state
            .peers
            .iter()
            .map(|p| p.id)
            .collect::<HashSet<_>>()
            .len()
            != state.peers.len()
        || state.peers.iter().any(|p| {
            p.id.is_nil()
                || crate::text(&p.name, 60, false).is_err()
                || !matches!(p.role.as_str(), "host" | "guest")
                || p.recording.as_ref().is_some_and(|r| r.state.len() > 32)
        })
        || state.peers.iter().filter(|p| p.role == "host").count() > 1
        || state
            .name
            .as_ref()
            .is_some_and(|s| crate::text(s, 60, false).is_err())
    {
        return Err(OriginalError::Invalid);
    }
    let Some(take) = state
        .take
        .as_ref()
        .filter(|take| matches!(take.phase.as_str(), "recording" | "stopping" | "done"))
    else {
        return Ok(false);
    };
    take.validate_shape().map_err(|_| OriginalError::Invalid)?;
    if !valid_time(&take.created_at) || take.participants.is_empty() {
        return Err(OriginalError::Invalid);
    }
    Ok(state.archive_destination_id == Some(own)
        && state
            .peers
            .iter()
            .any(|p| p.id == own && p.role == "host" && p.connected))
}
impl Archive {
    fn session_directory(&self, id: Uuid, create: bool) -> Result<Option<PathBuf>> {
        if id.is_nil() {
            return Err(OriginalError::Invalid);
        }
        if create {
            return self
                .directory(&["local".into(), id.to_string()], true)
                .map(Some);
        }
        let mut path = self.directory(&[], false)?;
        for component in ["local".to_owned(), id.to_string()] {
            path.push(component);
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(OriginalError::Storage),
                Ok(_) => ordinary(&path, true)?,
            }
        }
        Ok(Some(path))
    }
    /// Read without creating a missing namespace. Malformed evidence is an
    /// error and is never replaced or silently treated as no roster.
    pub fn session(&self, id: Uuid) -> Result<Option<SessionManifest>> {
        let Some(base) = self.session_directory(id, false)? else {
            return Ok(None);
        };
        let path = base.join("session.json");
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(OriginalError::Storage),
            Ok(_) => (),
        }
        let manifest: SessionManifest = read_json(&path)?;
        manifest.validate()?;
        if manifest.recording_id != id {
            return Err(OriginalError::Conflict);
        }
        Ok(Some(manifest))
    }
    /// Persist the first complete host observation, including participants with
    /// no local media. Matching later snapshots preserve names, bytes and mtime.
    pub fn remember_session(
        &self,
        state: &RoomState,
        own: Uuid,
        mut progress: impl FnMut(SessionStage),
    ) -> Result<Option<SessionManifest>> {
        if !admitted(state, own)? {
            return Ok(None);
        }
        let take = state.take.as_ref().ok_or(OriginalError::Invalid)?;
        let base = self
            .session_directory(take.id, true)?
            .ok_or(OriginalError::Storage)?;
        let lock = base.join("session-roster.lock");
        if lock.try_exists().map_err(|_| OriginalError::Storage)? {
            ordinary(&lock, false)?;
        }
        let lease = io(OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock))?;
        lease.try_lock().map_err(crate::originals::lock_error)?;
        if let Some(stored) = self.session(take.id)? {
            return if stored.matches(state, own) {
                Ok(Some(stored))
            } else {
                Err(OriginalError::Conflict)
            };
        }
        let mut participants = Vec::new();
        for id in &take.participants {
            let peer = state
                .peers
                .iter()
                .find(|p| p.id == *id)
                .ok_or(OriginalError::Invalid)?;
            participants.push(SessionParticipant {
                id: *id,
                name: peer.name.clone(),
                role: peer.role.clone(),
                state: None,
                bytes: None,
            });
        }
        participants.sort_by_key(|p| p.id);
        let manifest = SessionManifest {
            format_version: 1,
            recording_id: take.id,
            room_id: Some(state.room_id),
            started_at: take.created_at.clone(),
            room_name: state.name.clone(),
            duration_ms: None,
            participants,
        };
        manifest.validate()?;
        let bytes = serde_json::to_vec(&manifest).map_err(|_| OriginalError::Invalid)?;
        if bytes.len() > 65536 {
            return Err(OriginalError::Limit);
        }
        let mut file = io(tempfile::Builder::new()
            .prefix(".pending-session-roster-")
            .tempfile_in(&base))?;
        io(file.write_all(&bytes))?;
        io(file.as_file().sync_all())?;
        progress(SessionStage::FileSynced);
        let published = match file.persist_noclobber(base.join("session.json")) {
            Ok(file) => file,
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(OriginalError::Conflict);
            }
            Err(_) => return Err(OriginalError::Storage),
        };
        io(published.sync_all())?;
        drop(published);
        sync_directory(&base)?;
        let stored = self.session(take.id)?.ok_or(OriginalError::Storage)?;
        ordinary(&base.join("session.json"), false)?;
        let mut actual = Vec::new();
        io(io(File::open(base.join("session.json")))?
            .take(65537)
            .read_to_end(&mut actual))?;
        if actual != bytes || stored != manifest {
            return Err(OriginalError::Checksum);
        }
        progress(SessionStage::Published);
        Ok(Some(stored))
    }
    /// Bounded metadata discovery; corrupt rosters remain visible by take ID.
    pub fn sessions(&self) -> Result<Vec<SessionEntry>> {
        let root = self.directory(&[], false)?.join("local");
        if !root.try_exists().map_err(|_| OriginalError::Storage)? {
            return Ok(vec![]);
        }
        ordinary(&root, true)?;
        let mut result = Vec::new();
        for name in crate::originals::entries(&root, 1024)? {
            let Ok(id) = Uuid::parse_str(&name) else {
                continue;
            };
            if id.to_string() != name {
                continue;
            }
            match self.session(id) {
                Ok(None)=>continue,
                Ok(Some(manifest))=>result.push(SessionEntry{recording_id:id,manifest:Some(manifest),issue:None}),
                Err(_)=>result.push(SessionEntry{recording_id:id,manifest:None,issue:Some("Sitzungsroster nicht lesbar. Vorhandene Metadaten und Originale bleiben erhalten.".into())}),
            }
            if result.len() > 512 {
                return Err(OriginalError::Limit);
            }
        }
        result.sort_by_key(|s| s.recording_id);
        Ok(result)
    }
}
