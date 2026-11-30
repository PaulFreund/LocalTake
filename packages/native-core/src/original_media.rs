use crate::{
    original_format::{JS_INTEGER, MAX_DURATION_US, sample_us},
    originals::{
        Archive, CommitStage, Kind, OriginalError as Error, Recording, Result, Segment, Staging,
        Timing, Track, profile,
    },
};
use bytes::Bytes;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};

const MAX_VIDEO_BYTES: usize = 64 * 1024 * 1024;
fn io<T>(result: std::io::Result<T>) -> Result<T> {
    result.map_err(|_| Error::Storage)
}
pub(crate) fn wav_header(rate: u32, channels: u16, frames: u32) -> Result<[u8; 56]> {
    let bytes = frames
        .checked_mul(u32::from(channels))
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::Limit)?;
    let mut result = [0; 56];
    result[0..4].copy_from_slice(b"RIFF");
    result[4..8].copy_from_slice(&bytes.checked_add(48).ok_or(Error::Limit)?.to_le_bytes());
    result[8..16].copy_from_slice(b"WAVEfmt ");
    result[16..20].copy_from_slice(&16u32.to_le_bytes());
    result[20..22].copy_from_slice(&3u16.to_le_bytes());
    result[22..24].copy_from_slice(&channels.to_le_bytes());
    result[24..28].copy_from_slice(&rate.to_le_bytes());
    result[28..32].copy_from_slice(
        &rate
            .checked_mul(u32::from(channels) * 4)
            .ok_or(Error::Limit)?
            .to_le_bytes(),
    );
    result[32..34].copy_from_slice(&(channels * 4).to_le_bytes());
    result[34..36].copy_from_slice(&32u16.to_le_bytes());
    result[36..40].copy_from_slice(b"fact");
    result[40..44].copy_from_slice(&4u32.to_le_bytes());
    result[44..48].copy_from_slice(&frames.to_le_bytes());
    result[48..52].copy_from_slice(b"data");
    result[52..56].copy_from_slice(&bytes.to_le_bytes());
    Ok(result)
}
pub struct AudioSegment<'a> {
    archive: &'a Archive,
    recording: Recording,
    track: Track,
    sequence: u32,
    start: u64,
    staging: Staging,
    payload_hash: Sha256,
    frames: u32,
    failed: bool,
}
impl Archive {
    pub fn audio<'a>(
        &'a self,
        recording: &Recording,
        track: &Track,
        sequence: u32,
        sample_start: u64,
    ) -> Result<AudioSegment<'a>> {
        track.validate(recording)?;
        if track.kind != Kind::Audio || sequence > 10_000_000 || sample_start > JS_INTEGER {
            return Err(Error::Invalid);
        }
        let mut staging = self.staging(
            recording,
            track,
            sequence,
            sample_us(sample_start, track.sample_rate.unwrap())?,
            Some(sample_start),
        )?;
        io(staging.file.write_all(&wav_header(
            track.sample_rate.unwrap(),
            track.channels.unwrap(),
            0,
        )?))?;
        Ok(AudioSegment {
            archive: self,
            recording: recording.clone(),
            track: track.clone(),
            sequence,
            start: sample_start,
            staging,
            payload_hash: Sha256::new(),
            frames: 0,
            failed: false,
        })
    }
    pub fn avc<'a>(
        &'a self,
        recording: &Recording,
        track: &Track,
        sequence: u32,
        media_start_us: u64,
        decoder_config: &[u8],
    ) -> Result<AvcSegment<'a>> {
        track.validate(recording)?;
        if track.kind == Kind::Audio || sequence > 10_000_000 || media_start_us > JS_INTEGER {
            return Err(Error::Invalid);
        }
        let config = avc_config(decoder_config, track)?;
        let staging = self.staging(recording, track, sequence, media_start_us, None)?;
        let Staging {
            file,
            path,
            _writer_lease: lease,
            _recording_lease: recording_lease,
        } = staging;
        let mut writer = mp4::Mp4Writer::write_start(
            file,
            &mp4::Mp4Config {
                major_brand: "isom".parse().unwrap(),
                minor_version: 512,
                compatible_brands: vec![
                    "isom".parse().unwrap(),
                    "iso2".parse().unwrap(),
                    "avc1".parse().unwrap(),
                    "mp41".parse().unwrap(),
                ],
                timescale: 1_000_000,
            },
        )
        .map_err(|_| Error::Storage)?;
        let mut track_config = mp4::TrackConfig::from(config.clone());
        track_config.timescale = 1_000_000;
        writer
            .add_track(&track_config)
            .map_err(|_| Error::Storage)?;
        Ok(AvcSegment {
            archive: self,
            recording: recording.clone(),
            track: track.clone(),
            sequence,
            start: media_start_us,
            duration: 0,
            frames: 0,
            bytes: 0,
            writer,
            config,
            packets: Vec::new(),
            path,
            lease,
            recording_lease,
            failed: false,
        })
    }
}
impl AudioSegment<'_> {
    /// Interleaved IEEE F32; sample positions remain the authoritative clock.
    pub fn samples(&mut self, values: &[f32]) -> Result<()> {
        let result = self.write(values);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn write(&mut self, values: &[f32]) -> Result<()> {
        let channels = usize::from(self.track.channels.unwrap());
        if self.failed
            || values.is_empty()
            || values.len() % channels != 0
            || values.iter().any(|n| !n.is_finite())
        {
            return Err(Error::Invalid);
        }
        let frames = self
            .frames
            .checked_add(u32::try_from(values.len() / channels).map_err(|_| Error::Limit)?)
            .ok_or(Error::Limit)?;
        if sample_us(u64::from(frames), self.track.sample_rate.unwrap())? > MAX_DURATION_US
            || self
                .start
                .checked_add(u64::from(frames))
                .is_none_or(|n| n > JS_INTEGER)
        {
            return Err(Error::Limit);
        }
        let mut buffer = [0u8; 16 * 1024];
        for chunk in values.chunks(4096) {
            for (index, value) in chunk.iter().enumerate() {
                buffer[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            io(self.staging.file.write_all(&buffer[..chunk.len() * 4]))?;
            self.payload_hash.update(&buffer[..chunk.len() * 4]);
        }
        self.frames = frames;
        Ok(())
    }
    pub fn finish(self, progress: impl FnMut(CommitStage)) -> Result<Segment> {
        if self.failed || self.frames == 0 {
            return Err(Error::Empty);
        }
        let Self {
            archive,
            recording,
            track,
            sequence,
            start,
            mut staging,
            payload_hash,
            frames,
            ..
        } = self;
        profile!(AudioVerify, {
            io(staging.file.seek(SeekFrom::Start(0)))?;
            let header = wav_header(track.sample_rate.unwrap(), track.channels.unwrap(), frames)?;
            io(staging.file.write_all(&header))?;
            io(staging.file.flush())?;
            io(staging.file.seek(SeekFrom::Start(0)))?;
            let mut read_header = [0u8; 56];
            io(staging.file.read_exact(&mut read_header))?;
            let mut hash = Sha256::new();
            let mut length = 0;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let read = io(staging.file.read(&mut buffer))?;
                if read == 0 {
                    break;
                }
                length += read as u64;
                if length > u64::from(frames) * u64::from(track.channels.unwrap()) * 4 {
                    return Err(Error::Checksum);
                }
                hash.update(&buffer[..read]);
            }
            if read_header != header
                || length != u64::from(frames) * u64::from(track.channels.unwrap()) * 4
                || hash.finalize() != payload_hash.finalize()
            {
                return Err(Error::Checksum);
            }
            Ok::<_, Error>(())
        })?;
        let timing = Timing {
            start_us: sample_us(start, track.sample_rate.unwrap())?,
            duration_us: sample_us(u64::from(frames), track.sample_rate.unwrap())?,
            sample_start: Some(start),
            sample_count: Some(u64::from(frames)),
            frames: None,
        };
        archive.seal(&recording, &track, sequence, staging, timing, progress)
    }
}
pub struct AvcSegment<'a> {
    archive: &'a Archive,
    recording: Recording,
    track: Track,
    sequence: u32,
    start: u64,
    duration: u64,
    frames: u32,
    bytes: usize,
    writer: mp4::Mp4Writer<File>,
    config: mp4::AvcConfig,
    packets: Vec<PacketProof>,
    path: tempfile::TempPath,
    lease: File,
    recording_lease: File,
    failed: bool,
}
struct PacketProof {
    time: u64,
    duration: u32,
    key: bool,
    bytes: usize,
    hash: [u8; 32],
}
impl AvcSegment<'_> {
    /// AVC length-prefixed access units, no B-frame reordering. The OS adapter
    /// supplies measured durations; do not snap variable timestamps to FPS.
    pub fn packet(
        &mut self,
        timestamp_us: u64,
        duration_us: u32,
        key: bool,
        bytes: Bytes,
    ) -> Result<()> {
        let result = self.write(timestamp_us, duration_us, key, bytes);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn write(&mut self, timestamp: u64, duration: u32, key: bool, bytes: Bytes) -> Result<()> {
        if self.failed
            || duration == 0
            || timestamp != self.start.checked_add(self.duration).ok_or(Error::Limit)?
            || (self.frames == 0 && !key)
            || self.duration + u64::from(duration) > MAX_DURATION_US
            || self.frames >= 960
            || bytes.is_empty()
            || bytes.len() > 16 * 1024 * 1024
            || self
                .bytes
                .checked_add(bytes.len())
                .is_none_or(|n| n > MAX_VIDEO_BYTES)
        {
            return Err(Error::Invalid);
        }
        let mut remaining = bytes.as_ref();
        let mut idr = false;
        let mut vcl = false;
        while !remaining.is_empty() {
            if remaining.len() < 4 {
                return Err(Error::Invalid);
            }
            let size = u32::from_be_bytes(remaining[..4].try_into().unwrap()) as usize;
            remaining = &remaining[4..];
            if size == 0 || size > remaining.len() || remaining[0] & 0x80 != 0 {
                return Err(Error::Invalid);
            }
            let kind = remaining[0] & 31;
            idr |= kind == 5;
            vcl |= matches!(kind, 1 | 5);
            remaining = &remaining[size..];
        }
        if !vcl || key != idr {
            return Err(Error::Invalid);
        }
        let length = bytes.len();
        let proof = PacketProof {
            time: self.duration,
            duration,
            key,
            bytes: length,
            hash: Sha256::digest(&bytes).into(),
        };
        self.writer
            .write_sample(
                1,
                &mp4::Mp4Sample {
                    start_time: self.duration,
                    duration,
                    rendering_offset: 0,
                    is_sync: key,
                    bytes,
                },
            )
            .map_err(|_| Error::Storage)?;
        self.packets.push(proof);
        self.duration += u64::from(duration);
        self.frames += 1;
        self.bytes += length;
        Ok(())
    }
    pub fn finish(mut self, progress: impl FnMut(CommitStage)) -> Result<Segment> {
        if self.failed || self.frames == 0 {
            return Err(Error::Empty);
        }
        self.writer.write_end().map_err(|_| Error::Storage)?;
        let Self {
            archive,
            recording,
            track,
            sequence,
            start,
            duration,
            frames,
            writer,
            config,
            packets,
            path,
            lease,
            recording_lease,
            ..
        } = self;
        let mut file = writer.into_writer();
        io(file.flush())?;
        io(file.seek(SeekFrom::Start(0)))?;
        let size = io(file.metadata())?.len();
        let mut reader = mp4::Mp4Reader::read_header(io(file.try_clone())?, size)
            .map_err(|_| Error::Checksum)?;
        let media = reader.tracks().get(&1).ok_or(Error::Checksum)?;
        if reader.tracks().len() != 1
            || media.timescale() != 1_000_000
            || media.duration().as_micros() != u128::from(duration)
            || media.width() != config.width
            || media.height() != config.height
            || media.sample_count() != frames
            || media
                .sequence_parameter_set()
                .map_err(|_| Error::Checksum)?
                != config.seq_param_set
            || media.picture_parameter_set().map_err(|_| Error::Checksum)? != config.pic_param_set
        {
            return Err(Error::Checksum);
        }
        for (index, proof) in packets.iter().enumerate() {
            let sample = reader
                .read_sample(1, index as u32 + 1)
                .map_err(|_| Error::Checksum)?
                .ok_or(Error::Checksum)?;
            if sample.start_time != proof.time
                || sample.duration != proof.duration
                || sample.is_sync != proof.key
                || sample.rendering_offset != 0
                || sample.bytes.len() != proof.bytes
                || <[u8; 32]>::from(Sha256::digest(&sample.bytes)) != proof.hash
            {
                return Err(Error::Checksum);
            }
        }
        drop(reader);
        archive.seal(
            &recording,
            &track,
            sequence,
            Staging {
                file,
                path,
                _writer_lease: lease,
                _recording_lease: recording_lease,
            },
            Timing {
                start_us: start,
                duration_us: duration,
                sample_start: None,
                sample_count: None,
                frames: Some(frames),
            },
            progress,
        )
    }
}
fn avc_config(data: &[u8], track: &Track) -> Result<mp4::AvcConfig> {
    // mp4 0.14.0 writes one SPS/PPS and four-byte NAL lengths. Reject other
    // layouts explicitly instead of claiming a format the writer cannot emit.
    if data.len() < 7 || data.len() > 65536 || data[0] != 1 || data[4] & 3 != 3 || data[5] & 31 != 1
    {
        return Err(Error::Invalid);
    }
    let sps_len = u16::from_be_bytes([data[6], *data.get(7).ok_or(Error::Invalid)?]) as usize;
    let sps = data.get(8..8 + sps_len).ok_or(Error::Invalid)?;
    let offset = 8 + sps_len;
    if sps.len() < 4 || sps[0] & 31 != 7 || data.get(offset) != Some(&1) {
        return Err(Error::Invalid);
    }
    let lengths = data.get(offset + 1..offset + 3).ok_or(Error::Invalid)?;
    let pps_len = u16::from_be_bytes([lengths[0], lengths[1]]) as usize;
    let pps = data
        .get(offset + 3..offset + 3 + pps_len)
        .ok_or(Error::Invalid)?;
    if pps.is_empty() || pps[0] & 31 != 8 || sps[1..4] != data[1..4] {
        return Err(Error::Invalid);
    }
    Ok(mp4::AvcConfig {
        width: u16::try_from(track.width.unwrap()).map_err(|_| Error::Invalid)?,
        height: u16::try_from(track.height.unwrap()).map_err(|_| Error::Invalid)?,
        seq_param_set: sps.to_vec(),
        pic_param_set: pps.to_vec(),
    })
}
