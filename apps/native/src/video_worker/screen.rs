//! Screen-only source provenance, persisted in each AVC access unit. Holds are
//! presentation pictures of an earlier measured frame, never new source times.
use super::super::video_encoder::{self, Packet};
use std::collections::VecDeque;
pub(crate) const UUID: [u8; 16] = [
    0x83, 0x74, 0x38, 0x55, 0x4d, 0x65, 0x4f, 0x7c, 0x95, 0xd4, 0x0b, 0x4a, 0x67, 0x1d, 0x01, 0x55,
];
pub(crate) const HOLD_US: u32 = 500_000;
pub(crate) const LOOKAHEAD_US: u64 = 100_000;
const MAX_TIME: u64 = 9_007_199_254_740_991;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Captured,
    Held,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) kind: Kind,
    pub(crate) qpc_100ns: i64,
    pub(crate) source_us: u64,
}
impl Origin {
    pub(crate) fn validate(self, at: u64, duration: u32) -> video_encoder::Result<()> {
        if self.qpc_100ns <= 0
            || self.source_us > at
            || at > MAX_TIME
            || duration == 0
            || duration > HOLD_US
            || at
                .checked_add(u64::from(duration))
                .is_none_or(|n| n > MAX_TIME)
            || (self.kind == Kind::Captured) != (self.source_us == at)
        {
            return Err(video_encoder::Error::Timing);
        }
        Ok(())
    }
}
struct Pending {
    at: u64,
    duration: u32,
    origin: Origin,
    key: bool,
}
#[derive(Default)]
pub(super) struct Mux {
    pending: VecDeque<Pending>,
    last: Option<Origin>,
    key_at: Option<u64>,
}
impl Mux {
    pub(super) fn accept(
        &mut self,
        at: u64,
        duration: u32,
        origin: Origin,
    ) -> video_encoder::Result<bool> {
        origin.validate(at, duration)?;
        if self.pending.len() >= video_encoder::MAX_PENDING {
            return Err(video_encoder::Error::Limit);
        }
        if let Some(last) = self.last {
            let valid = match origin.kind {
                Kind::Captured => {
                    origin.qpc_100ns > last.qpc_100ns && origin.source_us > last.source_us
                }
                Kind::Held => {
                    origin.qpc_100ns == last.qpc_100ns && origin.source_us == last.source_us
                }
            };
            if !valid {
                return Err(video_encoder::Error::Timing);
            }
        }
        let key = match self.key_at {
            None => true,
            Some(previous) => {
                at.checked_sub(previous)
                    .ok_or(video_encoder::Error::Timing)?
                    >= 2_000_000
            }
        };
        if key {
            self.key_at = Some(at);
        }
        self.last = Some(origin);
        self.pending.push_back(Pending {
            at,
            duration,
            origin,
            key,
        });
        Ok(key)
    }
    pub(super) fn packet(&mut self, mut p: Packet) -> video_encoder::Result<Packet> {
        let item = self
            .pending
            .pop_front()
            .ok_or(video_encoder::Error::Timing)?;
        if item.at != p.timestamp_us || item.duration != p.duration_us || item.key && !p.key {
            return Err(video_encoder::Error::Timing);
        }
        let mut payload = UUID.to_vec();
        payload.push(1);
        payload.push(if item.origin.kind == Kind::Captured {
            0
        } else {
            1
        });
        payload.extend(item.origin.qpc_100ns.to_be_bytes());
        payload.extend(item.origin.source_us.to_be_bytes());
        payload.extend(item.at.to_be_bytes());
        payload.extend(item.duration.to_be_bytes());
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
        // Keep a native AUD first and native buffering-period/timing SEI before
        // our message. Insert immediately before the first VCL, preserving all
        // codec-produced prefix NALs and opaque VCL bytes in their original order.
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
    pub(super) fn empty(&self) -> bool {
        self.pending.is_empty()
    }
}
#[cfg(test)]
#[path = "../../../../tests/windows-screen-cadence/provenance_tests.rs"]
mod tests;
