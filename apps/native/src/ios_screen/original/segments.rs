//! Bounded encoded segments of an explicitly proposed presentation window.
//! No acquisition-clock qualification, archive writes or Complete conversion.
use super::input::{Input, Prefix};
use crate::ios_screen::{Error, Result, frames::ordered::Frame};
use crate::video_encoder::{
    Packet, Settings, Time,
    macos::{Session, ios_screen::original::Encoder},
};
use localtake_native_core::{PreparedTake, StartedTake, StoppedTake};
use std::sync::Arc;
use uuid::Uuid;

const MAX_PACKETS: usize = 256;
const MAX_BYTES: usize = 16 * 1024 * 1024;
#[derive(Clone, Copy)]
struct Info {
    source: Uuid,
    sequence: u64,
    settings: Settings,
}
/// Owned compressed bytes only. Qualification remains zero in every packet's
/// SEI. This is not a durable original segment or an acquisition-coverage proof.
pub(in crate::ios_screen) struct Segment {
    prepared: PreparedTake,
    info: Info,
    index: u32,
    config: Arc<[u8]>,
    start_us: u64,
    end_us: u64,
    bytes: usize,
    packets: Vec<Packet>,
}
impl Segment {
    pub(in crate::ios_screen) fn prepared(&self) -> &PreparedTake {
        &self.prepared
    }
    pub(in crate::ios_screen) fn source_id(&self) -> Uuid {
        self.info.source
    }
    pub(in crate::ios_screen) fn first_sequence(&self) -> u64 {
        self.info.sequence
    }
    pub(in crate::ios_screen) fn settings(&self) -> Settings {
        self.info.settings
    }
    pub(in crate::ios_screen) fn index(&self) -> u32 {
        self.index
    }
    pub(in crate::ios_screen) fn description(&self) -> &[u8] {
        &self.config
    }
    pub(in crate::ios_screen) fn start_us(&self) -> u64 {
        self.start_us
    }
    pub(in crate::ios_screen) fn duration_us(&self) -> u64 {
        self.end_us - self.start_us
    }
    pub(in crate::ios_screen) fn byte_len(&self) -> usize {
        self.bytes
    }
    pub(in crate::ios_screen) fn packets(&self) -> &[Packet] {
        &self.packets
    }
    pub(super) fn into_packets(self) -> Vec<Packet> {
        self.packets
    }
}
pub(in crate::ios_screen) struct Draft<S: Session> {
    input: Input,
    codec: Option<Encoder<S>>,
    config: Arc<[u8]>,
    pending: Option<Segment>,
    next_index: u32,
    failed: bool,
    finished: bool,
}
impl<S: Session> Draft<S> {
    /// Construct on the consumer thread. Validate the genuine start before
    /// priming the supplied codec; no native codec factory is registered here.
    pub(in crate::ios_screen) fn new(
        mut input: Input,
        start: StartedTake,
        mut codec: Encoder<S>,
    ) -> Result<Self> {
        input.start(start)?;
        codec.prime().map_err(|_| Error::Platform)?;
        let config = Arc::from(codec.description().map_err(|_| Error::Platform)?);
        Ok(Self {
            input,
            codec: Some(codec),
            config,
            pending: None,
            next_index: 0,
            failed: false,
            finished: false,
        })
    }
    fn guarded<T>(&mut self, operation: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.failed || self.finished {
            return Err(Error::State);
        }
        let result = operation(self);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub(in crate::ios_screen) fn frame(
        &mut self,
        frame: &Frame,
        proposed: Time,
        sink: &mut impl FnMut(Segment) -> Result<()>,
    ) -> Result<()> {
        self.guarded(|this| {
            let sample = this.input.frame(frame, proposed)?;
            let info = Info {
                source: sample.source_id(),
                sequence: sample.picture().source_sequence(),
                settings: sample.picture().settings(),
            };
            let mut packet = None;
            this.codec
                .as_mut()
                .ok_or(Error::State)?
                .push_sample(&sample, &mut |p| {
                    packet = Some(p);
                    Ok(())
                })
                .map_err(|_| Error::Platform)?;
            this.packet(packet.ok_or(Error::State)?, info, sink)
        })
    }
    fn packet(
        &mut self,
        packet: Packet,
        info: Info,
        sink: &mut impl FnMut(Segment) -> Result<()>,
    ) -> Result<()> {
        if packet.key
            && self
                .pending
                .as_ref()
                .is_some_and(|p| packet.timestamp_us.saturating_sub(p.start_us) >= 2_000_000)
        {
            self.flush(sink)?;
        }
        let count = self.pending.as_ref().map_or(0, |p| p.packets.len());
        let bytes = self.pending.as_ref().map_or(0, |p| p.bytes);
        if count >= MAX_PACKETS || packet.bytes.len() > MAX_BYTES - bytes {
            return Err(Error::Loss);
        }
        let end = packet
            .timestamp_us
            .checked_add(u64::from(packet.duration_us))
            .ok_or(Error::Time)?;
        if self.pending.is_none() {
            if !packet.key {
                return Err(Error::Format);
            }
            self.pending = Some(Segment {
                prepared: self.input.prepared().clone(),
                info,
                index: self.next_index,
                config: self.config.clone(),
                start_us: packet.timestamp_us,
                end_us: end,
                bytes: 0,
                packets: Vec::new(),
            });
        }
        let pending = self.pending.as_mut().unwrap();
        pending.bytes += packet.bytes.len();
        pending.end_us = end;
        pending.packets.push(packet);
        Ok(())
    }
    fn flush(&mut self, sink: &mut impl FnMut(Segment) -> Result<()>) -> Result<()> {
        if let Some(pending) = self.pending.take() {
            let next = self.next_index.checked_add(1).ok_or(Error::State)?;
            // Ownership passes once. A rejected/uncertain sink call is never
            // retried; an accepted earlier segment remains the caller's prefix.
            sink(pending)?;
            self.next_index = next;
        }
        Ok(())
    }
    /// Codec destruction precedes the final sink call. Accepted pending bytes
    /// may be delivered after an input/stop/codec fault as an explicit partial
    /// prefix, but an error never returns a successful Prefix. Sink acceptance
    /// and Prefix still do not prove an archive flush, SDK retirement or join.
    pub(in crate::ios_screen) fn finish(
        &mut self,
        input: Result<()>,
        stop: Option<&StoppedTake>,
        sink: &mut impl FnMut(Segment) -> Result<()>,
    ) -> Result<Prefix> {
        if self.finished {
            return Err(Error::State);
        }
        self.finished = true;
        let result = input.and_then(|()| {
            if self.failed {
                return Err(Error::State);
            }
            let prefix = self.input.stop(stop.ok_or(Error::State)?)?;
            self.codec
                .as_mut()
                .ok_or(Error::State)?
                .finish(&mut |_| Err(crate::video_encoder::Error::State))
                .map_err(|_| Error::Platform)?;
            Ok(prefix)
        });
        drop(self.codec.take());
        let flushed = self.flush(sink);
        if result.is_err() || flushed.is_err() {
            self.failed = true;
        }
        result.and_then(|prefix| flushed.map(|()| prefix))
    }
}
#[cfg(test)]
mod tests;
