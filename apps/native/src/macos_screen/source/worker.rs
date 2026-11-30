use super::{Context, Error, LiveConverter, Result, Sink, Start};
use crate::macos_screen::stream::{Frame, Progress};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
    time::{Duration, Instant},
};
const START_WAIT: Duration = Duration::from_secs(2);
fn wait(context: &Context, revision: u64, deadline: Option<Instant>) -> Result<bool> {
    let mut gate = context.lock();
    while !gate.stopped && gate.revision == revision {
        gate = match deadline {
            None => context.wake.wait(gate).unwrap_or_else(|e| e.into_inner()),
            Some(end) => {
                let now = Instant::now();
                if now >= end {
                    return Err(Error::Timeout);
                }
                context
                    .wake
                    .wait_timeout(gate, end - now)
                    .unwrap_or_else(|e| e.into_inner())
                    .0
            }
        };
    }
    Ok(!gate.stopped)
}
fn fresh(context: &Context, frame: &Frame, now: Instant) -> Result<(u64, u64)> {
    if now < context.origin {
        return Err(Error::Time);
    }
    let stamp = frame.timing().ok_or(Error::Time)?;
    if stamp.source() != frame.meta().pts {
        return Err(Error::Time);
    }
    let (low, high) = stamp.local_bounds_ns();
    let now = now.duration_since(context.origin).as_nanos();
    if u128::from(low) + 1_000_000_000 < now || u128::from(high) > now + 5_000_000 {
        return Err(Error::Time);
    }
    Ok((low, high))
}
struct Output {
    sink: Arc<dyn Sink>,
    context: Arc<Context>,
    closed: bool,
}
impl Output {
    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        catch_unwind(AssertUnwindSafe(|| self.sink.close())).map_err(|_| Error::Worker)
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        if self.close().is_err() {
            self.context.fail(Error::Worker);
        }
    }
}
fn work(context: &Arc<Context>, converter: &mut LiveConverter, start: &Start) -> Result<()> {
    let deadline = Instant::now() + START_WAIT;
    let mut running = false;
    let mut last = None;
    loop {
        let revision = {
            let gate = context.lock();
            if gate.stopped {
                return Ok(());
            }
            gate.revision
        };
        match context.reader.progress() {
            Progress::Prepared | Progress::Starting if !running => {
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                wait(context, revision, Some(deadline))?;
                continue;
            }
            Progress::Running => running = true,
            Progress::Closing | Progress::Retained(_) | Progress::Ended(_) => return Ok(()),
            _ => return Err(Error::State),
        }
        if let Some(frame) = context.reader.take() {
            let (low, high) = fresh(context, &frame, Instant::now())?;
            if low / 1000 < start.at_us {
                continue;
            }
            let at_us = (low + (high - low) / 2) / 1000;
            if last.is_some_and(|last| at_us <= last) {
                return Err(Error::Time);
            }
            let output = converter.convert(&frame)?;
            fresh(context, &frame, Instant::now())?;
            // Linearizes admission with stop. An already admitted call may
            // finish; Sink::close occurs later on this worker, never on main.
            if context.lock().stopped {
                return Ok(());
            }
            start.sink.frame(at_us, &output)?;
            context.preview.offer(&output);
            last = Some(at_us);
            continue;
        }
        // A static screen has no frame deadline and gets no generated frames.
        if !wait(context, revision, None)? {
            return Ok(());
        }
    }
}
pub(super) fn run(context: Arc<Context>, mut converter: LiveConverter) -> Result<()> {
    let start = {
        let mut gate = context.lock();
        loop {
            // Take an accepted sink even if stop raced it, so it closes once.
            if let Some(start) = gate.start.take() {
                break Some(start);
            }
            if gate.stopped {
                break None;
            }
            gate = context.wake.wait(gate).unwrap_or_else(|e| e.into_inner());
        }
    };
    let Some(start) = start else {
        return Ok(());
    };
    let mut output = Output {
        sink: start.sink.clone(),
        context: context.clone(),
        closed: false,
    };
    let result = catch_unwind(AssertUnwindSafe(|| work(&context, &mut converter, &start)))
        .unwrap_or(Err(Error::Worker));
    let closed = output.close();
    let result = result.and(closed);
    if let Err(error) = result {
        context.fail(error);
    }
    result
}
