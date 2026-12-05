//! Original mode on the existing main-owned Driver and actual source joiner.
use super::*;
use crate::{
    macos_screen::stream::original::{OriginalConsent, Originals},
    video_worker::{self, Input, macos_screen::Source as Bound},
};
use localtake_native_core::{PreparedTake, StartedTake, StoppedTake};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};
mod delivery;
pub(super) mod observer;
#[derive(Default)]
pub(super) struct State {
    start: Option<StartedTake>,
    stop: Option<StoppedTake>,
    reached: bool,
    output: Option<Bound>,
    observer: Option<Arc<observer::Shared>>,
}
pub(super) struct Config {
    prepared: PreparedTake,
    input: Input,
}
impl Config {
    pub(super) fn fail(&self, cause: Error) {
        self.input.fail(video_worker::Error::MacosScreen(cause));
    }
}
pub(super) struct Request {
    pub(super) prepared: PreparedTake,
    pub(super) consent: OriginalConsent,
    pub(super) bound: Bound,
    input: Input,
}
fn error(e: video_worker::Error) -> Error {
    match e {
        video_worker::Error::MacosScreen(e) => e,
        video_worker::Error::Encoder(e) => Error::Codec(e),
        video_worker::Error::Capacity | video_worker::Error::StorageCapacity => Error::Limit,
        _ => Error::Worker,
    }
}
fn us(value: f64) -> Result<u64> {
    let value = (value * 1000.).round();
    if !value.is_finite() || !(0. ..=9_007_199_254_740_991.).contains(&value) {
        return Err(Error::Time);
    }
    Ok(value as u64)
}
fn deadline(origin: Instant, at: u64) -> Result<Instant> {
    origin
        .checked_add(Duration::from_micros(at))
        .ok_or(Error::Time)
}
impl Request {
    fn new(
        plan: Plan,
        settings: Settings,
        prepared: PreparedTake,
        consent: OriginalConsent,
        input: Input,
    ) -> Result<Self> {
        plan.validate()?;
        settings.frame_bytes().map_err(|_| Error::Format)?;
        if plan.width != settings.width as usize
            || plan.height != settings.height as usize
            || plan.fps != settings.rate_num
            || settings.rate_den != 1
            || prepared.origin() > Instant::now()
        {
            return Err(Error::Format);
        }
        let bound = input
            .bind_macos_screen_source(&prepared, settings, consent.revision())
            .map_err(error)?;
        Ok(Self {
            prepared,
            consent,
            bound,
            input,
        })
    }
    pub(super) fn config(&self) -> Config {
        Config {
            prepared: self.prepared.clone(),
            input: self.input.clone(),
        }
    }
}
impl<D: Driver> Source<D> {
    #[cfg(test)]
    pub(in crate::macos_screen) fn prepare_original_with(
        create: impl FnOnce() -> Result<D>,
        plan: Plan,
        settings: Settings,
        prepared: PreparedTake,
        consent: OriginalConsent,
        input: Input,
        budget: &AtomicUsize,
    ) -> Result<Self> {
        let origin = prepared.origin();
        let request = Request::new(plan, settings, prepared, consent, input)?;
        Self::prepare_inner(create, plan, settings, origin, budget, None, Some(request))
    }
    pub(in crate::macos_screen) fn prepare_original_observed(
        create: impl FnOnce() -> Result<D>,
        plan: Plan,
        settings: Settings,
        prepared: PreparedTake,
        consent: OriginalConsent,
        input: Input,
        budget: &AtomicUsize,
        retirement: &Retirement,
    ) -> Result<Self> {
        let origin = prepared.origin();
        let request = Request::new(plan, settings, prepared, consent, input)?;
        Self::prepare_inner(
            create,
            plan,
            settings,
            origin,
            budget,
            Some(retirement),
            Some(request),
        )
    }
}
#[cfg(target_os = "macos")]
impl Source<stream::Capture> {
    pub(crate) fn prepare_original(
        selection: super::super::Selection,
        plan: Plan,
        settings: Settings,
        prepared: PreparedTake,
        consent: OriginalConsent,
        input: Input,
        main: objc2::MainThreadMarker,
    ) -> Result<Self> {
        let origin = prepared.origin();
        Self::prepare_original_observed(
            move || stream::Capture::prepare(selection, plan, origin, main),
            plan,
            settings,
            prepared,
            consent,
            input,
            &BUDGET,
            &super::super::Picker::retirement(),
        )
    }
}
impl Control {
    pub(crate) fn start_original(&self, start: StartedTake) -> Result<()> {
        let c = &self.0;
        let config = c.recording.as_ref().ok_or(Error::State)?;
        let at = us(start.local_start_ms())?;
        deadline(c.origin, at)?;
        let mut g = c.lock();
        if c.gate.is_poisoned()
            || c.reader.progress() != Progress::Prepared
            || g.started
            || g.stopped
            || g.fault.is_some()
            || g.joined.is_some()
            || start.prepared().token() != config.prepared.token()
            || start.prepared().origin() != c.origin
            || c.origin.elapsed().as_micros() > u128::from(at) + 250_000
        {
            return Err(Error::State);
        }
        // Only bounded Rust queue admission under this gate; no SDK or file I/O.
        c.reader.original_start_at(at)?;
        config.input.start(start.clone()).map_err(error)?;
        g.original.start = Some(start);
        g.started = true;
        g.revision = g.revision.wrapping_add(1);
        c.wake.notify_all();
        Ok(())
    }
    pub(crate) fn stop_original(&self, stop: StoppedTake) -> Result<()> {
        let c = &self.0;
        let config = c.recording.as_ref().ok_or(Error::State)?;
        deadline(c.origin, us(stop.local_stop_ms())?)?;
        let mut g = c.lock();
        let start = g.original.start.as_ref().ok_or(Error::State)?;
        if c.gate.is_poisoned()
            || g.stopped
            || g.fault.is_some()
            || g.joined.is_some()
            || g.original.stop.is_some()
            || stop.started().prepared().token() != config.prepared.token()
            || stop.started().prepared().origin() != c.origin
            || stop.started().local_start_ms() != start.local_start_ms()
            || stop.started().server_start_ms() != start.server_start_ms()
            || us(stop.local_stop_ms())? < us(start.local_start_ms())?
        {
            #[cfg(test)]
            eprintln!(
                "screen original stop rejected: stopped={} fault={:?} joined={:?} reached={} previous_stop_ms={:?} requested_stop_ms={} now_us={}",
                g.stopped,
                g.fault,
                g.joined,
                g.original.reached,
                g.original.stop.as_ref().map(|s| s.local_stop_ms()),
                stop.local_stop_ms(),
                c.origin.elapsed().as_micros()
            );
            return Err(Error::State);
        }
        g.original.stop = Some(stop);
        g.revision = g.revision.wrapping_add(1);
        c.wake.notify_all();
        Ok(())
    }
}
pub(super) fn start_due(c: &Context) -> bool {
    if c.recording.is_none() {
        return true;
    }
    c.lock().original.start.as_ref().is_some_and(|s| {
        // A genuine shared Start authorizes at most500ms of SDK warmup. The
        // ingress gate discards every picture before the exact take boundary.
        us(s.local_start_ms()).is_ok_and(|at| {
            c.origin.elapsed().as_micros().saturating_add(500_000) >= u128::from(at)
        })
    })
}
pub(super) fn check_output(c: &Context) {
    let Some(config) = &c.recording else {
        return;
    };
    // After actual SDK retirement, source_done/Stop may already have let the
    // writer finish while the joiner has not yet published its source result.
    // Writer failure then belongs to its own Outcome; this source is retired.
    if matches!(c.reader.progress(), Progress::Ended(_)) {
        return;
    }
    let joined = c.lock().joined.is_some();
    if !joined {
        if let Some(fault) = config.input.macos_screen_source_error() {
            c.fail(error(fault));
        }
    }
}
pub(super) fn stop_due(c: &Context) {
    if c.recording.is_none() {
        return;
    }
    let due = {
        let mut g = c.lock();
        if !g.stopped
            && g.original.stop.as_ref().is_some_and(|s| {
                us(s.local_stop_ms())
                    .is_ok_and(|at| c.origin.elapsed().as_micros() >= u128::from(at))
            })
        {
            g.original.reached = true;
            g.stopped = true;
            g.revision = g.revision.wrapping_add(1);
            c.wake.notify_all();
            true
        } else {
            false
        }
    };
    if due {
        c.preview.close();
        c.reader.stop();
    }
}
pub(super) fn abort(c: &Context) -> bool {
    c.recording.is_some() && !c.lock().original.reached
}
fn wait(c: &Context, revision: u64, end: Option<Instant>) {
    let mut g = c.lock();
    if g.revision != revision {
        return;
    }
    if let Some(end) = end {
        if let Some(left) = end.checked_duration_since(Instant::now()) {
            drop(
                c.wake
                    .wait_timeout(g, left)
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    } else {
        while g.revision == revision {
            g = c.wake.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }
}
fn work(c: &Arc<Context>, originals: &mut Originals, bound: &mut Bound) -> Result<()> {
    let start = loop {
        let g = c.lock();
        if c.gate.is_poisoned() {
            return Err(Error::State);
        }
        if g.stopped {
            return Err(g.fault.unwrap_or(Error::Interrupted));
        }
        if let Some(start) = &g.original.start {
            break start.clone();
        }
        let revision = g.revision;
        drop(g);
        wait(c, revision, None);
    };
    let start_us = us(start.local_start_ms())?;
    let startup_end = deadline(c.origin, start_us)?
        .checked_add(Duration::from_secs(2))
        .ok_or(Error::Time)?;
    let mut delivery = delivery::Delivery::new(start_us);
    let result = drive(c, originals, bound, &mut delivery, startup_end);
    if result.is_err() {
        let stop = c
            .lock()
            .original
            .stop
            .as_ref()
            .and_then(|stop| us(stop.local_stop_ms()).ok());
        // Previously qualified transitions are still useful as a partial
        // original when the source fails before the lookahead elapses.
        let _ = delivery.preserve_prefix(stop, bound);
    }
    result
}
fn drive(
    c: &Arc<Context>,
    originals: &mut Originals,
    bound: &mut Bound,
    delivery: &mut delivery::Delivery,
    startup_end: Instant,
) -> Result<()> {
    let mut running = false;
    loop {
        stop_due(c);
        let (revision, stop, reached, fault) = {
            let g = c.lock();
            (
                g.revision,
                g.original.stop.clone(),
                g.original.reached,
                g.fault,
            )
        };
        if c.gate.is_poisoned() {
            return Err(Error::State);
        }
        let native = originals.progress();
        if native == Progress::Running {
            running = true;
        }
        let end = stop.as_ref().map(|s| us(s.local_stop_ms())).transpose()?;
        if let Some(end) = end {
            delivery.limit(end)?;
        }
        while let Some(frame) = originals.take()? {
            let image = crate::macos_screen::stream::original::OriginalCopy::new(&frame)?;
            let at = image.info().presentation_us();
            let now = c.origin.elapsed();
            if native == Progress::Running {
                let (low, high) = image.info().timing().local_bounds_ns();
                let now = now.as_nanos();
                if u128::from(low) + 1_000_000_000 < now || u128::from(high) > now + 5_000_000 {
                    #[cfg(test)]
                    eprintln!(
                        "screen original acquisition time rejected: low_ns={low} high_ns={high} now_ns={now} presentation_us={at}"
                    );
                    return Err(Error::Time);
                }
            }
            let now = u64::try_from(now.as_micros()).map_err(|_| Error::Time)?;
            delivery.frame(image, now, end, bound)?;
            // Only a newly qualified in-window acquisition enters the live
            // observer. Shutdown drain and original playback holds do not.
            if native == Progress::Running && !reached && end.is_none_or(|end| at < end) {
                observer::frame(c, at, frame.live_view());
                c.preview.offer(frame.live_view());
            }
        }
        if let Some(fault) = fault {
            return Err(fault);
        }
        if native == Progress::Running && !reached {
            let now = u64::try_from(c.origin.elapsed().as_micros()).map_err(|_| Error::Time)?;
            delivery.advance(now, end, bound)?;
        }
        match native {
            Progress::Ended(Ok(())) if reached => {
                delivery.finish(end.ok_or(Error::Interrupted)?, bound)?;
                return Ok(());
            }
            Progress::Ended(Ok(())) => return Err(Error::Interrupted),
            Progress::Ended(Err(error)) | Progress::Retained(error) => return Err(error),
            Progress::Prepared | Progress::Starting
                if !running && !reached && Instant::now() >= startup_end =>
            {
                return Err(Error::Timeout);
            }
            _ => {}
        }
        let due = if reached {
            None
        } else {
            end.map(|at| deadline(c.origin, at)).transpose()?
        };
        let due = if native == Progress::Running && !reached {
            let hold = delivery
                .deadline()?
                .map(|at| deadline(c.origin, at))
                .transpose()?;
            match (due, hold) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        } else {
            due
        };
        let due = if !running && !reached {
            Some(due.map_or(startup_end, |end| end.min(startup_end)))
        } else {
            due
        };
        wait(c, revision, due);
    }
}
pub(super) fn run(c: Arc<Context>, mut originals: Originals, mut bound: Bound) -> Result<()> {
    let result = catch_unwind(AssertUnwindSafe(|| work(&c, &mut originals, &mut bound)))
        .unwrap_or(Err(Error::Worker));
    if let Err(error) = result {
        if error == Error::Loss {
            originals.report_loss();
        }
        #[cfg(test)]
        eprintln!(
            "screen original worker failed: error={error:?} native={:?} now_us={}",
            c.reader.progress(),
            c.origin.elapsed().as_micros()
        );
        c.fail(error);
    }
    observer::finish(&c, result.err());
    // The reaper owns successful source_done and stop, after actual OS join.
    c.lock().original.output = Some(bound);
    result
}
pub(super) fn joined(c: &Context, result: Result<()>) -> Result<()> {
    let Some(config) = &c.recording else {
        return result;
    };
    let (bound, stop, reached) = {
        let mut g = c.lock();
        (
            g.original.output.take(),
            g.original.stop.clone(),
            g.original.reached,
        )
    };
    let verified = result.and_then(|_| {
        if c.gate.is_poisoned() || !reached || c.reader.progress() != Progress::Ended(Ok(())) {
            Err(Error::State)
        } else {
            Ok(())
        }
    });
    if let Err(error) = verified {
        // Record the source cause before dropping the bound input: its Drop
        // correctly marks an unretired source interrupted, but must not hide
        // the original loss, format or clock failure in the durable outcome.
        config.fail(error);
        drop(bound);
        return Err(error);
    }
    let stop = stop.ok_or(Error::State)?;
    let bound = bound.ok_or(Error::Worker)?;
    bound.source_done();
    config.input.stop(stop).map_err(error)
}
