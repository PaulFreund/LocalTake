//! Test-only bridge from the existing synchronous Windows encoder to the
//! private Mac codec contract. Actual SDK/callback/VideoToolbox remain untested.
use crate::video_encoder::{
    self, Error, Settings, Time,
    macos::{Encoded, MediaTime, Session},
    windows::Encoder,
};

pub(super) struct Codec {
    encoder: Encoder,
    settings: Settings,
    sps: Vec<u8>,
    pps: Vec<u8>,
}
impl Codec {
    pub(super) fn new(settings: Settings) -> video_encoder::Result<Self> {
        let encoder = Encoder::new_screen_sdr(settings)?;
        let avcc = encoder.description();
        if avcc.len() < 12 || avcc[..6] != [1, 66, avcc[2], avcc[3], 255, 225] {
            return Err(Error::Bitstream);
        }
        let n = u16::from_be_bytes([avcc[6], avcc[7]]) as usize;
        let start = 8 + n;
        if start + 3 > avcc.len() || avcc[start] != 1 {
            return Err(Error::Bitstream);
        }
        let m = u16::from_be_bytes([avcc[start + 1], avcc[start + 2]]) as usize;
        if start + 3 + m != avcc.len() {
            return Err(Error::Bitstream);
        }
        let sps = avcc[8..start].to_vec();
        let pps = avcc[start + 3..].to_vec();
        Ok(Self {
            encoder,
            settings,
            sps,
            pps,
        })
    }
    pub(super) fn parameters(&self) -> (Vec<u8>, Vec<u8>) {
        (self.sps.clone(), self.pps.clone())
    }
}
impl Session for Codec {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> video_encoder::Result<Encoded> {
        if key {
            self.encoder.request_keyframe()?;
        }
        let mut packets = Vec::new();
        self.encoder.push(bytes, time, &mut |p| {
            packets.push(p);
            Ok(())
        })?;
        // The Mac Session contract is synchronous. A host codec that buffers
        // cannot be papered over by inventing output/timestamps in this bridge.
        if packets.len() != 1 {
            return Err(Error::Timing);
        }
        let p = packets.pop().unwrap();
        if p.timestamp_us != time.timestamp_us || p.duration_us != time.duration_us || key && !p.key
        {
            return Err(Error::Timing);
        }
        Ok(Encoded {
            pts: MediaTime::from_us(p.timestamp_us),
            duration: MediaTime::from_us(u64::from(p.duration_us)),
            dts: MediaTime::default(),
            width: self.settings.width,
            height: self.settings.height,
            sps: self.sps.clone(),
            pps: self.pps.clone(),
            nal_width: 4,
            avc: p.bytes,
        })
    }
    fn complete(&mut self) -> video_encoder::Result<()> {
        self.encoder.finish(&mut |_| Err(Error::Timing))
    }
    fn reset(&mut self) -> video_encoder::Result<()> {
        let next = Self::new(self.settings)?;
        if next.sps != self.sps || next.pps != self.pps {
            return Err(Error::Bitstream);
        }
        *self = next;
        Ok(())
    }
}
