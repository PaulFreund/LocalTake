//! Lossy live presentation, never an acquisition/original clock. The caller
//! receives an explicit epoch and origin-relative presentation times. No RTC,
//! room, archive or automatic resume is opened by this private adapter.
use super::{
    Error, Result,
    frames::{Chroma, Frame, Frames, Meta, Orientation, Plan},
};
use crate::{
    video_encoder::{self, Packet, Settings, Time},
    video_source::{Color, Transfer},
};
use std::time::{Duration, Instant};
#[cfg(test)]
mod tests;
pub(crate) mod worker;

const MAX_AGE: Duration = Duration::from_millis(500);
pub(crate) fn period(settings: Settings) -> Result<Duration> {
    video_encoder::macos::ios_screen::validate(settings).map_err(|_| Error::Format)?;
    // Whole microseconds; ceiling never exceeds the chosen FPS cap.
    Ok(Duration::from_micros(
        1_000_000u64.div_ceil(u64::from(settings.rate_num)),
    ))
}
pub(super) fn output_plan(plan: Plan, orientation: Orientation) -> Result<Plan> {
    plan.validate()?;
    match orientation {
        Orientation::Exif(1..=4) => Ok(plan),
        Orientation::Exif(5..=8) => Ok(Plan {
            width: plan.height,
            height: plan.width,
        }),
        _ => Err(Error::Format),
    }
}
// Output-to-source index. Apply the same EXIF operation to luma pixels and
// centered two-component UV samples; never exchange U and V on a mirror.
pub(super) fn source_xy(exif: u8, x: usize, y: usize, w: usize, h: usize) -> (usize, usize) {
    match exif {
        1 => (x, y),
        2 => (w - 1 - x, y),
        3 => (w - 1 - x, h - 1 - y),
        4 => (x, h - 1 - y),
        5 => (y, x),
        6 => (y, h - 1 - x),
        7 => (w - 1 - y, h - 1 - x),
        8 => (w - 1 - y, x),
        _ => unreachable!("orientation admitted before indexing"),
    }
}
pub(super) struct Converter {
    settings: Settings,
    bytes: Vec<u8>,
}
impl Converter {
    fn new(settings: Settings) -> Result<Self> {
        period(settings)?;
        let count = settings.frame_bytes().map_err(|_| Error::Format)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(count).map_err(|_| Error::Format)?;
        bytes.resize(count, 0);
        Ok(Self { settings, bytes })
    }
    fn admit(&self, frame: &Frame) -> Result<Plan> {
        if !frame.current() {
            return Err(Error::Interrupted);
        }
        let output = output_plan(frame.plan(), frame.meta().orientation)?;
        if (output.width, output.height)
            != (self.settings.width as usize, self.settings.height as usize)
            || frame.color() != Color::Bt709Limited(Transfer::Bt709)
            || frame.chroma() != Chroma::Center
        {
            return Err(Error::Format);
        }
        Ok(output)
    }
    fn convert<'a>(&'a mut self, frame: &'a Frame) -> Result<Picture<'a>> {
        let output = self.admit(frame)?;
        let source = frame.bytes()?;
        let raw = frame.plan();
        let Orientation::Exif(exif) = frame.meta().orientation else {
            return Err(Error::Format);
        };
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
                    self.bytes[to..to + components]
                        .copy_from_slice(&source[from..from + components]);
                }
            }
        }
        if !frame.current() {
            return Err(Error::Interrupted);
        }
        Ok(Picture {
            bytes: &self.bytes,
            source: frame,
            settings: self.settings,
        })
    }
}
/// Only the converter can create this borrow. Exact limited BT.709 with
/// centered chroma, display orientation applied in pixels, no display transform.
pub(crate) struct Picture<'a> {
    bytes: &'a [u8],
    source: &'a Frame,
    settings: Settings,
}
impl Picture<'_> {
    pub(crate) fn current(&self) -> bool {
        self.source.current()
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        self.bytes
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
}
pub(crate) trait Encode {
    fn prime(&mut self) -> video_encoder::Result<()>;
    fn description(&self) -> video_encoder::Result<&[u8]>;
    fn push(
        &mut self,
        picture: &Picture<'_>,
        time: Time,
        recover: bool,
        sink: &mut impl FnMut(Packet) -> video_encoder::Result<()>,
    ) -> video_encoder::Result<()>;
}
impl<S: video_encoder::macos::Session> Encode for video_encoder::macos::ios_screen::Encoder<S> {
    fn prime(&mut self) -> video_encoder::Result<()> {
        self.prime()
    }
    fn description(&self) -> video_encoder::Result<&[u8]> {
        self.description()
    }
    fn push(
        &mut self,
        p: &Picture<'_>,
        t: Time,
        recover: bool,
        sink: &mut impl FnMut(Packet) -> video_encoder::Result<()>,
    ) -> video_encoder::Result<()> {
        self.push(p, t, recover, sink)
    }
}
pub(crate) trait Factory {
    type Encoder: Encode;
    fn create(&self, settings: Settings) -> video_encoder::Result<Self::Encoder>;
}
#[cfg(target_os = "ios")]
pub(crate) struct Native;
#[cfg(target_os = "ios")]
impl Factory for Native {
    type Encoder = video_encoder::macos::ios_screen::Encoder<video_encoder::macos::native::Native>;
    fn create(&self, settings: Settings) -> video_encoder::Result<Self::Encoder> {
        Self::Encoder::new(settings)
    }
}
/// Private handoff to a future room adapter. packet time is a synthesized live
/// presentation interval relative to the chosen monotonic origin, NOT ReplayKit
/// acquisition time. Native PTS/duration and arrival remain separate scalars.
pub(crate) struct Output<'a> {
    pub presentation_origin: Instant,
    pub epoch: u64,
    pub description: &'a [u8],
    pub source: Meta,
    pub source_sequence: u64,
    pub packet: Packet,
}
pub(super) struct Driver<F: Factory> {
    frames: Frames,
    converter: Converter,
    factory: F,
    encoder: Option<F::Encoder>,
    held: Option<Frame>,
    origin: Instant,
    previous_tick: Option<Instant>,
    last_sent: Option<Instant>,
    next_us: u64,
    epoch: u64,
    failed: bool,
}
impl<F: Factory> Driver<F> {
    pub(super) fn new(
        frames: Frames,
        settings: Settings,
        factory: F,
        origin: Instant,
    ) -> Result<Self> {
        let converter = match Converter::new(settings) {
            Ok(converter) => converter,
            Err(error) => {
                frames.close();
                return Err(error);
            }
        };
        Ok(Self {
            frames,
            converter,
            factory,
            encoder: None,
            held: None,
            origin,
            previous_tick: None,
            last_sent: None,
            next_us: 0,
            epoch: 0,
            failed: false,
        })
    }
    #[cfg(test)]
    fn tick(
        &mut self,
        now: Instant,
        sink: &mut impl FnMut(Output<'_>) -> video_encoder::Result<()>,
    ) -> Result<bool> {
        self.tick_with_recovery(now, || false, sink)
    }
    pub(super) fn tick_with_recovery(
        &mut self,
        now: Instant,
        take_keyframe_request: impl FnOnce() -> bool,
        sink: &mut impl FnMut(Output<'_>) -> video_encoder::Result<()>,
    ) -> Result<bool> {
        if self.failed {
            return Err(Error::State);
        }
        let result = self.tick_inner(now, take_keyframe_request, sink);
        if result.is_err() {
            self.failed = true;
            self.frames.close();
            self.held.take();
            self.encoder.take();
        }
        result
    }
    fn tick_inner(
        &mut self,
        now: Instant,
        take_keyframe_request: impl FnOnce() -> bool,
        sink: &mut impl FnMut(Output<'_>) -> video_encoder::Result<()>,
    ) -> Result<bool> {
        let elapsed = now.checked_duration_since(self.origin).ok_or(Error::Time)?;
        if self.previous_tick.is_some_and(|old| now < old) {
            return Err(Error::Time);
        }
        self.previous_tick = Some(now);
        if let Some(frame) = self.frames.latest()? {
            self.converter.admit(&frame)?;
            if self
                .held
                .as_ref()
                .is_some_and(|old| !frame.same_source(old) || frame.sequence() <= old.sequence())
            {
                return Err(Error::State);
            }
            self.held = Some(frame);
        }
        let Some(frame) = &self.held else {
            return Ok(false);
        };
        let age = now
            .checked_duration_since(frame.meta().received)
            .ok_or(Error::Time)?;
        if age > MAX_AGE {
            self.held.take();
            self.encoder.take();
            return Ok(false);
        }
        let period = period(self.converter.settings)?;
        if self
            .last_sent
            .is_some_and(|old| now.duration_since(old) < period)
        {
            return Ok(false);
        }
        let elapsed_us = u64::try_from(elapsed.as_micros()).map_err(|_| Error::Time)?;
        let duration_us = period.as_micros() as u32;
        if self.encoder.is_some()
            && elapsed_us
                > self
                    .next_us
                    .checked_add(u64::from(duration_us))
                    .ok_or(Error::Time)?
        {
            self.encoder.take();
        }
        let existing_encoder = self.encoder.is_some();
        if !existing_encoder {
            let mut encoder = self
                .factory
                .create(self.converter.settings)
                .map_err(|_| Error::Platform)?;
            encoder.prime().map_err(|_| Error::Platform)?;
            self.epoch = self.epoch.checked_add(1).ok_or(Error::State)?;
            self.next_us = elapsed_us;
            self.encoder = Some(encoder);
        }
        let picture = self.converter.convert(frame)?;
        let encoder = self.encoder.as_mut().ok_or(Error::State)?;
        // Bound a codec-owned configuration copy once per emitted picture;
        // independent of any native pixel size, rejected above64KiB.
        let description = encoder.description().map_err(|_| Error::Platform)?;
        if description.is_empty() || description.len() > 65536 {
            return Err(Error::Format);
        }
        let description = description.to_vec();
        let epoch = self.epoch;
        let source = frame.meta();
        let source_sequence = frame.sequence();
        let mut emitted = 0;
        // A new codec already starts with an IDR. Only a continuing codec
        // can consume feedback for the previous publication.
        let recover = existing_encoder && take_keyframe_request();
        encoder
            .push(
                &picture,
                Time {
                    timestamp_us: self.next_us,
                    duration_us,
                },
                recover,
                &mut |packet| {
                    if emitted != 0 || !picture.current() || !self.frames.current() {
                        return Err(video_encoder::Error::Sink);
                    }
                    emitted += 1;
                    sink(Output {
                        presentation_origin: self.origin,
                        epoch,
                        description: &description,
                        source,
                        source_sequence,
                        packet,
                    })
                },
            )
            .map_err(|_| Error::Platform)?;
        if emitted != 1 {
            return Err(Error::State);
        }
        self.next_us = self
            .next_us
            .checked_add(u64::from(duration_us))
            .ok_or(Error::Time)?;
        self.last_sent = Some(now);
        Ok(true)
    }
}
impl<F: Factory> Drop for Driver<F> {
    fn drop(&mut self) {
        self.frames.close();
        self.encoder.take();
        self.held.take();
    }
}
