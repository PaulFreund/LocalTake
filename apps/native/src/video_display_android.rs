//! MediaCodec receive under the existing room owner and timestamp association.
use super::{Result, h264::Format, port, timing};
use std::time::Instant;
#[cfg(target_os = "android")]
#[path = "video_display_android/native.rs"]
pub(crate) mod native;
#[path = "video_display_android/planes.rs"]
mod planes;
#[cfg(test)]
#[path = "video_display_android/tests.rs"]
mod tests;

pub(crate) enum Event {
    Idle,
    Progress,
    Picture(Option<port::Frame>),
}
pub(crate) trait Session {
    fn start(&mut self, format: &Format) -> Result<()>;
    fn queue(&mut self, avc: &[u8], token: i64) -> Result<bool>;
    /// Consume each exact native output lease, including skipped/error output.
    /// Ask select with its actual returned token before any RGB conversion.
    fn poll(&mut self, select: impl FnOnce(i64) -> Result<bool>) -> Result<Event>;
}
pub(crate) struct Codec<S: Session> {
    session: S,
    format: Option<Format>,
    timing: timing::Pending,
    failed: bool,
    /// The codec has produced at least one picture lease.
    output: bool,
}
impl<S: Session> Codec<S> {
    fn with_session(session: S) -> Self {
        Self {
            session,
            format: None,
            timing: Default::default(),
            failed: false,
            output: false,
        }
    }
    fn drain(&mut self, display: bool) -> Result<Option<port::Frame>> {
        let mut latest = None;
        for _ in 0..8 {
            let mut association = None;
            let timing = &mut self.timing;
            let event = self.session.poll(|token| {
                let stamp = timing.output(token)?;
                let show = display && stamp.fresh(Instant::now());
                association = Some(stamp);
                Ok(show)
            })?;
            match event {
                Event::Idle => return Ok(latest),
                Event::Progress => {}
                Event::Picture(Some(mut frame)) => {
                    self.output = true;
                    frame.timing =
                        Some(association.ok_or("Android-Ausgabe ohne angenommene Eingabe.")?);
                    latest = Some(frame);
                }
                Event::Picture(None) => {
                    self.output = true;
                    if association.is_none() {
                        return Err("Android-Ausgabe ohne Verarbeitungszeit.");
                    }
                }
            }
        }
        Err("Zu viele Android-Dekoderereignisse ohne Pause.")
    }
    fn poll_inner(&mut self, display: bool) -> Result<Option<port::Frame>> {
        let frame = self.drain(display)?;
        // A freshly opened hardware decoder may need longer for its very
        // first picture (Full HD, Paul's phone 02.12.); later outputs keep
        // the 250 ms receive deadline.
        let deadline = std::time::Duration::from_millis(if self.output { 250 } else { 1000 });
        if self
            .timing
            .oldest_received()
            .is_some_and(|at| at.elapsed() > deadline)
        {
            return Err("Android-Dekoderausgabe blieb über die Empfangsfrist aus.");
        }
        Ok(frame)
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
            .ok_or("Android-Videoformat fehlt.")?;
        let avc = format.access_unit(unit)?;
        if initial.is_some() {
            self.session.start(format)?;
            self.format = initial;
        }
        let mut latest = self.poll_inner(display)?;
        let token = self.timing.input_time()?;
        // A busy codec (slow device, freshly opened after a keyframe) may need
        // a few drained outputs before it offers input; each attempt waits at
        // most 20 ms in Java. Bounded, then the picture is given up as before
        // (TASK-0261: two attempts were too strict under load).
        let mut accepted = self.session.queue(&avc, token)?;
        for _ in 0..4 {
            if accepted {
                break;
            }
            if let Some(frame) = self.poll_inner(display)? {
                latest = Some(frame);
            }
            accepted = self.session.queue(&avc, token)?;
        }
        if !accepted {
            return Err("Android-Dekodereingabe nicht angenommen.");
        }
        self.timing.accepted(token, unit)?;
        if let Some(frame) = self.poll_inner(display)? {
            latest = Some(frame);
        }
        Ok(latest)
    }
}
impl<S: Session> super::Decoder for Codec<S> {
    fn needs_poll(&self) -> bool {
        !self.failed && self.timing.oldest_received().is_some()
    }
    fn poll(&mut self, display: bool) -> Result<Option<port::Frame>> {
        if self.failed {
            return Err("Android-Videodekoder ist fehlgeschlagen.");
        }
        let result = self.poll_inner(display);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn decode(&mut self, unit: &port::Unit, display: bool) -> Result<Option<port::Frame>> {
        if self.failed {
            return Err("Android-Videodekoder ist fehlgeschlagen.");
        }
        let result = self.decode_inner(unit, display);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
