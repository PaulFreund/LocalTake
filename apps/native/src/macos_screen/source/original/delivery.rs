//! Ordered original acquisitions and bounded presentation of unchanged content.
//! Held intervals are presentation policy, never new capture timestamps.
use super::{Bound, Error, Result, error};
use crate::macos_screen::stream::{Info, original::OriginalCopy};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
pub(super) const HOLD_US: u64 = 500_000;
const LOOKAHEAD_US: u64 = 100_000;
// Current picture plus lookahead, including bursts of small pictures. The
// byte limit admits eight UHD NV12 pictures at the highest supported rate.
const MAX_PENDING_FRAMES: usize = 128;
const MAX_PENDING_BYTES: usize = 100 * 1024 * 1024;
const DRAIN_WAIT: Duration = Duration::from_secs(2);
const MAX_TIME: u64 = 9_007_199_254_740_991;
struct Pending {
    image: Arc<OriginalCopy>,
    at: u64,
}
pub(super) struct Delivery {
    start: u64,
    pending: VecDeque<Pending>,
    previous: Option<Info>,
    end: Option<u64>,
    cut: bool,
}
impl Delivery {
    pub(super) fn new(start: u64) -> Self {
        Self {
            start,
            pending: VecDeque::new(),
            previous: None,
            end: None,
            cut: false,
        }
    }
    pub(super) fn limit(&self, stop: u64) -> Result<()> {
        if stop < self.start || stop > MAX_TIME || self.end.is_some_and(|end| end > stop) {
            #[cfg(test)]
            eprintln!(
                "screen original delivery stop rejected: start_us={} stop_us={stop} delivered_end_us={:?} pending_at_us={:?}",
                self.start,
                self.end,
                self.pending.front().map(|p| p.at)
            );
            return Err(Error::Time);
        }
        Ok(())
    }
    fn send(
        &mut self,
        end: u64,
        complete: bool,
        bound: &mut Bound,
        drain_deadline: Option<Instant>,
    ) -> Result<()> {
        let Some(pending) = self.pending.front_mut() else {
            return Ok(());
        };
        if end < pending.at || end > MAX_TIME {
            #[cfg(test)]
            eprintln!(
                "screen original delivery interval rejected: requested_end_us={end} pending_at_us={} acquisition_us={} delivered_end_us={:?} complete={complete}",
                pending.at,
                pending.image.info().presentation_us(),
                self.end
            );
            return Err(Error::Time);
        }
        while end - pending.at >= HOLD_US || complete && end > pending.at {
            let duration = (end - pending.at).min(HOLD_US) as u32;
            bound
                .present(pending.image.clone(), pending.at, duration, drain_deadline)
                .map_err(error)?;
            pending.at += u64::from(duration);
            self.end = Some(pending.at);
        }
        Ok(())
    }
    fn send_transitions(
        &mut self,
        end: u64,
        bound: &mut Bound,
        drain_deadline: Option<Instant>,
    ) -> Result<()> {
        while let Some(next) = self.pending.get(1).map(|p| p.at).filter(|at| *at <= end) {
            self.send(next, true, bound, drain_deadline)?;
            self.pending.pop_front();
        }
        Ok(())
    }
    pub(super) fn deadline(&self) -> Result<Option<u64>> {
        self.pending
            .front()
            .map(|p| {
                let hold = p.at.checked_add(HOLD_US).ok_or(Error::Time)?;
                let next = self.pending.get(1).map_or(hold, |p| p.at.min(hold));
                next.checked_add(LOOKAHEAD_US)
                    .filter(|at| *at <= MAX_TIME)
                    .ok_or(Error::Time)
            })
            .transpose()
    }
    /// Delay both frame transitions and static holds so an arriving Stop can
    /// still delimit the original. The live observer receives each frame now.
    pub(super) fn advance(&mut self, now: u64, stop: Option<u64>, bound: &mut Bound) -> Result<()> {
        let end = now.saturating_sub(LOOKAHEAD_US);
        let end = stop.map_or(end, |stop| end.min(stop));
        self.send_transitions(end, bound, None)?;
        if self.pending.front().is_some_and(|p| end < p.at) {
            return Ok(());
        }
        self.send(end, false, bound, None)
    }
    pub(super) fn frame(
        &mut self,
        image: OriginalCopy,
        now: u64,
        stop: Option<u64>,
        bound: &mut Bound,
    ) -> Result<()> {
        let info = image.info();
        let at = info.presentation_us();
        if self.previous.as_ref().map_or(info.sequence() != 1, |p| {
            p.sequence().checked_add(1) != Some(info.sequence()) || info.follows(p).is_err()
        }) {
            #[cfg(test)]
            eprintln!(
                "screen original delivery sequence rejected: sequence={} at_us={at} previous_sequence={:?} previous_at_us={:?} follows={:?}",
                info.sequence(),
                self.previous.as_ref().map(|p| p.sequence()),
                self.previous.as_ref().map(|p| p.presentation_us()),
                self.previous.as_ref().map(|p| info.follows(p))
            );
            return Err(Error::Time);
        }
        self.previous = Some(info.clone());
        if at < self.start || self.end.is_some_and(|end| at < end) {
            #[cfg(test)]
            eprintln!(
                "screen original delivery before start or delivered media: at_us={at} start_us={} sequence={}",
                self.start,
                info.sequence()
            );
            return Err(Error::Time);
        }
        if let Some(stop) = stop {
            self.limit(stop)?;
            if at >= stop {
                self.cut = true;
                return Ok(());
            }
        }
        if self.cut {
            #[cfg(test)]
            eprintln!(
                "screen original delivery after cut: at_us={at} stop_us={stop:?} sequence={}",
                info.sequence()
            );
            return Err(Error::Time);
        }
        let frame_bytes = image.bytes().len();
        self.pending.push_back(Pending {
            image: Arc::new(image),
            at,
        });
        let safe = now.saturating_sub(LOOKAHEAD_US);
        // Drain known transitions while consuming a burst. Extend unchanged
        // content only after the acquisition queue has been fully drained.
        self.send_transitions(stop.map_or(safe, |stop| safe.min(stop)), bound, None)?;
        if self.pending.len() > MAX_PENDING_FRAMES
            || self.pending.len().saturating_mul(frame_bytes) > MAX_PENDING_BYTES
        {
            return Err(Error::Limit);
        }
        Ok(())
    }
    pub(super) fn preserve_prefix(&mut self, stop: Option<u64>, bound: &mut Bound) -> Result<()> {
        let Some(last) = self.pending.back().map(|p| p.at) else {
            return Ok(());
        };
        let end = stop.map_or(last, |stop| last.min(stop));
        self.limit(end)?;
        self.send_transitions(end, bound, Some(Instant::now() + DRAIN_WAIT))
    }
    pub(super) fn finish(&mut self, stop: u64, bound: &mut Bound) -> Result<()> {
        self.limit(stop)?;
        while self.pending.back().is_some_and(|p| p.at >= stop) {
            self.pending.pop_back();
        }
        let drain_deadline = Some(Instant::now() + DRAIN_WAIT);
        self.send_transitions(stop, bound, drain_deadline)?;
        self.send(stop, true, bound, drain_deadline)?;
        if self.end != Some(stop) {
            #[cfg(test)]
            eprintln!(
                "screen original delivery incomplete interval: stop_us={stop} delivered_end_us={:?} pending_at_us={:?}",
                self.end,
                self.pending.front().map(|p| p.at)
            );
            return Err(Error::Time);
        }
        self.pending.clear();
        Ok(())
    }
}
