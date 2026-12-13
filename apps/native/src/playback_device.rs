//! Check correspondence between the device clock and accepted output frames.
use super::{PCM, Position, port};
use std::time::{Duration, Instant};
#[derive(Default)]
pub(super) struct Continuity {
    lost: bool,
    matching: u8,
    previous: Option<port::DevicePosition>,
    buffer: Option<Position>,
}
impl Continuity {
    pub(super) fn lose(&mut self) {
        self.lost = true;
        self.matching = 0;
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
        let Some(d) = p.device else {
            self.matching = 0;
            return None;
        };
        if !d.fresh(now) {
            self.lose();
            return None;
        }
        let (frame, fraction) = d.frame()?;
        if frame > read || frame == read && fraction > 0. || read.saturating_sub(frame) > PCM as u64
        {
            self.lose();
        }
        let mut advancing = false;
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
                } else {
                    advancing = d.ticks > old.ticks && d.qpc > old.qpc;
                }
            }
        }
        // After a gap, require fresh device progress and a near match to
        // the independently observed stream read position before linking
        // video to newly written audio.
        if self.lost && !broken && p.queued > 0 && advancing && frame <= read && read - frame <= 48
        {
            self.matching += 1;
            if self.matching >= 3 {
                self.lost = false;
            }
        } else {
            self.matching = 0;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovering_device_requires_three_new_positions_matching_the_stream() {
        let mut continuity = Continuity::default();
        let start = Instant::now();
        let mut observe = |index: u64, read_ahead: u64, broken: bool| {
            let frame = 480 * index;
            let now = start + Duration::from_millis(10 * index);
            let read = frame + read_ahead;
            let position = Position {
                device: Some(port::DevicePosition {
                    ticks: frame,
                    frequency: 48_000,
                    qpc: 1 + 100_000 * index,
                    observed: now,
                    uncertainty: Duration::from_millis(1),
                }),
                submitted: read + 960,
                queued: 960,
                observed: now,
                uncertainty: Duration::from_millis(1),
            };
            continuity
                .observe(position, read, now, broken)
                .unwrap()
                .continuous
        };

        assert!(observe(0, 0, false));
        assert!(!observe(1, 0, true));
        assert!(!observe(2, 0, false));
        assert!(!observe(3, 240, false));
        assert!(!observe(4, 0, false));
        assert!(!observe(5, 0, false));
        assert!(observe(6, 0, false));
    }
}
