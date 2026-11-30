use crate::{Credentials, Endpoint, Error, text};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_IDENTITY_BYTES: u64 = 32_768;
const MAX_ROOMS: usize = 512;

#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "store_recording.rs"]
mod recording_completion;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedRoom {
    pub version: u32,
    pub endpoint: Endpoint,
    pub name: String,
    pub credentials: Credentials,
}
impl SavedRoom {
    pub fn key(&self) -> String {
        Self::key_for(&self.endpoint, self.credentials.room_id)
    }
    fn key_for(endpoint: &Endpoint, room_id: uuid::Uuid) -> String {
        format!(
            "{:x}-{}",
            Sha256::digest(endpoint.as_str().as_bytes()),
            room_id
        )
    }
    fn validate(&self) -> Result<(), Error> {
        if self.version != 1
            || text(&self.name, 60, false).map_err(|_| Error::Storage)? != self.name
        {
            return Err(Error::Storage);
        }
        self.credentials.validate().map_err(|_| Error::Storage)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct RoomEntry {
    pub key: String,
    pub name: String,
    pub server: String,
    pub room_id: uuid::Uuid,
}

#[derive(Default)]
pub struct RoomCatalog {
    pub rooms: Vec<RoomEntry>,
    pub unreadable: usize,
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ArchiveChoice {
    version: u8,
    directory: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    location: Option<ArchiveLocation>,
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ArchiveLocation {
    AppPrivate,
}

pub struct Store {
    directory: PathBuf,
    locks: PathBuf,
    _profile_lease: File,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    app_private_archive: Option<PathBuf>,
}

pub(crate) struct IdentityLease {
    _file: File,
}

impl Store {
    /// Bind a single OS-resolved app-owned originals root without selecting or
    /// creating it. Only an explicit Archive command remembers this location.
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub fn with_app_private_archive(mut self, directory: impl AsRef<Path>) -> Result<Self, Error> {
        let directory = directory.as_ref();
        let text = directory.to_str().ok_or(Error::Storage)?;
        if !directory.is_absolute()
            || text.len() > 4096
            || text.contains('\0')
            || directory.components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir | std::path::Component::CurDir
                )
            })
        {
            return Err(Error::Storage);
        }
        self.app_private_archive = Some(directory.to_owned());
        Ok(self)
    }

    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn validate_archive_selection(&self, directory: Option<&Path>) -> Result<(), Error> {
        if self
            .app_private_archive
            .as_ref()
            .is_some_and(|root| directory.is_some_and(|directory| directory != root))
        {
            return Err(Error::Storage);
        }
        if self.app_private_archive.is_some() {
            if let Some(directory) = directory {
                crate::originals::ordinary(directory, true).map_err(|_| Error::Storage)?;
                if fs::canonicalize(directory).map_err(|_| Error::Storage)? != directory {
                    return Err(Error::Storage);
                }
            }
        }
        Ok(())
    }

    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn archive_choice(&self) -> Result<Option<PathBuf>, Error> {
        let path = self.directory.join("archive-choice.json");
        if !path.try_exists().map_err(|_| Error::Storage)? {
            return Ok(None);
        }
        crate::originals::ordinary(&path, false).map_err(|_| Error::Storage)?;
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(|_| Error::Storage)?
            .take(16_385)
            .read_to_end(&mut bytes)
            .map_err(|_| Error::Storage)?;
        if bytes.len() > 16_384 {
            return Err(Error::Storage);
        }
        let choice: ArchiveChoice = serde_json::from_slice(&bytes).map_err(|_| Error::Storage)?;
        match (choice.version, choice.directory, choice.location) {
            (1, directory, None) => {
                if directory.as_ref().is_some_and(|p| !p.is_absolute())
                    || (self.app_private_archive.is_some() && directory.is_some())
                {
                    // Preserve legacy absolute choices, never infer that they
                    // referred to this app's current container.
                    return Err(Error::Storage);
                }
                Ok(directory)
            }
            (2, None, Some(ArchiveLocation::AppPrivate)) => {
                let root = self.app_private_archive.as_ref().ok_or(Error::Storage)?;
                crate::originals::ordinary(root, true).map_err(|_| Error::Storage)?;
                if fs::canonicalize(root).map_err(|_| Error::Storage)? != *root {
                    return Err(Error::Storage);
                }
                Ok(Some(root.clone()))
            }
            _ => Err(Error::Storage),
        }
    }

    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn save_archive_choice(&self, directory: Option<&Path>) -> Result<(), Error> {
        self.validate_archive_selection(directory)?;
        let private = self.app_private_archive.is_some() && directory.is_some();
        let choice = ArchiveChoice {
            version: if private { 2 } else { 1 },
            directory: if private {
                None
            } else {
                directory.map(Path::to_owned)
            },
            location: private.then_some(ArchiveLocation::AppPrivate),
        };
        let bytes = serde_json::to_vec(&choice).map_err(|_| Error::Storage)?;
        if bytes.len() > 16_384 || directory.is_some_and(|p| !p.is_absolute()) {
            return Err(Error::Storage);
        }
        let path = self.directory.join("archive-choice.json");
        if path.try_exists().map_err(|_| Error::Storage)? {
            crate::originals::ordinary(&path, false).map_err(|_| Error::Storage)?;
        }
        let mut temporary =
            tempfile::NamedTempFile::new_in(&self.directory).map_err(|_| Error::Storage)?;
        temporary.write_all(&bytes).map_err(|_| Error::Storage)?;
        temporary.as_file().sync_all().map_err(|_| Error::Storage)?;
        let file = temporary.persist(&path).map_err(|_| Error::Storage)?;
        file.sync_all().map_err(|_| Error::Storage)?;
        #[cfg(unix)]
        File::open(&self.directory)
            .and_then(|f| f.sync_all())
            .map_err(|_| Error::Storage)?;
        if self.archive_choice()?.as_deref() != directory {
            return Err(Error::Storage);
        }
        Ok(())
    }

    /// `locks` is shared by all this user's native profiles, not inside each
    /// profile. Browser Web Locks do not coordinate with native file locks.
    pub fn open(directory: impl AsRef<Path>, locks: impl AsRef<Path>) -> Result<Self, Error> {
        private_directory(directory.as_ref())?;
        private_directory(locks.as_ref())?;
        let directory = fs::canonicalize(directory).map_err(|_| Error::Storage)?;
        let profile = lock(&directory.join("profile.lock"), Error::ProfileInUse)?;
        private_directory(&directory.join("rooms"))?;
        Ok(Self {
            directory,
            locks: locks.as_ref().to_owned(),
            _profile_lease: profile,
            #[cfg(all(feature = "rtc", feature = "originals"))]
            app_private_archive: None,
        })
    }
    pub fn list(&self) -> Result<RoomCatalog, Error> {
        let mut result = RoomCatalog::default();
        for entry in fs::read_dir(self.directory.join("rooms")).map_err(|_| Error::Storage)? {
            let path = entry.map_err(|_| Error::Storage)?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if result.rooms.len() + result.unreadable >= MAX_ROOMS {
                return Err(Error::Storage);
            }
            let key = path.file_stem().and_then(|s| s.to_str());
            let room = key.ok_or(Error::Storage).and_then(|key| self.load(key));
            match room {
                Ok(room) => result.rooms.push(RoomEntry {
                    key: room.key(),
                    name: room.name,
                    server: room.endpoint.origin(),
                    room_id: room.credentials.room_id,
                }),
                Err(_) => result.unreadable += 1,
            }
        }
        result.rooms.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(result)
    }
    fn path(&self, key: &str) -> Result<PathBuf, Error> {
        if key.len() != 101 || !key.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
            return Err(Error::MissingRoom);
        }
        Ok(self.directory.join("rooms").join(format!("{key}.json")))
    }
    pub fn load(&self, key: &str) -> Result<SavedRoom, Error> {
        let path = self.path(key)?;
        if fs::symlink_metadata(&path)
            .map_err(|_| Error::MissingRoom)?
            .file_type()
            .is_symlink()
        {
            return Err(Error::Storage);
        }
        let file = File::open(path).map_err(|_| Error::Storage)?;
        let mut data = Vec::new();
        file.take(MAX_IDENTITY_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|_| Error::Storage)?;
        if data.len() as u64 > MAX_IDENTITY_BYTES {
            return Err(Error::Storage);
        }
        let room: SavedRoom = serde_json::from_slice(&data).map_err(|_| Error::Storage)?;
        room.validate()?;
        if room.key() != key {
            return Err(Error::Storage);
        }
        Ok(room)
    }
    pub(crate) fn find(
        &self,
        endpoint: &Endpoint,
        room_id: uuid::Uuid,
    ) -> Result<Option<SavedRoom>, Error> {
        let key = SavedRoom::key_for(endpoint, room_id);
        if self.path(&key)?.try_exists().map_err(|_| Error::Storage)? {
            self.load(&key).map(Some)
        } else {
            Ok(None)
        }
    }
    /// Publish a complete, flushed immutable identity; never replace credentials.
    /// Only call before opening a WebSocket. A leftover temporary file is not a
    /// saved identity. Process-crash recovery does not imply power-loss immunity.
    pub(crate) fn save(&self, room: &SavedRoom) -> Result<(), Error> {
        room.validate()?;
        let path = self.path(&room.key())?;
        if path.try_exists().map_err(|_| Error::Storage)? {
            return if self.load(&room.key())? == *room {
                Ok(())
            } else {
                Err(Error::IdentityConflict)
            };
        }
        let catalog = self.list()?;
        if catalog.rooms.len() + catalog.unreadable >= MAX_ROOMS {
            return Err(Error::Storage);
        }
        let parent = self.directory.join("rooms");
        let mut temporary = tempfile::NamedTempFile::new_in(&parent).map_err(|_| Error::Storage)?;
        let bytes = serde_json::to_vec(room).map_err(|_| Error::Storage)?;
        temporary.write_all(&bytes).map_err(|_| Error::Storage)?;
        temporary.as_file().sync_all().map_err(|_| Error::Storage)?;
        let committed = temporary
            .persist_noclobber(&path)
            .map_err(|_| Error::Storage)?;
        committed.sync_all().map_err(|_| Error::Storage)?;
        #[cfg(unix)]
        File::open(&parent)
            .and_then(|f| f.sync_all())
            .map_err(|_| Error::Storage)?;
        if self.load(&room.key())? != *room {
            return Err(Error::Storage);
        }
        Ok(())
    }
    pub(crate) fn lease(&self, room: &SavedRoom) -> Result<IdentityLease, Error> {
        let path = self.locks.join(format!(
            "{}-{}.lock",
            room.key(),
            room.credentials.participant_id
        ));
        Ok(IdentityLease {
            _file: lock(&path, Error::IdentityInUse)?,
        })
    }
}

fn private_directory(path: &Path) -> Result<(), Error> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|_| Error::Storage)?;
    if fs::symlink_metadata(path)
        .map_err(|_| Error::Storage)?
        .file_type()
        .is_symlink()
    {
        return Err(Error::Storage);
    }
    Ok(())
}
fn lock(path: &Path, busy: Error) -> Result<File, Error> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path).map_err(|_| Error::Storage)?;
    file.try_lock().map_err(|e| match e {
        std::fs::TryLockError::WouldBlock => busy,
        _ => Error::Storage,
    })?;
    Ok(file)
}
