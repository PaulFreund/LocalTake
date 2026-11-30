//! Preserve a checked nclx atom in our own flat MP4's final moov. The dependency
//! writes mdat before moov and has no colr field; payload offsets never change.
use super::*;
const MAX_MOOV: usize = 4 * 1024 * 1024;
fn find(data: &[u8], start: usize, end: usize, kind: &[u8; 4]) -> Result<(usize, usize)> {
    let mut at = start;
    let mut found = None;
    let mut count = 0;
    while at < end {
        count += 1;
        if count > 32 || end - at < 8 {
            return Err(Error::Limit);
        }
        let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        if size < 8 || size > end - at {
            return Err(Error::Invalid);
        }
        if &data[at + 4..at + 8] == kind {
            if found.replace((at, size)).is_some() {
                return Err(Error::Invalid);
            }
        }
        at += size;
    }
    found.ok_or(Error::Invalid)
}
pub(super) fn write(file: &mut File, color: Option<[u8; 11]>, cancel: &AtomicBool) -> Result<()> {
    let Some(color) = color else {
        return Ok(());
    };
    output::check(cancel)?;
    let size = io(file.metadata())?.len();
    let mut at = 0u64;
    let mut moov = None;
    let mut media = false;
    let mut count = 0;
    while at < size {
        count += 1;
        if count > 32 || size - at < 8 {
            return Err(Error::Limit);
        }
        io(file.seek(SeekFrom::Start(at)))?;
        let mut header = [0; 8];
        io(file.read_exact(&mut header))?;
        let n = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        if n < 8 || n > size - at {
            return Err(Error::Invalid);
        }
        match &header[4..] {
            b"mdat" => {
                if moov.is_some() || media {
                    return Err(Error::Invalid);
                }
                media = true;
            }
            b"moov" => {
                if !media || moov.replace((at, n)).is_some() || at + n != size {
                    return Err(Error::Invalid);
                }
            }
            b"ftyp" | b"free" | b"wide" => {}
            _ => return Err(Error::Unsupported),
        }
        at += n;
    }
    let (at, n) = moov.ok_or(Error::Invalid)?;
    if n as usize > MAX_MOOV - 19 {
        return Err(Error::Limit);
    }
    let mut bytes = vec![0; n as usize];
    io(file.seek(SeekFrom::Start(at)))?;
    io(file.read_exact(&mut bytes))?;
    let mut parents = vec![0usize];
    let (mut start, mut end) = (8, bytes.len());
    for (kind, skip) in [
        (b"trak", 0),
        (b"mdia", 0),
        (b"minf", 0),
        (b"stbl", 0),
        (b"stsd", 8),
        (b"avc1", 78),
    ] {
        let (p, n) = find(&bytes, start, end, kind)?;
        parents.push(p);
        start = p + 8 + skip;
        end = p + n;
        if start > end {
            return Err(Error::Invalid);
        }
    }
    if find(&bytes, start, end, b"colr").is_ok() {
        return Err(Error::Conflict);
    }
    let mut atom = Vec::from(19u32.to_be_bytes());
    atom.extend_from_slice(b"colr");
    atom.extend_from_slice(&color);
    bytes.splice(end..end, atom);
    for p in parents {
        let n = u32::from_be_bytes(bytes[p..p + 4].try_into().unwrap());
        bytes[p..p + 4].copy_from_slice(&(n.checked_add(19).ok_or(Error::Limit)?).to_be_bytes());
    }
    output::check(cancel)?;
    io(file.seek(SeekFrom::Start(at)))?;
    io(file.write_all(&bytes))?;
    io(file.set_len(at + bytes.len() as u64))?;
    Ok(())
}
