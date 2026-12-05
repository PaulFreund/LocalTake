//! Exact-geometry SDR Screen conversion and source-clock admission. This is
//! deliberately independent of the small/throttled UI preview. It supplies no
//! synthetic cadence, capture permission, room owner or source factory.
use super::{screen_capture, video_encoder::Settings, video_source::DeviceClock};
use localtake_native_core::Quality;
use std::time::Instant;
#[path = "screen_frame/convert.rs"]
mod convert;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Geometry,
    Quality,
    Color,
    Alpha,
    Clock,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Geometry => "Screen benötigt unveränderte gerade Bildmaße von 16×16 bis 3840×2160.",
            Self::Quality => "Screen überschreitet das gewählte Originalprofil. Größeres Profil ausdrücklich wählen.",
            Self::Color => "SDR-sRGB/BT.709-Farbe der Screen-Quelle ist nicht bestätigt.",
            Self::Alpha => "Screen enthält nicht deckende Pixel. Keine stille Alpha-Verwerfung.",
            Self::Clock => "Screen-QPC-/Raumzeit oder monotone Bildfolge ist nicht bestätigt.",
        })
    }
}
impl std::error::Error for Error {}
pub(crate) type Result<T> = std::result::Result<T, Error>;

/// The producer must establish this contract; BGRA8 storage alone does not
/// establish source primaries/transfer or exclude HDR clipping.
#[derive(Clone, Copy)]
pub(crate) enum Color {
    Unconfirmed,
    OpaqueSdrSrgb709,
}
#[derive(Clone, Copy)]
pub(crate) struct Profile {
    settings: Settings,
}
impl Profile {
    pub(crate) fn settings(self) -> Settings {
        self.settings
    }
    pub(crate) fn new(width: u32, height: u32, quality: Quality) -> Result<Self> {
        let (max_w, max_h, bitrate) = match quality {
            Quality::P720 => (1280, 720, 8_000_000),
            Quality::P1080 => (1920, 1080, 20_000_000),
            Quality::P2160 => (3840, 2160, 50_000_000),
        };
        let settings = Settings {
            width,
            height,
            rate_num: 30,
            rate_den: 1,
            bitrate,
        };
        settings.frame_bytes().map_err(|_| Error::Geometry)?;
        if width > max_w || height > max_h {
            return Err(Error::Quality);
        }
        Ok(Self { settings })
    }
    pub(crate) fn convert(
        &self,
        width: u32,
        height: u32,
        bytes: &[u8],
        color: Color,
    ) -> Result<Vec<u8>> {
        if !matches!(color, Color::OpaqueSdrSrgb709) {
            return Err(Error::Color);
        }
        let (w, h) = (self.settings.width as usize, self.settings.height as usize);
        if width != self.settings.width
            || height != self.settings.height
            || bytes.len() != w * h * 4
        {
            return Err(Error::Geometry);
        }
        let mut output = vec![0; self.settings.frame_bytes().map_err(|_| Error::Geometry)?];
        convert::convert(w, h, bytes, &mut output).map_err(|error| match error {
            convert::Error::Geometry => Error::Geometry,
            convert::Error::Alpha => Error::Alpha,
        })?;
        Ok(output)
    }
}
pub(crate) struct Frame {
    /// Unmodified original compositor value; never a callback arrival time.
    pub(crate) qpc_100ns: i64,
    pub(crate) local_us: u64,
    pub(crate) nv12: Vec<u8>,
}
pub(crate) struct Bridge {
    profile: Profile,
    origin: Instant,
    clock: DeviceClock,
    last: Option<(i64, u64)>,
    failed: Option<Error>,
}
impl Bridge {
    pub(crate) fn new(
        profile: Profile,
        origin: Instant,
        before: Instant,
        qpc_100ns: i64,
        after: Instant,
    ) -> Result<Self> {
        let clock = DeviceClock::new(origin, before, qpc_100ns, after).map_err(|_| Error::Clock)?;
        Ok(Self {
            profile,
            origin,
            clock,
            last: None,
            failed: None,
        })
    }
    pub(crate) fn frame(
        &mut self,
        frame: &screen_capture::Frame,
        now: Instant,
        color: Color,
    ) -> Result<Frame> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = (|| {
            let now_us = u64::try_from(
                now.checked_duration_since(self.origin)
                    .ok_or(Error::Clock)?
                    .as_micros(),
            )
            .map_err(|_| Error::Clock)?;
            let qpc = u64::try_from(frame.at_hns).map_err(|_| Error::Clock)?;
            if qpc == 0 {
                return Err(Error::Clock);
            }
            let local_us = self.clock.local_us(qpc, now_us).map_err(|_| Error::Clock)?;
            if self
                .last
                .is_some_and(|(raw, local)| frame.at_hns <= raw || local_us <= local)
            {
                return Err(Error::Clock);
            }
            let nv12 = self
                .profile
                .convert(frame.width, frame.height, &frame.bytes, color)?;
            self.last = Some((frame.at_hns, local_us));
            Ok(Frame {
                qpc_100ns: frame.at_hns,
                local_us,
                nv12,
            })
        })();
        self.failed = result.as_ref().err().copied();
        result
    }
}

#[cfg(test)]
#[path = "../../../tests/windows-screen-track/frame_tests.rs"]
mod tests;
