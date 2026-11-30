//! Stream-origin correspondence is valid only while no possible output gap has
//! been observed. Loss is latched until a new output owner is created.
use super::{PCM, Position, port};
use std::time::{Duration, Instant};
#[derive(Default)]
pub(super) struct Continuity {
    lost: bool,
    previous: Option<port::DevicePosition>,
    buffer: Option<Position>,
}
impl Continuity {
    pub(super) fn lose(&mut self) {
        self.lost = true;
    }
    pub(super) fn observe(
        &mut self,
        p: Position,
        read: u64,
        now: Instant,
        broken: bool,
    ) -> Option<port::DeviceHead> {
        if broken
            || p.queued == 0
            || self.buffer.is_some_and(|old| {
                p.observed
                    .checked_duration_since(old.observed)
                    .is_none_or(|age| age > Duration::from_millis(200))
            })
        {
            self.lose();
        }
        self.buffer = Some(p);
        let d = p.device?;
        if !d.fresh(now) {
            self.lose();
            return None;
        }
        let (frame, fraction) = d.frame()?;
        if frame > read || frame == read && fraction > 0. || read.saturating_sub(frame) > PCM as u64
        {
            self.lose();
        }
        if let Some(old) = self.previous {
            let valid = d.frequency == old.frequency
                && d.ticks >= old.ticks
                && d.qpc >= old.qpc
                && d.qpc - old.qpc <= 2_000_000
                && (d.qpc != old.qpc || d.ticks == old.ticks);
            if !valid {
                self.lose();
            } else {
                let seconds = (d.qpc - old.qpc) as f64 / 10_000_000.;
                let advanced = (d.ticks - old.ticks) as f64 / d.frequency as f64;
                if (advanced - seconds).abs() > 0.020 + seconds * 0.002 {
                    self.lose();
                }
            }
        }
        self.previous = Some(d);
        Some(port::DeviceHead {
            clock: d,
            continuous: !self.lost,
            sources: Vec::new(),
        })
    }
    pub(super) fn written(&mut self, completed: Instant) {
        let safe = self.buffer.is_some_and(|p| {
            p.observed
                .checked_sub(p.uncertainty)
                .and_then(|oldest| completed.checked_duration_since(oldest))
                .is_some_and(|elapsed| elapsed.as_secs_f64() * 48_000. * 1.002 < p.queued as f64)
        });
        if !safe {
            self.lose();
        }
    }
}
