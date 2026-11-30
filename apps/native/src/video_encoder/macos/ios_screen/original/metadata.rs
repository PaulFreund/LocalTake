//! Exact raw facts plus an explicitly unqualified presentation proposal.
//! This UUID/version is separate from qualified Mac camera/screen metadata.
use crate::{
    ios_screen::{
        OriginalSample,
        frames::{Orientation, bgra::Storage},
    },
    video_encoder::{Error, Result},
};
const UUID: [u8; 16] = [
    0x4e, 0x28, 0xeb, 0x93, 0x69, 0x49, 0x40, 0x24, 0xac, 0x9b, 0x45, 0x2e, 0x60, 0xdd, 0x2e, 0x15,
];
pub(super) fn payload(sample: &OriginalSample<'_>) -> Result<Vec<u8>> {
    let picture = sample.picture();
    let prepared = sample.prepared();
    let meta = picture.source_meta();
    let Orientation::Exif(exif @ 1..=8) = meta.orientation else {
        return Err(Error::Input);
    };
    let bgra = picture.source_storage() == Storage::BgraSrgb;
    let expected = if bgra { 235 } else { 229 };
    let mut bytes = Vec::with_capacity(expected);
    bytes.extend(UUID);
    bytes.push(if bgra { 2 } else { 1 }); // NV12 version 1 stays byte exact.
    bytes.push(0); // No acquisition-clock qualification or coverage certificate.
    for id in [
        sample.source_id(),
        prepared.token(),
        prepared.recording_id(),
        prepared.room_id(),
        prepared.participant_id(),
        prepared.clock().id,
    ] {
        bytes.extend(id.as_bytes());
    }
    for t in [meta.pts, meta.duration] {
        bytes.extend(t.value.to_be_bytes());
        bytes.extend(t.scale.to_be_bytes());
        bytes.extend(t.flags.to_be_bytes());
        bytes.extend(t.epoch.to_be_bytes());
    }
    let plan = picture.source_plan();
    bytes.extend((plan.width as u32).to_be_bytes());
    bytes.extend((plan.height as u32).to_be_bytes());
    bytes.push(exif);
    bytes.extend(picture.source_sequence().to_be_bytes());
    let time = sample.time();
    bytes.extend(time.timestamp_us.to_be_bytes());
    bytes.extend(time.duration_us.to_be_bytes());
    // A signed callback-arrival delta to the genuine room origin is retained
    // only as an observation, never substituted for acquisition/PTS mapping.
    let arrival_ns = match meta.received.checked_duration_since(prepared.origin()) {
        Some(delta) => i128::try_from(delta.as_nanos()).map_err(|_| Error::Timing)?,
        None => -i128::try_from(prepared.origin().duration_since(meta.received).as_nanos())
            .map_err(|_| Error::Timing)?,
    };
    bytes.extend(arrival_ns.to_be_bytes());
    let s = picture.settings();
    for value in [s.width, s.height, s.rate_num, s.rate_den, s.bitrate] {
        bytes.extend(value.to_be_bytes());
    }
    bytes.push(1); // Exact limited BT.709 primaries/transfer/matrix, admitted by Picture.
    bytes.push(1); // Centered chroma; EXIF already applied to paired UV pixels.
    if bgra {
        bytes.extend(u32::from_be_bytes(*b"BGRA").to_be_bytes());
        bytes.push(1); // Explicit named sRGB, opaque BGRA8 input.
        bytes.push(1); // Shared SDR sRGB->BT709 limited NV12 conversion v1.
    }
    if bytes.len() != expected {
        return Err(Error::Limit);
    }
    Ok(bytes)
}
