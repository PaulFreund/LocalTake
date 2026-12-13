use crate::{
    protocol::{self, Take, TakePhase},
    telemetry::now_ms,
};
use fs2::FileExt;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Instant, UNIX_EPOCH},
};
use uuid::Uuid;

const VERSION: u8 = 1;
const MAX_BYTES: u64 = 1024 * 1024;
pub(crate) const ROOM_RETENTION_MS: u64 = 3_600_000;
const CLOCK_TOLERANCE_MS: f64 = 250.0;

/// A persistent room clock uses Linux boot time across process restarts and
/// fences a host reboot with the kernel boot ID. Other systems use a wall
/// clock anchor. Inside each process the clock advances monotonically.
#[derive(Deserialize, Serialize)]
struct Anchor {
    version: u8,
    epoch: String,
    origin_ms: u64,
    boot: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Participant {
    pub id: String,
    pub name: String,
    pub host: bool,
    pub recording: Option<Value>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Checkpoint {
    version: u8,
    pub room_id: String,
    pub name: String,
    pub quality: String,
    pub archive_destination_id: Option<String>,
    pub participants: Vec<Participant>,
    pub commands: VecDeque<String>,
    pub take: Take,
    epoch: String,
    wall_ms: u64,
    clock_ms: f64,
}

pub(crate) struct TakeStore {
    directory: PathBuf,
    anchor: Anchor,
    started: Instant,
    offset_ms: f64,
    _owner: File,
}

impl TakeStore {
    pub(crate) fn open(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let owner = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(directory.join("coordinator.lock"))?;
        FileExt::try_lock_exclusive(&owner)?;
        let path = directory.join("clock.json");
        let wall = now_ms();
        let (now, boot) = boot_time().map_or((wall, None), |(uptime, id)| (uptime, Some(id)));
        let started = Instant::now();
        let anchor = match read::<Anchor>(&path) {
            Ok(anchor) if anchor.version == VERSION && valid_id(&anchor.epoch) => {
                if anchor.boot == boot && anchor.origin_ms <= now {
                    anchor
                } else {
                    new_anchor(directory, now, boot)?
                }
            }
            Ok(_) => return Err(io::Error::other("Ungültiger Raumzeit-Anker.")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                new_anchor(directory, now, boot)?
            }
            Err(error) => return Err(error),
        };
        Ok(Self {
            directory: directory.to_owned(),
            offset_ms: (now - anchor.origin_ms) as f64,
            anchor,
            started,
            _owner: owner,
        })
    }

    pub(crate) fn epoch(&self) -> &str {
        &self.anchor.epoch
    }

    pub(crate) fn clock(&self) -> f64 {
        self.offset_ms + self.started.elapsed().as_secs_f64() * 1000.0
    }

    pub(crate) fn load(&self, room_id: &str) -> io::Result<Option<Checkpoint>> {
        if !valid_id(room_id) {
            return Ok(None);
        }
        let path = self.room_file(room_id);
        let snapshot = match read::<Checkpoint>(&path) {
            Ok(snapshot) => snapshot,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !self.fresh(&snapshot) {
            return Ok(None);
        }
        if snapshot.version != VERSION || snapshot.room_id != room_id || !snapshot.valid() {
            return Err(io::Error::other("Ungültiger Aufnahme-Wiederanlaufstatus."));
        }
        Ok(Some(snapshot))
    }

    fn fresh(&self, snapshot: &Checkpoint) -> bool {
        let age = self.clock() - snapshot.clock_ms;
        snapshot.epoch == self.epoch()
            && (-CLOCK_TOLERANCE_MS..ROOM_RETENTION_MS as f64).contains(&age)
            && (self.anchor.boot.is_some()
                || now_ms()
                    .checked_sub(snapshot.wall_ms)
                    .is_some_and(|wall_age| (age - wall_age as f64).abs() <= CLOCK_TOLERANCE_MS))
    }

    pub(crate) fn save(&self, mut snapshot: Checkpoint) -> io::Result<()> {
        snapshot.wall_ms = now_ms();
        snapshot.clock_ms = self.clock();
        snapshot.epoch = self.epoch().to_owned();
        let name = format!("take-{}.json", snapshot.room_id);
        if !valid_id(&snapshot.room_id) || !snapshot.valid() {
            return Err(io::Error::other("Ungültiger Aufnahme-Wiederanlaufstatus."));
        }
        atomic_write(&self.directory, &name, &snapshot)
    }

    pub(crate) fn discard(&self, room_id: &str) -> io::Result<()> {
        if !valid_id(room_id) {
            return Ok(());
        }
        match fs::remove_file(self.room_file(room_id)) {
            Ok(()) => sync_directory(&self.directory),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn expire(
        &self,
        now: u64,
        unlink: impl Fn(Option<&str>, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let id = name
                .strip_prefix("take-")
                .and_then(|name| name.strip_suffix(".json"));
            let pending = name.strip_prefix(".pending-").is_some_and(valid_id);
            if !(id.is_some_and(valid_id) || pending) || !entry.file_type()?.is_file() {
                continue;
            }
            if let Ok(stamp) = entry.metadata()?.modified()?.duration_since(UNIX_EPOCH)
                && now.saturating_sub(stamp.as_millis() as u64) >= ROOM_RETENTION_MS
            {
                let path = entry.path();
                if id.is_none() || !read::<Checkpoint>(&path).is_ok_and(|value| self.fresh(&value))
                {
                    unlink(id, &path)?;
                }
            }
        }
        Ok(())
    }

    fn room_file(&self, room_id: &str) -> PathBuf {
        self.directory.join(format!("take-{room_id}.json"))
    }
}

impl Checkpoint {
    pub(crate) fn new(
        room_id: String,
        name: String,
        quality: String,
        archive_destination_id: Option<String>,
        participants: Vec<Participant>,
        commands: VecDeque<String>,
        take: Take,
    ) -> Self {
        Self {
            version: VERSION,
            room_id,
            name,
            quality,
            archive_destination_id,
            participants,
            commands,
            take,
            epoch: String::new(),
            wall_ms: 0,
            clock_ms: 0.0,
        }
    }

    fn valid(&self) -> bool {
        let ids = self
            .participants
            .iter()
            .map(|member| member.id.as_str())
            .collect::<HashSet<_>>();
        let time = |value: f64| value.is_finite() && value >= 0.0;
        let take = &self.take;
        let writers = take.participants.iter().collect::<HashSet<_>>();
        valid_id(&take.id)
            && protocol::valid_id(&take.command_id)
            && time(self.clock_ms)
            && matches!(self.quality.as_str(), "720" | "1080" | "2160")
            && self.name.chars().count() <= 60
            && ids.len() == self.participants.len()
            && ids.len() <= 32
            && self
                .participants
                .iter()
                .all(|member| protocol::valid_id(&member.id) && member.name.chars().count() <= 60)
            && self
                .participants
                .iter()
                .filter(|member| member.host)
                .count()
                <= 1
            && self.archive_destination_id.as_ref().is_none_or(|id| {
                protocol::valid_id(id)
                    && self
                        .participants
                        .iter()
                        .find(|member| &member.id == id)
                        .is_none_or(|member| member.host)
            })
            && self.commands.len() <= 256
            && self.commands.iter().all(|id| protocol::valid_id(id))
            && take.participants.len() == writers.len()
            && take.participants.iter().all(|id| ids.contains(id.as_str()))
            && take.excluded.len() <= 32
            && take.markers.len() <= crate::protocol::MAX_MARKERS
            && take.ready.iter().all(|id| writers.contains(id))
            && take.start_at.is_none_or(time)
            && take.stop_at.is_none_or(time)
            && match take.phase {
                TakePhase::Recording => {
                    !writers.is_empty() && take.start_at.is_some() && take.stop_at.is_none()
                }
                TakePhase::Stopping => take
                    .start_at
                    .zip(take.stop_at)
                    .is_some_and(|(start, stop)| start <= stop),
                TakePhase::Done => take.start_at.is_some(),
                TakePhase::Cancelled => take.start_at.is_none(),
                TakePhase::Preparing => false,
            }
    }
}

fn valid_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|uuid| !uuid.is_nil() && uuid.to_string() == id)
}

fn boot_time() -> Option<(u64, String)> {
    #[cfg(target_os = "linux")]
    {
        let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        let uptime = fs::read_to_string("/proc/uptime").ok()?;
        let seconds = uptime.split_whitespace().next()?.parse::<f64>().ok()?;
        (valid_id(id.trim()) && seconds.is_finite() && seconds >= 0.0)
            .then(|| ((seconds * 1000.0).round() as u64, id.trim().to_owned()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn new_anchor(directory: &Path, now: u64, boot: Option<String>) -> io::Result<Anchor> {
    let anchor = Anchor {
        version: VERSION,
        epoch: Uuid::new_v4().to_string(),
        origin_ms: now,
        boot,
    };
    atomic_write(directory, "clock.json", &anchor)?;
    Ok(anchor)
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Aufnahme-Wiederanlaufstatus ist zu groß."));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

fn atomic_write(directory: &Path, name: &str, data: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(data).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Aufnahme-Wiederanlaufstatus ist zu groß."));
    }
    let staging = directory.join(format!(".pending-{}", Uuid::new_v4()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&staging, directory.join(name))?;
        sync_directory(directory)
    })();
    if result.is_err() {
        let _ = fs::remove_file(staging);
    }
    result
}

fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(path)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}
