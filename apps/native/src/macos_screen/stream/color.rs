//! Private live-only conversion. A borrowed result pins both this one reusable
//! output and its exact source lease; there is no queued copy or original claim.
use super::{Color, Error, Frame, Meta, Plan, Result, Stamp, clock, frame::Pool};
use crate::{
    video_encoder::Settings,
    video_source::{Color as VideoColor, Transfer},
};
use std::sync::Weak;

// Same production arithmetic as the existing Windows screen path, not a copy.
#[path = "../../screen_frame/convert.rs"]
pub(super) mod pixels;
#[cfg(test)]
#[path = "color_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChromaLocation {
    Center,
}

pub(crate) struct LiveConverter {
    plan: Plan,
    settings: Settings,
    bytes: Vec<u8>,
    source: Option<Weak<Pool>>,
    previous: Option<(u64, Stamp)>,
    failed: Option<Error>,
}
impl LiveConverter {
    pub(crate) fn new(plan: Plan, settings: Settings) -> Result<Self> {
        plan.validate()?;
        let count = settings.frame_bytes().map_err(|_| Error::Format)?;
        if settings.width as usize != plan.width
            || settings.height as usize != plan.height
            || settings.rate_num != plan.fps
            || settings.rate_den != 1
        {
            return Err(Error::Format);
        }
        // Plan caps this single allocation at12,441,600 bytes (2160p NV12).
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(count).map_err(|_| Error::Limit)?;
        bytes.resize(count, 0);
        Ok(Self {
            plan,
            settings,
            bytes,
            source: None,
            previous: None,
            failed: None,
        })
    }
    pub(crate) fn convert<'a>(&'a mut self, frame: &'a Frame) -> Result<LiveFrame<'a>> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = self.admit(frame);
        if let Err(error) = result {
            self.failed = Some(error);
            return Err(error);
        }
        Ok(LiveFrame {
            bytes: &self.bytes,
            source: frame,
            settings: self.settings,
        })
    }
    fn admit(&mut self, frame: &Frame) -> Result<()> {
        if frame.plan() != self.plan {
            return Err(Error::Format);
        }
        let source = frame.source();
        // A Weak keeps allocation identity stable without retaining pool bytes.
        if self
            .source
            .as_ref()
            .is_some_and(|old| !Weak::ptr_eq(old, &source))
        {
            return Err(Error::Changed);
        }
        let stamp = frame.timing().ok_or(Error::Time)?;
        if stamp.source() != frame.meta().pts
            || self.previous.is_some_and(|(sequence, previous)| {
                frame.sequence() <= sequence || !clock::follows(stamp, previous)
            })
        {
            return Err(Error::Time);
        }
        if frame.meta().color != Color::Srgb {
            return Err(Error::Color);
        }
        pixels::convert(
            self.plan.width,
            self.plan.height,
            frame.bytes(),
            &mut self.bytes,
        )
        .map_err(|error| match error {
            pixels::Error::Geometry => Error::Format,
            pixels::Error::Alpha => Error::Alpha,
        })?;
        self.source = Some(source);
        self.previous = Some((frame.sequence(), stamp));
        Ok(())
    }
}

/// Tightly packed, progressive NV12, BT.709 primaries/transfer/matrix and
/// narrow range; centered 2x2 chroma. The future encoder must signal this siting.
/// Raw source metadata retains BGRA/sRGB facts; it is not output color metadata.
pub(crate) struct LiveFrame<'a> {
    bytes: &'a [u8],
    source: &'a Frame,
    settings: Settings,
}
impl LiveFrame<'_> {
    /// Exact qualified sRGB BGRA borrow for a local thumbnail only. The
    /// converter and source lease remain borrowed by this same LiveFrame.
    pub(in crate::macos_screen) fn source_pixels(&self) -> &[u8] {
        self.source.bytes()
    }
    pub(super) fn origin(&self) -> Option<std::time::Instant> {
        self.source.origin()
    }
    pub(super) fn plan(&self) -> Plan {
        self.source.plan()
    }
    pub(super) fn source_key(&self) -> Weak<Pool> {
        self.source.source()
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        self.bytes
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
    pub(crate) fn color(&self) -> VideoColor {
        VideoColor::Bt709Limited(Transfer::Bt709)
    }
    pub(crate) fn chroma_location(&self) -> ChromaLocation {
        ChromaLocation::Center
    }
    pub(crate) fn source_meta(&self) -> Meta {
        self.source.meta()
    }
    pub(crate) fn timing(&self) -> Stamp {
        self.source.timing().unwrap()
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.source.sequence()
    }
}
