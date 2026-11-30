//! Private screen-only codec. Its sole picture entry accepts the converter's
//! qualified pictures. It does not start or own any capture source.
use super::{Codec, Packet, Result, Session, Settings, Time};
use crate::{
    macos_screen::stream::{ChromaLocation, LiveCopy, LiveFrame},
    video_encoder::Error,
    video_source::{Color, Transfer},
};

#[cfg(test)]
#[path = "screen/tests.rs"]
mod tests;
#[cfg(test)]
pub(crate) use tests::session_fixture;

pub(crate) struct Screen<S: Session> {
    codec: Codec<S>,
    original_key_at: Option<u64>,
}
#[cfg(target_os = "macos")]
pub(crate) type NativeScreen = Screen<super::native::Native>;
impl<S: Session> Screen<S> {
    fn with_session(settings: Settings, session: S) -> Result<Self> {
        validate(settings)?;
        let mut codec = Codec::with_session(settings, session)?;
        codec.screen = true;
        Ok(Self {
            codec,
            original_key_at: None,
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
        frame: &LiveFrame<'_>,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.push_qualified(
            frame.settings(),
            frame.color(),
            frame.chroma_location(),
            frame.bytes(),
            time,
            sink,
        )
    }
    pub(crate) fn push_copy(
        &mut self,
        frame: &LiveCopy,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        let Some(bytes) = frame.bytes() else {
            self.codec.failed = true;
            return Err(Error::Input);
        };
        self.push_qualified(
            frame.settings(),
            frame.color(),
            frame.chroma_location(),
            bytes,
            time,
            sink,
        )
    }
    pub(crate) fn push_original(
        &mut self,
        frame: &crate::macos_screen::stream::original::OriginalCopy,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.check_qualified(frame.settings(), frame.color(), frame.chroma_location())?;
        let key = self
            .original_key_at
            .is_none_or(|previous| time.timestamp_us.saturating_sub(previous) >= 2_000_000);
        self.codec.push_key(frame.bytes(), time, key, sink)?;
        if key {
            self.original_key_at = Some(time.timestamp_us);
        }
        Ok(())
    }
    fn push_qualified(
        &mut self,
        settings: Settings,
        color: Color,
        chroma: ChromaLocation,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.check_qualified(settings, color, chroma)?;
        self.codec.push(bytes, time, sink)
    }
    fn check_qualified(
        &mut self,
        settings: Settings,
        color: Color,
        chroma: ChromaLocation,
    ) -> Result<()> {
        if self.codec.failed || !self.codec.primed || self.codec.drained {
            return Err(Error::State);
        }
        // Presentation time/duration are explicit. Original continuity and
        // take provenance are checked by the original writer before this call.
        if settings != self.codec.settings
            || color != Color::Bt709Limited(Transfer::Bt709)
            || chroma != ChromaLocation::Center
        {
            self.codec.failed = true;
            return Err(Error::Input);
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        self.codec.finish(sink)
    }
    #[cfg(test)]
    pub(crate) fn with_test_session(settings: Settings, session: S) -> Result<Self> {
        Self::with_session(settings, session)
    }
}

pub(super) fn validate(settings: Settings) -> Result<()> {
    settings.frame_bytes()?;
    // Camera NV12 also permits a rotated UHD profile. This ScreenCaptureKit
    // route keeps its landscape envelope and integer capture-rate ceiling.
    if settings.height > 2160 || settings.rate_den != 1 {
        return Err(Error::Input);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
impl Screen<super::native::Native> {
    pub(crate) fn new(settings: Settings) -> Result<Self> {
        validate(settings)?;
        Self::with_session(settings, super::native::Native::create_screen(settings)?)
    }
    /// Room live screen: Constrained Baseline (see Native::create_live).
    pub(crate) fn new_live(settings: Settings) -> Result<Self> {
        validate(settings)?;
        Self::with_session(
            settings,
            super::native::Native::create_screen_live(settings)?,
        )
    }
}
