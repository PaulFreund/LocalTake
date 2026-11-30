//! Ordered iOS pixel input, without the live FPS/cadence policy. The caller
//! supplies codec presentation intervals; this does not map acquisition time.
//! No native factory or recorder route is enabled before clock qualification.
use super::super::{Codec, Session};
use crate::{
    ios_screen::{OriginalPicture, OriginalSample},
    video_encoder::{Error, Packet, Result, Settings, Time},
};
#[cfg(test)]
#[path = "original/fixture.rs"]
pub(crate) mod fixture;
#[path = "original/metadata.rs"]
mod metadata;

struct Binding {
    source: uuid::Uuid,
    take: uuid::Uuid,
    sequence: u64,
}

pub(crate) struct Encoder<S: Session> {
    codec: Codec<S>,
    key_at: Option<u64>,
    binding: Option<Binding>,
}
impl<S: Session> Encoder<S> {
    fn with_session(settings: Settings, session: S) -> Result<Self> {
        settings.frame_bytes()?;
        let mut codec = Codec::with_session(settings, session)?;
        codec.screen = true;
        Ok(Self {
            codec,
            key_at: None,
            binding: None,
        })
    }
    pub(crate) fn prime(&mut self) -> Result<()> {
        self.codec.prime()
    }
    pub(crate) fn description(&self) -> Result<&[u8]> {
        self.codec.description()
    }
    /// The original input owns the explicit interval; callers cannot replace
    /// it at the codec boundary. Metadata marks it as an unqualified proposal.
    pub(crate) fn push_sample(
        &mut self,
        sample: &OriginalSample<'_>,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if self.codec.failed {
            return Err(Error::State);
        }
        let sequence = sample.picture().source_sequence();
        let source = sample.source_id();
        let take = sample.prepared().token();
        let valid = self.binding.as_ref().map_or(sequence == 1, |previous| {
            previous.source == source
                && previous.take == take
                && previous.sequence.checked_add(1) == Some(sequence)
        });
        if !valid {
            self.codec.failed = true;
            return Err(Error::Input);
        }
        let payload = match metadata::payload(sample) {
            Ok(payload) => payload,
            Err(error) => {
                self.codec.failed = true;
                return Err(error);
            }
        };
        let time = sample.time();
        let mut emitted = 0;
        let result = self.push_picture(sample.picture(), time, &mut |packet| {
            if emitted != 0
                || packet.timestamp_us != time.timestamp_us
                || packet.duration_us != time.duration_us
            {
                return Err(Error::Timing);
            }
            emitted += 1;
            sink(crate::video_encoder::provenance::insert(packet, &payload)?)
        });
        if let Err(error) = result {
            self.codec.failed = true;
            return Err(error);
        }
        if emitted != 1 {
            self.codec.failed = true;
            return Err(Error::Timing);
        }
        self.binding = Some(Binding {
            source,
            take,
            sequence,
        });
        Ok(())
    }
    fn push_picture(
        &mut self,
        picture: &OriginalPicture<'_>,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if picture.settings() != self.codec.settings {
            self.codec.failed = true;
            return Err(Error::Input);
        }
        let key = self
            .key_at
            .is_none_or(|previous| time.timestamp_us.saturating_sub(previous) >= 2_000_000);
        self.codec.push_key(picture.bytes(), time, key, sink)?;
        if key {
            self.key_at = Some(time.timestamp_us);
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        self.codec.finish(sink)
    }
    /// Compatibility for existing pixel/codec tests; production takes only
    /// bound Sample input, never a free picture plus replacement timestamp.
    #[cfg(test)]
    pub(crate) fn push(
        &mut self,
        picture: &OriginalPicture<'_>,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if self.binding.is_some() {
            self.codec.failed = true;
            return Err(Error::State);
        }
        self.push_picture(picture, time, sink)
    }
}
