//! Ordered original source. The three source buffers are never replaced.
//! Loss ends the take; an admitted prefix can still be sealed as partial.
use super::super::{Capture, CaptureStart, Color, Control, Error as SourceError, Result, Transfer};
use super::{Owner, Phase, Read, Wake};
use crate::video_worker::{self, macos_camera::Origin};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

struct Bound(video_worker::Input, bool);
impl Drop for Bound {
    fn drop(&mut self) {
        if self.1 {
            self.0.fail(video_worker::Error::Interrupted);
        }
        self.0.macos_camera_source_done();
    }
}
fn active(owner: &mut Owner) -> Result<()> {
    if matches!(owner.phase(), Phase::Closing | Phase::Ended(_)) || owner.is_finished() {
        owner.join().map_err(super::source::error)?;
        return Err(SourceError::Thread);
    }
    Ok(())
}
struct Pending {
    read: Read,
    origin: Origin,
}
/// AVFoundation's first pictures after startRunning carry an sRGB transfer tag
/// and a 1/60 s duration before the locked 709/30 fps stream (MacBook Air,
/// 01.12.). Only before the first admitted picture are these skipped.
const WARMUP_LIMIT: u32 = 30;
pub(super) struct Delivery {
    pub(super) start_us: u64,
    pending: Option<Pending>,
    admitted: bool,
    warmup: u32,
}
impl Delivery {
    pub(super) fn new(start_us: u64) -> Self {
        Self {
            start_us,
            pending: None,
            admitted: false,
            warmup: 0,
        }
    }
    fn emit(control: &Control, p: Pending, duration: u32) -> Result<()> {
        let Capture::Recording { frames, .. } = &control.plan else {
            return Err(SourceError::Input);
        };
        p.origin
            .validate(p.origin.at_us(), duration)
            .map_err(|_| SourceError::Timestamp)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(p.read.bytes().len())
            .map_err(|_| SourceError::Worker(video_worker::Error::Capacity))?;
        bytes.extend_from_slice(p.read.bytes());
        let at = control
            .plan
            .origin()
            .checked_add(Duration::from_micros(p.origin.at_us()))
            .ok_or(SourceError::Timestamp)?;
        frames.macos_camera_frame(at, duration, bytes, p.origin)?;
        Ok(())
    }
    pub(super) fn frame(&mut self, control: &Control, read: Read, draining: bool) -> Result<bool> {
        let l = read.layout();
        let s = control.settings;
        let expected = super::Layout::new(s).map_err(super::source::error)?;
        if l.width != s.width as usize
            || l.height != s.height as usize
            || l.bytes != expected.bytes
            || l.period.compare(expected.period) != Ok(std::cmp::Ordering::Equal)
            || read.bytes().len() != s.frame_bytes().map_err(|_| SourceError::Input)?
        {
            return Err(SourceError::Input);
        }
        let stamp = read.timing().ok_or(SourceError::Timestamp)?;
        if stamp.source() != read.timestamp() {
            return Err(SourceError::Timestamp);
        }
        let origin = Origin {
            stamp,
            duration: read.duration().ok_or(SourceError::Timestamp)?,
            sequence: read.sequence(),
        };
        if read.color() != Color::Bt709Limited(Transfer::Bt709) || !origin.period(s) {
            if !self.admitted && self.warmup < WARMUP_LIMIT {
                self.warmup += 1;
                return Ok(false);
            }
            return Err(SourceError::Input);
        }
        origin
            .validate(
                origin.at_us(),
                origin.tail_us().map_err(|_| SourceError::Timestamp)?,
            )
            .map_err(|_| SourceError::Timestamp)?;
        let (low, high) = stamp.local_bounds_ns();
        let now = control.plan.origin().elapsed().as_nanos();
        // A drained picture was already qualified at callback time. A slow
        // SDK stop must not relabel that accepted prefix as a new capture.
        if !draining
            && (u128::from(low) + 1_000_000_000 < now || u128::from(high) > now + 5_000_000)
        {
            return Err(SourceError::Timestamp);
        }
        if low / 1000 < self.start_us {
            return Ok(false);
        }
        if let Some(previous) = &self.pending {
            if !origin.follows(previous.origin) {
                return Err(SourceError::Timestamp);
            }
            let duration = origin
                .at_us()
                .checked_sub(previous.origin.at_us())
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0 && *n <= 1_000_000)
                .ok_or(SourceError::Timestamp)?;
            // Two bounded clock observations plus <=1ms raw cadence jitter.
            // Large local remapping jumps are not stretched into a picture.
            if duration.abs_diff(
                previous
                    .origin
                    .tail_us()
                    .map_err(|_| SourceError::Timestamp)?,
            ) > 11_002
            {
                return Err(SourceError::Timestamp);
            }
            Self::emit(control, self.pending.take().unwrap(), duration)?;
        }
        control.observe(read.color(), origin.at_us(), read.bytes());
        self.pending = Some(Pending { read, origin });
        self.admitted = true;
        Ok(true)
    }
    pub(super) fn finish(&mut self, control: &Control) -> Result<()> {
        if let Some(p) = self.pending.take() {
            let duration = p.origin.tail_us().map_err(|_| SourceError::Timestamp)?;
            Self::emit(control, p, duration)?;
        }
        Ok(())
    }
}
pub(super) fn run(
    control: Control,
    create: impl FnOnce(Wake) -> super::Result<Owner>,
) -> Result<()> {
    let Capture::Recording { plan, frames } = &control.plan else {
        return Err(SourceError::Unavailable);
    };
    frames.bind_macos_camera_source(plan, control.settings)?;
    let mut bound = Bound(frames.clone(), true);
    let result = run_bound(&control, create);
    if let Err(e) = result {
        bound.0.fail(match e {
            SourceError::Worker(e) => e,
            _ => video_worker::Error::Interrupted,
        });
    }
    bound.1 = false;
    result
}
fn run_bound(control: &Control, create: impl FnOnce(Wake) -> super::Result<Owner>) -> Result<()> {
    if control.stopped() {
        return Ok(());
    }
    let notify = control.clone();
    let mut owner = create(Arc::new(move || notify.wake())).map_err(super::source::error)?;
    let mut delivery = None;
    let result = (|| {
        if !owner.pool.ordered() {
            return Err(SourceError::Input);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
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
                return Ok(());
            }
        }
        if !control.prepared() {
            return Ok(());
        }
        let start = loop {
            if control.stopped() {
                return Ok(());
            }
            let generation = control.generation();
            active(&mut owner)?;
            if let Some(start) = control.take_capture() {
                break match start {
                    CaptureStart::Recording(s) => s,
                    _ => return Err(SourceError::Input),
                };
            }
            if !control.wait_change(generation) {
                return Ok(());
            }
        };
        let us = (start.local_start_ms() * 1000.).round();
        if !us.is_finite() || !(0. ..=9_007_199_254_740_991.).contains(&us) {
            return Err(SourceError::Timestamp);
        }
        let start_us = us as u64;
        let deadline = control
            .plan
            .origin()
            .checked_add(Duration::from_micros(start_us))
            .ok_or(SourceError::Timestamp)?;
        loop {
            if control.stopped() {
                return Ok(());
            }
            let generation = control.generation();
            active(&mut owner)?;
            if Instant::now() >= deadline {
                break;
            }
            match control.wait_event(generation, deadline) {
                Err(SourceError::Timeout) => {}
                Err(e) => return Err(e),
                Ok(false) => return Ok(()),
                Ok(true) => {}
            }
        }
        if control.plan.origin().elapsed().as_micros() > u128::from(start_us) + 250_000 {
            return Err(SourceError::Timestamp);
        }
        delivery = Some(Delivery::new(start_us));
        if let Err(e) = owner.start() {
            return if control.stopped() {
                Ok(())
            } else {
                Err(super::source::error(e))
            };
        }
        let mut last = Instant::now();
        while !control.stopped() {
            let generation = control.generation();
            active(&mut owner)?;
            if let Some(read) = owner.latest() {
                delivery.as_mut().unwrap().frame(control, read, false)?;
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
    let joined = owner.join().map_err(super::source::error);
    // Preserve the accepted ordered prefix even after native loss/failure.
    // No more native writes can enter; a failed retirement still closed Pool.
    let drained = (|| {
        if let Some(delivery) = &mut delivery {
            let mut result = Ok(());
            while let Some(read) = owner.latest() {
                if let Err(e) = delivery.frame(control, read, true) {
                    result = Err(e);
                    break;
                }
            }
            let finished = delivery.finish(control);
            return result.and(finished);
        }
        Ok(())
    })();
    joined.and(result).and(drained)
}
