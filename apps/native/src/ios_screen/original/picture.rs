//! Pixel-only admission of the ordered original prefix. No live cadence or
//! active-source check: an admitted copy remains readable during retirement.
//! This does NOT qualify ReplayKit's acquisition clock or bind a recording take.
use crate::ios_screen::{
    Error, Result,
    frames::{
        Chroma, Meta, Orientation, Plan,
        bgra::{self, Storage},
        ordered::Frame,
    },
    live::{output_plan, source_xy},
};
use crate::{
    video_encoder::Settings,
    video_source::{Color, Transfer},
};

pub(in crate::ios_screen) struct Converter {
    settings: Settings,
    scratch: Vec<u8>,
    converted: Vec<u8>,
    next_sequence: u64,
    failed: bool,
}
impl Converter {
    pub(in crate::ios_screen) fn new(settings: Settings) -> Result<Self> {
        settings.frame_bytes().map_err(|_| Error::Format)?;
        Ok(Self {
            settings,
            scratch: Vec::new(),
            converted: Vec::new(),
            next_sequence: 1,
            failed: false,
        })
    }
    fn prepare(&mut self, frame: &Frame) -> Result<Plan> {
        if frame.sequence() != self.next_sequence {
            return Err(Error::Loss);
        }
        self.next_sequence.checked_add(1).ok_or(Error::State)?;
        let output = output_plan(frame.plan(), frame.meta().orientation)?;
        let count = output.bytes()?;
        if (output.width, output.height)
            != (self.settings.width as usize, self.settings.height as usize)
            || frame.bytes().len() != frame.storage().bytes(frame.plan())?
            || (frame.storage() == Storage::Nv12
                && (frame.color() != Color::Bt709Limited(Transfer::Bt709)
                    || frame.chroma() != Chroma::Center))
        {
            return Err(Error::Format);
        }
        if frame.storage() == Storage::BgraSrgb && self.converted.is_empty() {
            self.converted
                .try_reserve_exact(count)
                .map_err(|_| Error::Format)?;
            self.converted.resize(count, 0);
        }
        if frame.meta().orientation != Orientation::Exif(1) && self.scratch.is_empty() {
            self.scratch
                .try_reserve_exact(count)
                .map_err(|_| Error::Format)?;
            self.scratch.resize(count, 0);
        }
        Ok(output)
    }
    pub(in crate::ios_screen) fn convert<'a>(
        &'a mut self,
        frame: &'a Frame,
    ) -> Result<Picture<'a>> {
        if self.failed {
            return Err(Error::State);
        }
        let output = match self.prepare(frame) {
            Ok(output) => output,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        let Orientation::Exif(exif) = frame.meta().orientation else {
            unreachable!("orientation admitted before indexing")
        };
        let source: &[u8] = if frame.storage() == Storage::BgraSrgb {
            if let Err(error) = bgra::convert(frame.plan(), frame.bytes(), &mut self.converted) {
                self.failed = true;
                return Err(error);
            }
            &self.converted
        } else {
            frame.bytes()
        };
        if exif != 1 {
            let raw = frame.plan();
            let base = raw.width * raw.height;
            for (width, height, components, start) in [
                (output.width, output.height, 1, 0),
                (output.width / 2, output.height / 2, 2, base),
            ] {
                for y in 0..height {
                    for x in 0..width {
                        let (sx, sy) =
                            source_xy(exif, x, y, raw.width / components, raw.height / components);
                        let from = start + (sy * (raw.width / components) + sx) * components;
                        let to = start + (y * width + x) * components;
                        self.scratch[to..to + components]
                            .copy_from_slice(&source[from..from + components]);
                    }
                }
            }
        }
        self.next_sequence += 1;
        Ok(Picture {
            bytes: if exif == 1 { source } else { &self.scratch },
            source: frame,
            settings: self.settings,
        })
    }
}
/// Only Converter can construct this borrow: exact oriented NV12, limited
/// BT.709 transfer/matrix/primaries and centered UV. Metadata remains raw.
/// Its sequence check is local ordering, not SDK/source/take provenance.
pub(crate) struct Picture<'a> {
    bytes: &'a [u8],
    source: &'a Frame,
    settings: Settings,
}
impl Picture<'_> {
    pub(crate) fn bytes(&self) -> &[u8] {
        self.bytes
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
    pub(crate) fn source_meta(&self) -> Meta {
        self.source.meta()
    }
    pub(crate) fn source_sequence(&self) -> u64 {
        self.source.sequence()
    }
    pub(crate) fn source_plan(&self) -> Plan {
        self.source.plan()
    }
    pub(crate) fn source_storage(&self) -> Storage {
        self.source.storage()
    }
}
