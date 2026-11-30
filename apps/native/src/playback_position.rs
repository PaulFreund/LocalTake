//! Metadata for successfully submitted PCM, projected only at measured buffer
//! read heads. The hardware/device clock remains a separate integration.
use super::{PCM, port};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
#[path = "playback_device.rs"]
mod device;
#[derive(Clone, Copy)]
pub(crate) struct Position {
    pub(crate) device: Option<port::DevicePosition>,
    pub(crate) submitted: u64,
    pub(crate) queued: usize,
    pub(crate) observed: Instant,
    pub(crate) uncertainty: Duration,
}
const INTERVALS: usize = 128;
struct Quantum {
    start: u64,
    end: u64,
    spans: Vec<port::OutputSpan>,
}
#[derive(Default)]
pub(super) struct Timeline {
    submitted: Option<u64>,
    read: Option<u64>,
    quanta: VecDeque<Quantum>,
    device: device::Continuity,
}
impl Timeline {
    pub(super) fn observe(
        &mut self,
        position: Option<Position>,
        now: Instant,
    ) -> Option<port::OutputHead> {
        let Some(p) = position.filter(|p| {
            p.queued <= PCM
                && p.submitted >= p.queued as u64
                && p.uncertainty <= Duration::from_millis(10)
                && now
                    .checked_duration_since(p.observed)
                    .is_some_and(|age| age <= Duration::from_millis(100))
        }) else {
            self.discard();
            return None;
        };
        let read = p.submitted - p.queued as u64;
        let broken = self
            .submitted
            .is_some_and(|previous| previous != p.submitted)
            || self.read.is_some_and(|previous| read < previous);
        if broken {
            self.quanta.clear();
        }
        self.submitted = Some(p.submitted);
        self.read = Some(read);
        let mut device = self.device.observe(p, read, now, broken);
        while self
            .quanta
            .front()
            .is_some_and(|q| q.end <= read.saturating_sub(PCM as u64))
        {
            self.quanta.pop_front();
        }
        if let Some(d) = &mut device {
            if d.continuous {
                if let Some((frame, fraction)) = d.clock.frame() {
                    d.sources = self.points(frame, fraction);
                }
            }
        }
        Some(port::OutputHead {
            frame: read,
            queued: p.queued,
            observed: p.observed,
            uncertainty: p.uncertainty,
            sources: self.points(read, 0.),
            device,
        })
    }
    fn discard(&mut self) {
        self.submitted = None;
        self.read = None;
        self.quanta.clear();
        self.device.lose();
    }
    fn points(&self, read: u64, fraction: f64) -> Vec<port::OutputPoint> {
        let mut sources = Vec::with_capacity(port::PEERS);
        if let Some(q) = self.quanta.iter().find(|q| q.start <= read && read < q.end) {
            for span in &q.spans {
                if !span.valid() {
                    continue;
                }
                let Some(distance) = span.last.distance(span.first) else {
                    continue;
                };
                let ratio = if span.frames > 1 {
                    distance / (span.frames - 1) as f64
                } else {
                    1.
                };
                if span.frames as u64 != q.end - q.start
                    || (read - q.start) as f64 + fraction > (span.frames - 1) as f64
                    || !(0.999 - 1e-9..=1.001 + 1e-9).contains(&ratio)
                {
                    continue;
                }
                if let Some(position) = span
                    .first
                    .advance(((read - q.start) as f64 + fraction) * ratio)
                {
                    sources.push(port::OutputPoint {
                        peer: span.peer,
                        stream: span.stream,
                        position,
                        received: span.received,
                    });
                }
            }
        }
        sources
    }
    #[cfg(test)]
    pub(super) fn written(&mut self, frames: usize, spans: Vec<port::OutputSpan>) {
        self.written_at(frames, spans, Instant::now());
    }
    /// Only after the same successful backend write as the software receipt.
    pub(super) fn written_at(
        &mut self,
        frames: usize,
        spans: Vec<port::OutputSpan>,
        completed: Instant,
    ) {
        self.device.written(completed);
        let Some(start) = self.submitted else {
            return;
        };
        let Some(end) = start
            .checked_add(frames as u64)
            .filter(|_| frames > 0 && frames <= PCM && spans.len() <= port::PEERS)
        else {
            self.discard();
            return;
        };
        if self.quanta.len() == INTERVALS {
            self.quanta.pop_front();
        }
        self.quanta.push_back(Quantum { start, end, spans });
        self.submitted = Some(end);
    }
}

#[cfg(test)]
#[path = "playback_device_tests.rs"]
mod device_tests;
#[cfg(test)]
#[path = "playback_position_tests.rs"]
mod tests;
