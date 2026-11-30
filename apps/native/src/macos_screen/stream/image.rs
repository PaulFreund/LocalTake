//! A reusable owned copy of an already qualified live conversion. No API can
//! create its proof from arbitrary bytes, colors, timestamps or source keys.
use super::{ChromaLocation, Error, LiveFrame, Meta, Plan, Result, Stamp, clock, frame::Pool};
use crate::{
    video_encoder::Settings,
    video_source::{Color, Transfer},
};
use std::sync::Weak;

#[derive(Clone)]
pub(crate) struct Info {
    meta: Meta,
    timing: Stamp,
    sequence: u64,
    source: Weak<Pool>,
}
impl Info {
    pub(crate) fn from_frame(frame: &LiveFrame<'_>) -> Self {
        Self {
            meta: frame.source_meta(),
            timing: frame.timing(),
            sequence: frame.sequence(),
            source: frame.source_key(),
        }
    }
    pub(crate) fn meta(&self) -> Meta {
        self.meta
    }
    pub(crate) fn timing(&self) -> Stamp {
        self.timing
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.sequence
    }
    pub(crate) fn presentation_us(&self) -> u64 {
        let (low, high) = self.timing.local_bounds_ns();
        (low + (high - low) / 2) / 1000
    }
    pub(crate) fn follows(&self, previous: &Self) -> Result<()> {
        if !Weak::ptr_eq(&self.source, &previous.source) {
            return Err(Error::Changed);
        }
        if self.sequence <= previous.sequence || !clock::follows(self.timing, previous.timing) {
            return Err(Error::Time);
        }
        Ok(())
    }
}

pub(crate) struct LiveCopy {
    settings: Settings,
    bytes: Vec<u8>,
    info: Option<Info>,
}
impl LiveCopy {
    pub(crate) fn new(settings: Settings) -> Result<Self> {
        let size = settings.frame_bytes().map_err(|_| Error::Format)?;
        Plan {
            width: settings.width as usize,
            height: settings.height as usize,
            fps: settings.rate_num,
            cursor: false,
        }
        .validate()?;
        if settings.rate_den != 1 {
            return Err(Error::Format);
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Error::Limit)?;
        bytes.resize(size, 0);
        Ok(Self {
            settings,
            bytes,
            info: None,
        })
    }
    pub(crate) fn copy_from(&mut self, frame: &LiveFrame<'_>) -> Result<()> {
        self.info = None;
        if frame.settings() != self.settings || frame.bytes().len() != self.bytes.len() {
            return Err(Error::Format);
        }
        if frame.color() != Color::Bt709Limited(Transfer::Bt709)
            || frame.chroma_location() != ChromaLocation::Center
        {
            return Err(Error::Color);
        }
        self.bytes.copy_from_slice(frame.bytes());
        self.info = Some(Info::from_frame(frame));
        Ok(())
    }
    pub(crate) fn clear(&mut self) {
        self.info = None;
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
    pub(crate) fn info(&self) -> Option<&Info> {
        self.info.as_ref()
    }
    pub(crate) fn bytes(&self) -> Option<&[u8]> {
        self.info.as_ref().map(|_| self.bytes.as_slice())
    }
    pub(crate) fn color(&self) -> Color {
        Color::Bt709Limited(Transfer::Bt709)
    }
    pub(crate) fn chroma_location(&self) -> ChromaLocation {
        ChromaLocation::Center
    }
}
