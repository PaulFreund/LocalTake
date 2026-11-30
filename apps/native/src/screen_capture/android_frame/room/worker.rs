use super::super::stream::original::{Originals, delivery::Delivery};
use super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
const POLL: Duration = Duration::from_millis(20);
const COMMAND_POLL: Duration = Duration::from_millis(250);
const MAX_TIME: u64 = 9_007_199_254_740_991;
struct Pending {
    originals: Originals,
    bound: video_worker::android_screen::Source,
    stop: StoppedTake,
}
fn us(ms: f64) -> Result<u64> {
    let v = (ms * 1000.).round();
    if !v.is_finite() || !(0. ..=MAX_TIME as f64).contains(&v) {
        Err(Error::Input)
    } else {
        Ok(v as u64)
    }
}
fn now(shared: &Shared) -> Result<u64> {
    let us = shared.origin.elapsed().as_micros();
    if us > u128::from(MAX_TIME) {
        Err(Error::Input)
    } else {
        Ok(us as u64)
    }
}
fn active(owner: &owner::Owner, shared: &Shared) -> Result<()> {
    if shared.lock().closing {
        return Err(Error::Interrupted);
    }
    owner
        .wait_prepared(Instant::now())
        .map_err(Error::Owner)?
        .ok_or(Error::Input)?;
    Ok(())
}
fn drive(owner: &owner::Owner, consent: Option<Consent>, shared: &Shared) -> Result<Pending> {
    let mut idle = idle::Idle::default();
    let binding = loop {
        active(owner, shared)?;
        let mut c = shared.lock();
        if c.closing {
            return Err(Error::Interrupted);
        }
        if let Some(binding) = c.binding.take() {
            drop(c);
            idle.finish(shared);
            break binding;
        }
        drop(c);
        idle.tick(owner, shared);
        let c = shared.lock();
        if c.binding.is_some() || c.closing {
            continue;
        }
        drop(
            shared
                .wake
                .wait_timeout(c, idle.poll_interval())
                .unwrap_or_else(|e| e.into_inner()),
        );
    };
    let consent = consent.ok_or(Error::Input)?;
    let (mut originals, mut bound) = binding
        .input
        .android_screen_originals(owner, binding.profile, binding.plan, consent)
        .map_err(Error::Writer)?;
    shared.updates.send_replace(State::Prepared);
    let start = loop {
        active(owner, shared)?;
        let c = shared.lock();
        if c.closing {
            return Err(Error::Interrupted);
        }
        if let Some(start) = &c.start {
            break start.clone();
        }
        drop(
            shared
                .wake
                .wait_timeout(c, COMMAND_POLL)
                .unwrap_or_else(|e| e.into_inner()),
        );
    };
    let mut delivery = Delivery::new(us(start.local_start_ms())?).map_err(Error::Writer)?;
    bound.start(&mut originals, start).map_err(Error::Writer)?;
    shared.updates.send_replace(State::Running);
    let mut live = binding
        .live
        .map(|input| live::Tap::new(input, shared.origin));
    loop {
        active(owner, shared)?;
        let stop = shared.lock().stop.clone();
        if let Some(stop) = stop {
            let end = us(stop.local_stop_ms())?;
            let drain = end
                .checked_add(100_000)
                .filter(|v| *v <= MAX_TIME)
                .ok_or(Error::Input)?;
            if now(shared)? >= drain {
                delivery.finish(end, &mut bound).map_err(Error::Writer)?;
                originals.request_close();
                // Only the SDK worker may confirm pause/drain or its own end.
                while originals.wait_retired(Instant::now() + POLL).is_none() {
                    if shared.lock().closing {
                        return Err(Error::Interrupted);
                    }
                }
                return Ok(Pending {
                    originals,
                    bound,
                    stop,
                });
            }
        }
        if let Some(live) = &mut live {
            live.before_read(
                shared.live_allowed.load(Ordering::Acquire),
                *shared.failed_live.lock().unwrap(),
            );
        }
        let frame = originals
            .next(Instant::now() + POLL)
            .map_err(Error::Frame)?;
        let c = shared.lock();
        if c.closing {
            return Err(Error::Interrupted);
        }
        let stop = c.stop.as_ref().map(|s| us(s.local_stop_ms())).transpose()?;
        if let Some(image) = frame {
            delivery
                .frame(image.clone(), stop, &mut bound)
                .map_err(Error::Writer)?;
            // The accepted original copy stays unchanged. The lossy tap has
            // its own small replaceable queue, clock, codec and user revision;
            // failures/backpressure never enter the original result.
            if shared.live_allowed.load(Ordering::Acquire)
                && stop.is_none_or(|end| image.info().timing().at_us() < end)
                && let Some(live) = &live
            {
                live.frame(&image);
            }
        }
        delivery
            .advance(now(shared)?, stop, &mut bound)
            .map_err(Error::Writer)?;
    }
}
pub(super) fn run(
    mut owner: owner::Owner,
    consent: Option<Consent>,
    shared: Arc<Shared>,
) -> Completion {
    let pending = catch_unwind(AssertUnwindSafe(|| drive(&owner, consent, &shared)))
        .unwrap_or(Err(Error::Thread));
    shared.close_live();
    // Join the existing SDK worker before committing the source's Stop. The
    // original writer cannot finish while native cleanup remains unconfirmed.
    let native = owner.join();
    let end = match pending {
        Ok(p) => {
            if let Err(e) = native.end {
                Err(Error::Owner(e))
            } else if shared.lock().closing {
                Err(Error::Interrupted)
            } else {
                p.bound.finish(&p.originals, p.stop).map_err(Error::Writer)
            }
        }
        Err(Error::Interrupted)
            if !shared.original && native.end.is_ok() && shared.lock().closing =>
        {
            Ok(())
        }
        Err(e) => Err(e),
    };
    if end.is_err() {
        shared.fail_writer();
    }
    shared.lock().closing = true;
    shared.updates.send_replace(State::Ended(end));
    Completion {
        end,
        owner: Some(native),
        actual_producer_thread_joined: false,
    }
}
