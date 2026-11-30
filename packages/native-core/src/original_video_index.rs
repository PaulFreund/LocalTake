//! Bounded index for the explicitly supported flat, single-track AVC profile.
//! Never pass untrusted table counts to the dependency's MP4 reader/allocator.
use super::*;
pub(super) const MAX_FRAMES: usize = 100_000;
pub(super) const MAX_PAYLOAD: u64 = 64 * 1024 * 1024;
const MAX_MOOV: u64 = 4 * 1024 * 1024;
const MAX_SAMPLE: u32 = 16 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Config {
    pub width: u16,
    pub height: u16,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
    pub color: Option<[u8; 11]>,
}
impl Config {
    pub fn mp4(&self) -> mp4::AvcConfig {
        mp4::AvcConfig {
            width: self.width,
            height: self.height,
            seq_param_set: self.sps.clone(),
            pic_param_set: self.pps.clone(),
        }
    }
    pub fn hash(&self) -> String {
        let mut h = Sha256::new();
        h.update(self.width.to_be_bytes());
        h.update(self.height.to_be_bytes());
        h.update((self.sps.len() as u32).to_be_bytes());
        h.update(&self.sps);
        h.update((self.pps.len() as u32).to_be_bytes());
        h.update(&self.pps);
        if let Some(color) = self.color {
            h.update(b"colr");
            h.update(color);
        }
        format!("{:x}", h.finalize())
    }
}
pub(super) struct Sample {
    pub offset: u64,
    pub size: u32,
    pub duration: u32,
    pub key: bool,
}
pub(super) struct Index {
    pub config: Config,
    pub samples: Vec<Sample>,
    pub payload: u64,
    pub duration: u64,
}
#[derive(Clone, Copy)]
struct Atom<'a> {
    kind: [u8; 4],
    data: &'a [u8],
}
fn u16at(b: &[u8], n: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(
        b.get(n..n + 2).ok_or(Error::Invalid)?.try_into().unwrap(),
    ))
}
fn u32at(b: &[u8], n: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(
        b.get(n..n + 4).ok_or(Error::Invalid)?.try_into().unwrap(),
    ))
}
fn u64at(b: &[u8], n: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(
        b.get(n..n + 8).ok_or(Error::Invalid)?.try_into().unwrap(),
    ))
}
fn atoms(mut data: &[u8]) -> Result<Vec<Atom<'_>>> {
    let mut out = Vec::new();
    while !data.is_empty() {
        if out.len() >= 32 {
            return Err(Error::Limit);
        }
        let size = u32at(data, 0)? as usize;
        if size < 8 || size > data.len() {
            return Err(Error::Invalid);
        }
        out.push(Atom {
            kind: data[4..8].try_into().unwrap(),
            data: &data[8..size],
        });
        data = &data[size..];
    }
    Ok(out)
}
fn only<'a>(data: &'a [u8], allowed: &[[u8; 4]]) -> Result<Vec<Atom<'a>>> {
    let boxes = atoms(data)?;
    if boxes.iter().any(|b| !allowed.contains(&b.kind)) {
        return Err(Error::Unsupported);
    }
    for (i, b) in boxes.iter().enumerate() {
        if boxes[..i].iter().any(|a| a.kind == b.kind) {
            return Err(Error::Invalid);
        }
    }
    Ok(boxes)
}
fn one<'a>(items: &[Atom<'a>], kind: &[u8; 4]) -> Result<&'a [u8]> {
    items
        .iter()
        .find(|a| a.kind == *kind)
        .map(|a| a.data)
        .ok_or(Error::Invalid)
}
fn zero(data: &[u8]) -> Result<()> {
    if data.get(..4) != Some(&[0, 0, 0, 0]) {
        return Err(Error::Unsupported);
    }
    Ok(())
}
fn table(data: &[u8], width: usize, limit: usize) -> Result<usize> {
    zero(data)?;
    let n = u32at(data, 4)? as usize;
    if n > limit {
        return Err(Error::Limit);
    }
    if data.len() != 8 + n * width {
        return Err(Error::Invalid);
    }
    Ok(n)
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Time {
    scale: u32,
    ticks: u64,
}
fn micros(ticks: u64, scale: u32) -> Result<u64> {
    u64::try_from((u128::from(ticks) * 1_000_000 + u128::from(scale / 2)) / u128::from(scale))
        .map_err(|_| Error::Limit)
}
fn duration(data: &[u8], scale: usize, time: usize) -> Result<Time> {
    let version = *data.first().ok_or(Error::Invalid)?;
    if version > 1 || data.get(1..4) != Some(&[0, 0, 0]) {
        return Err(Error::Unsupported);
    }
    let shift = if version == 1 { 8 } else { 0 };
    let scale = u32at(data, scale + shift)?;
    if !(1_000..=1_000_000).contains(&scale) {
        return Err(Error::Unsupported);
    }
    let ticks = if version == 0 {
        u64::from(u32at(data, time)?)
    } else {
        u64at(data, time + shift)?
    };
    Ok(Time { scale, ticks })
}
fn configuration(data: &[u8], track: &Track) -> Result<Config> {
    zero(data)?;
    if u32at(data, 4)? != 1 {
        return Err(Error::Unsupported);
    }
    let avc = atoms(data.get(8..).ok_or(Error::Invalid)?)?;
    if avc.len() != 1 || avc[0].kind != *b"avc1" {
        return Err(Error::Unsupported);
    }
    let a = avc[0].data;
    let width = u16at(a, 24)?;
    let height = u16at(a, 26)?;
    if u16at(a, 6)? != 1
        || Some(u32::from(width)) != track.width
        || Some(u32::from(height)) != track.height
    {
        return Err(Error::Invalid);
    }
    let children = only(
        a.get(78..).ok_or(Error::Invalid)?,
        &[*b"avcC", *b"colr", *b"btrt"],
    )?;
    let color = if let Some(c) = children.iter().find(|c| c.kind == *b"colr") {
        if c.data.len() != 11 || c.data.get(..4) != Some(b"nclx") || c.data[10] & 0x7f != 0 {
            return Err(Error::Unsupported);
        }
        Some(c.data.try_into().unwrap())
    } else {
        None
    };
    if children
        .iter()
        .any(|c| c.kind == *b"btrt" && c.data.len() != 12)
    {
        return Err(Error::Invalid);
    }
    let c = one(&children, b"avcC")?;
    if c.len() > 65536 {
        return Err(Error::Limit);
    }
    if c.len() < 9 || c[0] != 1 || c[4] & 3 != 3 || c[5] & 31 != 1 {
        return Err(Error::Unsupported);
    }
    let n = usize::from(u16at(c, 6)?);
    let sps = c.get(8..8 + n).ok_or(Error::Invalid)?;
    let end = 8 + n;
    if c.get(end) != Some(&1) {
        return Err(Error::Unsupported);
    }
    let n = usize::from(u16at(c, end + 1)?);
    let pps = c
        .get(end + 3..)
        .filter(|v| v.len() == n)
        .ok_or(Error::Invalid)?;
    if sps.len() < 4
        || sps[0] & 0x9f != 7
        || pps.is_empty()
        || pps[0] & 0x9f != 8
        || sps[1..4] != c[1..4]
    {
        return Err(Error::Invalid);
    }
    Ok(Config {
        width,
        height,
        sps: sps.to_vec(),
        pps: pps.to_vec(),
        color,
    })
}
pub(super) fn read(
    file: &mut File,
    track: &Track,
    frames: u32,
    expected_duration: u64,
    cancel: &AtomicBool,
) -> Result<Index> {
    if frames == 0 || frames as usize > MAX_FRAMES {
        return Err(Error::Limit);
    }
    let size = io(file.metadata())?.len();
    let mut at = 0;
    let mut moov = None;
    let mut mdat = None;
    let mut ftyp = false;
    let mut boxes = 0;
    while at < size {
        output::check(cancel)?;
        boxes += 1;
        if boxes > 32 {
            return Err(Error::Limit);
        }
        io(file.seek(SeekFrom::Start(at)))?;
        let mut header = [0; 8];
        io(file.read_exact(&mut header))?;
        let length = u64::from(u32at(&header, 0)?);
        if length < 8 || length > size - at {
            return Err(Error::Invalid);
        }
        match &header[4..8] {
            b"ftyp" => {
                if ftyp || !(16..=128).contains(&length) {
                    return Err(Error::Invalid);
                }
                ftyp = true;
            }
            b"moov" => {
                if moov.is_some() {
                    return Err(Error::Invalid);
                }
                if length > MAX_MOOV {
                    return Err(Error::Limit);
                }
                let mut b = vec![0; length as usize - 8];
                io(file.read_exact(&mut b))?;
                moov = Some(b);
            }
            b"mdat" => {
                if mdat.replace((at + 8, at + length)).is_some() {
                    return Err(Error::Unsupported);
                }
            }
            b"free" | b"wide" => {}
            _ => return Err(Error::Unsupported),
        }
        at += length;
    }
    if !ftyp {
        return Err(Error::Invalid);
    }
    let (media_start, media_end) = mdat.ok_or(Error::Invalid)?;
    let bytes = moov.ok_or(Error::Invalid)?;
    let movie = only(&bytes, &[*b"mvhd", *b"trak"])?;
    let time = duration(one(&movie, b"mvhd")?, 12, 16)?;
    // The Web muxer quantizes microsecond sample positions to its integer
    // media timebase. Admit at most one container tick plus metadata rounding;
    // native microsecond input retains its previous exact-duration contract.
    let tolerance = if time.scale == 1_000_000 {
        0
    } else {
        1_000_000u64.div_ceil(u64::from(time.scale)) + 1
    };
    if micros(time.ticks, time.scale)?.abs_diff(expected_duration) > tolerance {
        return Err(Error::Invalid);
    }
    let trak = only(one(&movie, b"trak")?, &[*b"tkhd", *b"mdia"])?;
    let tkhd = one(&trak, b"tkhd")?;
    let version = *tkhd.first().ok_or(Error::Invalid)?;
    if version > 1 {
        return Err(Error::Unsupported);
    }
    let matrix = if version == 0 { 40 } else { 52 };
    if tkhd.len() != matrix + 44 {
        return Err(Error::Invalid);
    }
    for (i, value) in [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824u32]
        .iter()
        .enumerate()
    {
        if u32at(tkhd, matrix + i * 4)? != *value {
            return Err(Error::Unsupported);
        }
    }
    let (id, td) = if version == 0 {
        (u32at(tkhd, 12)?, u64::from(u32at(tkhd, 20)?))
    } else {
        (u32at(tkhd, 20)?, u64at(tkhd, 28)?)
    };
    if id == 0
        || td != time.ticks
        || tkhd.len() < 8
        || u32at(tkhd, tkhd.len() - 8)? != track.width.ok_or(Error::Invalid)? << 16
        || u32at(tkhd, tkhd.len() - 4)? != track.height.ok_or(Error::Invalid)? << 16
    {
        return Err(Error::Invalid);
    }
    let mdia = only(one(&trak, b"mdia")?, &[*b"mdhd", *b"hdlr", *b"minf"])?;
    if duration(one(&mdia, b"mdhd")?, 12, 16)? != time
        || one(&mdia, b"hdlr")?.get(8..12) != Some(b"vide")
    {
        return Err(Error::Invalid);
    }
    let minf = only(one(&mdia, b"minf")?, &[*b"vmhd", *b"dinf", *b"stbl"])?;
    let dinf = only(one(&minf, b"dinf")?, &[*b"dref"])?;
    let dref = one(&dinf, b"dref")?;
    zero(dref)?;
    if u32at(dref, 4)? != 1 {
        return Err(Error::Unsupported);
    }
    let urls = only(dref.get(8..).ok_or(Error::Invalid)?, &[*b"url "])?;
    if one(&urls, b"url ")? != [0, 0, 0, 1] {
        return Err(Error::Unsupported);
    }
    let stbl = only(
        one(&minf, b"stbl")?,
        &[
            *b"stsd", *b"stts", *b"stsc", *b"stsz", *b"stco", *b"co64", *b"stss", *b"ctts",
        ],
    )?;
    let config = configuration(one(&stbl, b"stsd")?, track)?;
    let stsz = one(&stbl, b"stsz")?;
    zero(stsz)?;
    let fixed = u32at(stsz, 4)?;
    if u32at(stsz, 8)? != frames
        || stsz.len() != 12 + if fixed == 0 { frames as usize * 4 } else { 0 }
    {
        return Err(Error::Invalid);
    }
    let mut samples = Vec::with_capacity(frames as usize);
    let mut payload = 0u64;
    for i in 0..frames as usize {
        let size = if fixed == 0 {
            u32at(stsz, 12 + i * 4)?
        } else {
            fixed
        };
        if size < 6 || size > MAX_SAMPLE {
            return Err(Error::Limit);
        }
        payload += u64::from(size);
        if payload > MAX_PAYLOAD {
            return Err(Error::Limit);
        }
        samples.push(Sample {
            offset: 0,
            size,
            duration: 0,
            key: true,
        });
    }
    let stts = one(&stbl, b"stts")?;
    let n = table(stts, 8, frames as usize)?;
    let mut sample = 0usize;
    let mut elapsed = 0u64;
    for i in 0..n {
        let count = u32at(stts, 8 + i * 8)? as usize;
        let delta = u32at(stts, 12 + i * 8)?;
        if count == 0
            || delta == 0
            || delta > u32::MAX - 1_000_000
            || count > samples.len() - sample
        {
            return Err(Error::Invalid);
        }
        for s in &mut samples[sample..sample + count] {
            s.duration = delta;
        }
        sample += count;
        elapsed += count as u64 * u64::from(delta);
    }
    let table_tolerance = u64::from(time.scale != 1_000_000);
    if sample != samples.len()
        || elapsed.abs_diff(time.ticks) > table_tolerance
        || micros(elapsed, time.scale)?.abs_diff(expected_duration) > tolerance
    {
        return Err(Error::Invalid);
    }
    // Rescale cumulative positions, not each delta independently, so rounding
    // cannot accumulate across frames. Reconcile only the final bounded
    // container quantization to the original segment's committed duration.
    let mut ticks = 0u64;
    let mut end = 0u64;
    let count = samples.len();
    for (i, s) in samples.iter_mut().enumerate() {
        ticks += u64::from(s.duration);
        let next = if i + 1 == count {
            expected_duration
        } else {
            micros(ticks, time.scale)?
        };
        let delta = next.checked_sub(end).ok_or(Error::Invalid)?;
        s.duration = u32::try_from(delta).map_err(|_| Error::Limit)?;
        if s.duration == 0 || s.duration > u32::MAX - 1_000_000 {
            return Err(Error::Invalid);
        }
        end = next;
    }
    if let Some(c) = stbl.iter().find(|b| b.kind == *b"ctts") {
        let n = table(c.data, 8, frames as usize)?;
        let mut count = 0u64;
        for i in 0..n {
            let c0 = u32at(c.data, 8 + i * 8)?;
            if c0 == 0 || u32at(c.data, 12 + i * 8)? != 0 {
                return Err(Error::Unsupported);
            }
            count += u64::from(c0);
        }
        if count != u64::from(frames) {
            return Err(Error::Invalid);
        }
    }
    if let Some(s) = stbl.iter().find(|b| b.kind == *b"stss") {
        let n = table(s.data, 4, frames as usize)?;
        for s in &mut samples {
            s.key = false;
        }
        let mut prior = 0;
        for i in 0..n {
            let id = u32at(s.data, 8 + i * 4)?;
            if id <= prior || id > frames {
                return Err(Error::Invalid);
            }
            samples[id as usize - 1].key = true;
            prior = id;
        }
    }
    if !samples[0].key {
        return Err(Error::Invalid);
    }
    let offsets = stbl
        .iter()
        .filter(|b| b.kind == *b"stco" || b.kind == *b"co64")
        .collect::<Vec<_>>();
    if offsets.len() != 1 {
        return Err(Error::Invalid);
    }
    let offset = offsets[0];
    let width = if offset.kind == *b"stco" { 4 } else { 8 };
    let chunks = table(offset.data, width, frames as usize)?;
    let stsc = one(&stbl, b"stsc")?;
    let n = table(stsc, 12, chunks)?;
    if chunks == 0 || n == 0 {
        return Err(Error::Invalid);
    }
    let mut entries = Vec::with_capacity(n);
    let mut prior = 0;
    for i in 0..n {
        let first = u32at(stsc, 8 + i * 12)? as usize;
        let count = u32at(stsc, 12 + i * 12)? as usize;
        if first <= prior
            || first > chunks
            || count == 0
            || count > samples.len()
            || u32at(stsc, 16 + i * 12)? != 1
        {
            return Err(Error::Invalid);
        }
        entries.push((first, count));
        prior = first;
    }
    if entries[0].0 != 1 {
        return Err(Error::Invalid);
    }
    let mut next = 0;
    let mut entry = 0;
    let mut prior_end = media_start;
    for i in 0..chunks {
        output::check(cancel)?;
        if entry + 1 < entries.len() && entries[entry + 1].0 == i + 1 {
            entry += 1;
        }
        let count = entries[entry].1;
        if count > samples.len() - next {
            return Err(Error::Invalid);
        }
        let mut pos = if width == 4 {
            u64::from(u32at(offset.data, 8 + i * 4)?)
        } else {
            u64at(offset.data, 8 + i * 8)?
        };
        if pos < prior_end || pos < media_start {
            return Err(Error::Invalid);
        }
        for s in &mut samples[next..next + count] {
            s.offset = pos;
            pos = pos
                .checked_add(u64::from(s.size))
                .filter(|p| *p <= media_end)
                .ok_or(Error::Invalid)?;
        }
        prior_end = pos;
        next += count;
    }
    if next != samples.len() {
        return Err(Error::Invalid);
    }
    Ok(Index {
        config,
        samples,
        payload,
        duration: end,
    })
}
pub(super) fn packet(
    file: &mut File,
    sample: &Sample,
    config: &Config,
    cancel: &AtomicBool,
) -> Result<bytes::Bytes> {
    output::check(cancel)?;
    io(file.seek(SeekFrom::Start(sample.offset)))?;
    let mut bytes = vec![0; sample.size as usize];
    io(file.read_exact(&mut bytes))?;
    let mut remain = bytes.as_slice();
    let mut idr = false;
    let mut vcl = false;
    while !remain.is_empty() {
        let n = u32at(remain, 0)? as usize;
        remain = remain.get(4..).ok_or(Error::Invalid)?;
        let nal = remain
            .get(..n)
            .filter(|v| !v.is_empty() && v[0] & 0x80 == 0)
            .ok_or(Error::Invalid)?;
        match nal[0] & 31 {
            1 => vcl = true,
            5 => {
                vcl = true;
                idr = true;
            }
            7 => {
                if nal != config.sps.as_slice() {
                    return Err(Error::Conflict);
                }
            }
            8 => {
                if nal != config.pps.as_slice() {
                    return Err(Error::Conflict);
                }
            }
            6 | 9..=12 => {}
            _ => return Err(Error::Unsupported),
        }
        remain = &remain[n..];
    }
    if !vcl || idr != sample.key {
        return Err(Error::Invalid);
    }
    Ok(bytes.into())
}
