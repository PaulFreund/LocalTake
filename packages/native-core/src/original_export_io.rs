use super::*;
use OriginalError as Error;
use std::sync::atomic::{AtomicBool, Ordering};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportStage {
    SourceVerified,
    OutputSynced,
    OutputPublished,
    TimelineSynced,
    TimelinePublished,
}
pub(super) const METADATA: u64 = 8 * 1024 * 1024;
pub(super) const MEDIA: u64 = u32::MAX as u64 + 8;
pub(super) fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
struct Bounded<W> {
    inner: W,
    bytes: u64,
    hash: Sha256,
    exceeded: bool,
}
impl<W: Write> Write for Bounded<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() as u64 > METADATA - self.bytes {
            self.exceeded = true;
            return Err(std::io::Error::other("export metadata limit"));
        }
        let n = self.inner.write(bytes)?;
        self.bytes += n as u64;
        self.hash.update(&bytes[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}
pub(super) fn encode(value: &impl Serialize, writer: impl Write) -> Result<(u64, String)> {
    let mut out = Bounded {
        inner: writer,
        bytes: 0,
        hash: Sha256::new(),
        exceeded: false,
    };
    if let Err(e) = serde_json::to_writer(&mut out, value) {
        return Err(if out.exceeded {
            Error::Limit
        } else if e.is_io() {
            Error::Storage
        } else {
            Error::Invalid
        });
    }
    io(out.flush())?;
    Ok((out.bytes, format!("{:x}", out.hash.finalize())))
}
pub(super) fn fingerprint(report: &Report) -> Result<String> {
    Ok(encode(report, std::io::sink())?.1)
}
pub(super) fn hash(file: &mut File, limit: u64, cancel: &AtomicBool) -> Result<(u64, String)> {
    io(file.seek(SeekFrom::Start(0)))?;
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        check(cancel)?;
        let n = io(file.read(&mut buffer))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > limit {
            return Err(Error::Limit);
        }
        hash.update(&buffer[..n]);
    }
    Ok((bytes, format!("{:x}", hash.finalize())))
}
pub(super) fn temporary(parent: &Path) -> Result<NamedTempFile> {
    ordinary(parent, true)?;
    io(tempfile::Builder::new()
        .prefix(".pending-media-export-")
        .tempfile_in(parent))
}
pub(super) fn publish(
    file: NamedTempFile,
    parent: &Path,
    name: &str,
    expected: &(u64, String),
    limit: u64,
    cancel: &AtomicBool,
) -> Result<()> {
    check(cancel)?;
    ordinary(parent, true)?;
    let path = parent.join(name);
    let existing = match file.persist_noclobber(&path) {
        Ok(file) => {
            io(file.sync_all())?;
            false
        }
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => true,
        Err(_) => return Err(Error::Storage),
    };
    // Re-open the actual published path, including an unchanged prior export.
    ordinary(&path, false)?;
    if hash(&mut io(File::open(&path))?, limit, cancel)? != *expected {
        return Err(if existing {
            Error::Conflict
        } else {
            Error::Checksum
        });
    }
    sync_directory(parent)
}
