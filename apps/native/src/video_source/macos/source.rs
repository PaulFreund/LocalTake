//! Private live-only Source/Control adapter. Original recording stays gated.
use super::super::{Capture, CaptureStart, Color, Control, Transfer};
use super::super::{Error as SourceError, Result};
use super::{Error, Owner, Phase, Read, Wake};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
pub(super) fn error(error: Error) -> SourceError {
    match error {
        Error::Input | Error::Format => SourceError::Input,
        Error::Permission | Error::Busy | Error::Changed => SourceError::Unavailable,
        Error::Time => SourceError::Timestamp,
        Error::Timeout => SourceError::Timeout,
        Error::State | Error::Thread => SourceError::Thread,
        Error::Loss => SourceError::Worker(crate::video_worker::Error::Interrupted),
        Error::Platform(step, code) => SourceError::Platform(step, code),
    }
}
fn active(owner: &mut Owner) -> Result<()> {
    if matches!(owner.phase(), Phase::Closing | Phase::Ended(_)) || owner.is_finished() {
        owner.join().map_err(error)?;
        return Err(SourceError::Thread);
    }
    Ok(())
}
pub(super) struct Delivery {
    pub(super) start_us: u64,
    pub(super) last_us: Option<u64>,
    /// Consecutive frames dropped for their timing (live path only).
    pub(super) dropped: u32,
}
/// Live preview/stream only: single frames with unusable timing are dropped;
/// only this many in a row end the source, naming the actual check.
const DROP_LIMIT: u32 = 60;
impl Delivery {
    fn drop_frame(&mut self, reason: &'static str) -> Result<bool> {
        self.dropped += 1;
        if self.dropped >= DROP_LIMIT {
            return Err(SourceError::Platform(reason, self.dropped as i32));
        }
        Ok(false)
    }
    pub(super) fn frame(&mut self, control: &Control, read: &Read) -> Result<bool> {
        let layout = read.layout();
        let expected = super::Layout::new(control.settings).map_err(error)?;
        if layout.width != control.settings.width as usize
            || layout.height != control.settings.height as usize
            || layout.bytes
                != control
                    .settings
                    .frame_bytes()
                    .map_err(|_| SourceError::Input)?
            || read.bytes().len() != layout.bytes
            || layout.period.compare(expected.period) != Ok(std::cmp::Ordering::Equal)
        {
            return Err(SourceError::Input);
        }
        // Existing live encoder drops the Color argument and tags 709. Do not
        // hand unknown/601/sRGB pixels to that path or relabel them. The first
        // pictures after startRunning are tagged sRGB (MacBook Air, 01.12.);
        // dropping them, bounded, keeps the own live picture from failing.
        if read.color() != Color::Bt709Limited(Transfer::Bt709) {
            return self.drop_frame("Kamera-Farbraum nicht BT.709");
        }
        let Some(stamp) = read.timing() else {
            return self.drop_frame("Kamera-Zeitstempel fehlt");
        };
        if stamp.source() != read.timestamp() {
            return self.drop_frame("Kamera-Zeitstempel weicht ab");
        }
        let (low, high) = stamp.local_bounds_ns();
        let now = control.plan.origin().elapsed().as_nanos();
        // Up to 1 s old and 100 ms ahead (AVFoundation start-up and mapping
        // slack); outside that the frame is dropped, never re-timed.
        if u128::from(low) + 1_000_000_000 < now {
            return self.drop_frame("Kamera-Zeitstempel veraltet");
        }
        if u128::from(high) > now + 100_000_000 {
            return self.drop_frame("Kamera-Zeitstempel in der Zukunft");
        }
        if low / 1000 < self.start_us {
            return Ok(false);
        }
        // Live presentation only: midpoint of the qualified interval, then
        // floor to microseconds. RawPTS/bounds remain on Read,not an original.
        let at_us = (low + (high - low) / 2) / 1000;
        if self.last_us.is_some_and(|p| at_us <= p) {
            return self.drop_frame("Kamera-Bildfolge rückläufig");
        }
        if control.stopped() {
            return Ok(false);
        }
        control.observe(read.color(), at_us, read.bytes());
        self.last_us = Some(at_us);
        self.dropped = 0;
        Ok(true)
    }
}
pub(super) fn run(
    control: Control,
    create: impl FnOnce(Wake) -> super::Result<Owner>,
) -> Result<()> {
    if !matches!(control.plan, Capture::Live(_)) {
        return Err(SourceError::Unavailable);
    }
    if control.stopped() {
        return Ok(());
    }
    let notify = control.clone();
    let mut owner = create(Arc::new(move || notify.wake())).map_err(error)?;
    let result = (|| {
        // AVFoundation may need several seconds to start a camera (first use
        // after a grant, Continuity devices); 2 s ended the lobby preview early.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if control.stopped() {
                return Ok(());
            }
            let generation = control.generation();
            active(&mut owner)?;
            match owner.phase() {
                Phase::Prepared => break,
                Phase::Preparing => {}
                _ => return Err(SourceError::Thread),
            }
            if !control.wait_event(generation, deadline)? {
                return if control.stopped() {
                    Ok(())
                } else {
                    Err(SourceError::Timeout)
                };
            }
        }
        if !control.prepared() {
            return Ok(());
        }
        let start_us = loop {
            if control.stopped() {
                return Ok(());
            }
            let generation = control.generation();
            active(&mut owner)?;
            if let Some(start) = control.take_capture() {
                break match start {
                    CaptureStart::Live(at) => at,
                    CaptureStart::Recording(_) => return Err(SourceError::Unavailable),
                };
            }
            if !control.wait_change(generation) {
                return Ok(());
            }
        };
        if control.stopped() {
            return Ok(());
        }
        if let Err(e) = owner.start() {
            return if control.stopped() {
                Ok(())
            } else {
                Err(error(e))
            };
        }
        let mut delivery = Delivery {
            start_us,
            last_us: None,
            dropped: 0,
        };
        let mut last = Instant::now();
        while !control.stopped() {
            let generation = control.generation();
            active(&mut owner)?;
            if let Some(read) = owner.latest() {
                delivery.frame(&control, &read)?;
                last = Instant::now();
                continue;
            }
            if !control.wait_event(generation, last + Duration::from_secs(2))? {
                break;
            }
        }
        Ok(())
    })();
    owner.request_stop();
    owner.join().map_err(error).and(result)
}
