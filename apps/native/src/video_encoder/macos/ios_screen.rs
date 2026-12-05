//! A separate qualified input boundary for iOS. No Mac provenance is forged.
use super::{Codec, Packet, Result, Session, Settings, Time};
use crate::{ios_screen::live::Picture, video_encoder::Error};
#[cfg(test)]
#[path = "ios_screen/fixture.rs"]
pub(crate) mod fixture;
#[path = "ios_screen/original.rs"]
pub(crate) mod original;
pub(crate) struct Encoder<S: Session> {
    codec: Codec<S>,
    key_at: Option<u64>,
}
pub(crate) fn validate(settings: Settings) -> Result<()> {
    settings.frame_bytes()?;
    if settings.rate_den != 1 || settings.rate_num > 15 {
        return Err(Error::Input);
    }
    Ok(())
}
impl<S: Session> Encoder<S> {
    pub(super) fn with_session(settings: Settings, session: S) -> Result<Self> {
        validate(settings)?;
        let mut codec = Codec::with_session(settings, session)?;
        codec.screen = true;
        Ok(Self {
            codec,
            key_at: None,
        })
    }
    pub(crate) fn prime(&mut self) -> Result<()> {
        self.codec.prime()
    }
    pub(crate) fn description(&self) -> Result<&[u8]> {
        self.codec.description()
    }
    pub(crate) fn push(
        &mut self,
        picture: &Picture<'_>,
        time: Time,
        recover: bool,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if picture.settings() != self.codec.settings || !picture.current() {
            self.codec.failed = true;
            return Err(Error::Input);
        }
        let periodic = self
            .key_at
            .is_none_or(|previous| time.timestamp_us.saturating_sub(previous) >= 1_000_000);
        if periodic {
            self.codec.push_key(picture.bytes(), time, true, sink)?;
            self.key_at = Some(time.timestamp_us);
        } else {
            self.codec.push_live(picture.bytes(), time, recover, sink)?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn with_test_session(settings: Settings, session: S) -> Result<Self> {
        Self::with_session(settings, session)
    }
}
#[cfg(target_os = "ios")]
impl Encoder<super::native::Native> {
    pub(crate) fn new(settings: Settings) -> Result<Self> {
        Self::with_session(
            settings,
            super::native::Native::create_ios_screen(settings)?,
        )
    }
}
