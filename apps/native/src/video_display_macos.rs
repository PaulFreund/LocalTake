//! Shared macOS/iOS VideoToolbox adapter beneath the room decoder owner.
use super::{
    Result,
    h264::{Format, pixels},
    port, timing,
};
use crate::video_encoder::macos::MediaTime;
#[cfg(test)]
use crate::video_source::Color;
use std::time::Instant;

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "video_display_macos/ffi.rs"]
mod ffi;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "video_display_macos/native.rs"]
pub(crate) mod native;
#[cfg(test)]
#[path = "video_display_macos/tests.rs"]
mod tests;

pub(crate) struct Output<P> {
    picture: P,
    pts: MediaTime,
    duration: MediaTime,
}
pub(crate) trait Session {
    type Picture;
    fn start(&mut self, format: &Format) -> Result<()>;
    fn decode(&mut self, avc: &[u8], token: i64) -> Result<Output<Self::Picture>>;
    fn pixels(&mut self, picture: Self::Picture, format: &Format) -> Result<port::Frame>;
}
pub(crate) struct Codec<S: Session> {
    session: S,
    format: Option<Format>,
    timing: timing::Pending,
    failed: bool,
}
impl<S: Session> Codec<S> {
    fn with_session(session: S) -> Self {
        Self {
            session,
            format: None,
            timing: Default::default(),
            failed: false,
        }
    }
    fn decode_inner(&mut self, unit: &port::Unit, display: bool) -> Result<Option<port::Frame>> {
        let initial = self
            .format
            .is_none()
            .then(|| Format::first(unit))
            .transpose()?;
        let format = self
            .format
            .as_ref()
            .or(initial.as_ref())
            .ok_or("Apple-Videoformat fehlt.")?;
        // Reject malformed or changed data before native session creation/input.
        let avc = format.access_unit(unit)?;
        if initial.is_some() {
            self.session.start(format)?;
        }
        let token = self.timing.input_time()?;
        let output = self.session.decode(&avc, token)?;
        self.timing.accepted(token, unit)?;
        let output_token = output
            .pts
            .hns()
            .map_err(|_| "Apple-Dekoderbild ohne exakte Verarbeitungszeit.")?;
        if output.duration != MediaTime::default()
            && output.duration.hns().ok() != Some(timing::STEP)
        {
            return Err("Apple-Dekoderdauer widerspricht der Verarbeitungseinheit.");
        }
        let association = self.timing.output(output_token)?;
        let frame = if display && association.fresh(Instant::now()) {
            let mut frame = self.session.pixels(output.picture, format)?;
            frame.timing = Some(association);
            Some(frame)
        } else {
            drop(output.picture);
            None
        };
        if self.format.is_none() {
            self.format = initial;
        }
        Ok(frame)
    }
}
impl<S: Session> super::Decoder for Codec<S> {
    fn decode(&mut self, unit: &port::Unit, display: bool) -> Result<Option<port::Frame>> {
        if self.failed {
            return Err("Apple-Videodecoder ist fehlgeschlagen.");
        }
        let result = self.decode_inner(unit, display);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
