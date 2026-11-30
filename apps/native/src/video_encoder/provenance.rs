//! Existing bounded AVC SEI insertion shared by native original adapters.
use super::{self as video_encoder, Packet};
pub(crate) fn insert(mut p: Packet, payload: &[u8]) -> video_encoder::Result<Packet> {
    if payload.is_empty() || payload.len() > 254 {
        return Err(video_encoder::Error::Limit);
    }
    let mut rbsp = vec![5, payload.len() as u8];
    rbsp.extend(payload);
    rbsp.push(0x80);
    let mut nal = vec![6];
    let mut zeros = 0;
    for v in rbsp {
        if zeros >= 2 && v <= 3 {
            nal.push(3);
            zeros = 0;
        }
        nal.push(v);
        zeros = if v == 0 { zeros + 1 } else { 0 };
    }
    if p.bytes
        .len()
        .checked_add(nal.len() + 4)
        .is_none_or(|n| n > video_encoder::MAX_PACKET)
    {
        return Err(video_encoder::Error::Limit);
    }
    // Preserve codec prefix NALs and opaque VCL order. Use AVC lengths,
    // never scan opaque bytes for Annex-B markers.
    let mut insert = 0usize;
    loop {
        let len = p
            .bytes
            .get(insert..insert + 4)
            .ok_or(video_encoder::Error::Bitstream)?;
        let len = u32::from_be_bytes(len.try_into().unwrap()) as usize;
        let end = insert
            .checked_add(4)
            .and_then(|n| n.checked_add(len))
            .filter(|end| len > 0 && *end <= p.bytes.len())
            .ok_or(video_encoder::Error::Bitstream)?;
        if matches!(p.bytes[insert + 4] & 31, 1 | 5) {
            break;
        }
        insert = end;
    }
    let mut bytes = Vec::with_capacity(p.bytes.len() + nal.len() + 4);
    bytes.extend_from_slice(&p.bytes[..insert]);
    bytes.extend((nal.len() as u32).to_be_bytes());
    bytes.extend(nal);
    bytes.extend_from_slice(&p.bytes[insert..]);
    p.bytes = bytes;
    Ok(p)
}
