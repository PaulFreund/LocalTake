//! The existing core feed bounds bytes/frames and handles RTP elsewhere. No
//! additional queue, packet batch, async network wait or original writer here.
use super::*;
use crate::{
    ios_screen::live::Output,
    video_encoder::{self, Error as CodecError},
};
use localtake_native_core::live::Source;
pub(super) struct Sink {
    lease: Lease,
    revision: u64,
    source: Option<Source>,
    config: Vec<u8>,
    epoch: u64,
    end_us: Option<u64>,
    previous_us: Option<u64>,
    previous_sequence: Option<u64>,
}
impl Sink {
    pub(super) fn new(lease: Lease, revision: u64) -> Self {
        Self {
            lease,
            revision,
            source: None,
            config: Vec::new(),
            epoch: 0,
            end_us: None,
            previous_us: None,
            previous_sequence: None,
        }
    }
    pub(super) fn push(&mut self, output: Output<'_>) -> video_encoder::Result<()> {
        let result = self.push_inner(output);
        if result.is_err() {
            self.lease.0.close(Some(Error::Platform));
            self.source.take();
        }
        result
    }
    fn push_inner(&mut self, output: Output<'_>) -> video_encoder::Result<()> {
        if !self.lease.0.current(self.revision) {
            return Err(CodecError::Sink);
        }
        let packet = &output.packet;
        if output.presentation_origin != self.lease.origin()
            || output.epoch == 0
            || output.description.is_empty()
            || output.description.len() > 65536
            || packet.bytes.is_empty()
            || packet.bytes.len() > 1024 * 1024
            || packet.duration_us == 0
            || packet.duration_us > 1_000_000
            || packet.timestamp_us > 9_007_199_254_740_991
            || packet
                .timestamp_us
                .checked_add(u64::from(packet.duration_us))
                .is_none_or(|end| end > 9_007_199_254_740_991)
            || self
                .previous_us
                .is_some_and(|previous| packet.timestamp_us <= previous)
            || self
                .previous_sequence
                .is_some_and(|previous| output.source_sequence < previous)
        {
            return Err(CodecError::Input);
        }
        if output.epoch != self.epoch {
            if output.epoch != self.epoch.checked_add(1).ok_or(CodecError::Limit)? || !packet.key {
                return Err(CodecError::Input);
            }
            self.source.take();
            let stop = self.lease.0.lock().output.take();
            if let Some(stop) = stop {
                stop.close();
            }
            let source = self
                .lease
                .0
                .screen
                .source_at_revision(self.revision, output.description)
                .ok_or(CodecError::Bitstream)?;
            {
                let mut state = self.lease.0.lock();
                if state.closing {
                    drop(state);
                    source.stopper().close();
                    return Err(CodecError::Sink);
                }
                state.output = Some(source.stopper());
                state.stats.epochs = state.stats.epochs.saturating_add(1);
            }
            self.source = Some(source);
            self.config.clear();
            self.config.extend_from_slice(output.description);
            self.epoch = output.epoch;
        } else if self.config != output.description || self.end_us != Some(packet.timestamp_us) {
            return Err(CodecError::Input);
        }
        // Source::frame_at_revision performs bounded, nonblocking admission and
        // validates the actual AVCC/IDR. Its void result is not an acknowledgement.
        self.source
            .as_mut()
            .ok_or(CodecError::State)?
            .frame_at_revision(
                self.revision,
                packet.timestamp_us,
                packet.key,
                &packet.bytes,
            );
        if !self.lease.0.screen.state().error.is_empty() {
            return Err(CodecError::Bitstream);
        }
        if !self.lease.0.current(self.revision) {
            return Err(CodecError::Sink);
        }
        let mut state = self.lease.0.lock();
        if state.closing {
            return Err(CodecError::Sink);
        }
        state.stats.attempted_frames = state.stats.attempted_frames.saturating_add(1);
        state.stats.last_presentation_us = Some(packet.timestamp_us);
        state.stats.last_native_meta = Some(output.source);
        state.stats.last_source_sequence = Some(output.source_sequence);
        self.end_us = Some(packet.timestamp_us + u64::from(packet.duration_us));
        self.previous_us = Some(packet.timestamp_us);
        self.previous_sequence = Some(output.source_sequence);
        Ok(())
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.stopper().close();
        }
    }
}
