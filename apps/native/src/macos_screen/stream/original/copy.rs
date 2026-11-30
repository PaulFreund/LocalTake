//! One immutable owned original picture. Only a bound OriginalFrame can create
//! it; raw/live bytes cannot manufacture take, room clock or consent evidence.
use super::{Error, OriginalFrame, Result};
use crate::{
    macos_screen::stream::{ChromaLocation, Info, LiveCopy, Plan},
    video_encoder::Settings,
    video_source::Color,
};
use std::time::Instant;
pub(crate) struct OriginalCopy {
    image: LiveCopy,
    origin: Instant,
    take: uuid::Uuid,
    revision: u64,
    plan: Plan,
}
impl OriginalCopy {
    pub(crate) fn new(frame: &OriginalFrame<'_>) -> Result<Self> {
        let origin = frame.picture.origin().ok_or(Error::Time)?;
        let take = frame.take.ok_or(Error::State)?;
        let mut image = LiveCopy::new(frame.settings())?;
        image.copy_from(&frame.picture)?;
        Ok(Self {
            image,
            origin,
            take,
            revision: frame.revision,
            plan: frame.picture.plan(),
        })
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        self.image.bytes().unwrap()
    }
    pub(crate) fn info(&self) -> &Info {
        self.image.info().unwrap()
    }
    pub(crate) fn settings(&self) -> Settings {
        self.image.settings()
    }
    pub(crate) fn color(&self) -> Color {
        self.image.color()
    }
    pub(crate) fn chroma_location(&self) -> ChromaLocation {
        self.image.chroma_location()
    }
    pub(crate) fn origin(&self) -> Instant {
        self.origin
    }
    pub(crate) fn take(&self) -> uuid::Uuid {
        self.take
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn plan(&self) -> Plan {
        self.plan
    }
}
