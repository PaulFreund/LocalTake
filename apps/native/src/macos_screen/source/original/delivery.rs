//! One immutable acquisition and bounded presentation of unchanged content.
//! Held intervals are presentation policy, never new capture timestamps.
use super::{Bound, Error, Result, error};
use crate::macos_screen::stream::{Info, original::OriginalCopy};
use std::sync::Arc;
pub(super) const HOLD_US: u64 = 500_000;
const LOOKAHEAD_US: u64 = 100_000;
const MAX_TIME: u64 = 9_007_199_254_740_991;
struct Pending {
    image: Arc<OriginalCopy>,
    at: u64,
}
pub(super) struct Delivery {
    start: u64,
    pending: Option<Pending>,
    previous: Option<Info>,
    end: Option<u64>,
    cut: bool,
}
impl Delivery {
    pub(super) fn new(start: u64) -> Self {
        Self {
            start,
            pending: None,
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
                self.pending.as_ref().map(|p| p.at)
            );
            return Err(Error::Time);
        }
        Ok(())
    }
    fn send(&mut self, end: u64, complete: bool, bound: &mut Bound) -> Result<()> {
        let Some(pending) = &mut self.pending else {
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
                .present(pending.image.clone(), pending.at, duration)
                .map_err(error)?;
            pending.at += u64::from(duration);
            self.end = Some(pending.at);
        }
        Ok(())
    }
    pub(super) fn deadline(&self) -> Result<Option<u64>> {
        self.pending
            .as_ref()
            .map(|p| {
                p.at.checked_add(HOLD_US + LOOKAHEAD_US)
                    .filter(|at| *at <= MAX_TIME)
                    .ok_or(Error::Time)
            })
            .transpose()
    }
    /// Present active original content after100ms lookahead. This grants no
    /// new acquisition and no successful SDK or recording completion.
    pub(super) fn advance(&mut self, now: u64, stop: Option<u64>, bound: &mut Bound) -> Result<()> {
        let end = now.saturating_sub(LOOKAHEAD_US);
        let end = stop.map_or(end, |stop| end.min(stop));
        if self.pending.as_ref().is_some_and(|p| end < p.at) {
            return Ok(());
        }
        self.send(end, false, bound)
    }
    pub(super) fn frame(
        &mut self,
        image: OriginalCopy,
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
        if at < self.start {
            #[cfg(test)]
            eprintln!(
                "screen original delivery before start: at_us={at} start_us={} sequence={}",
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
        self.send(at, true, bound)?;
        self.pending = Some(Pending {
            image: Arc::new(image),
            at,
        });
        Ok(())
    }
    pub(super) fn finish(&mut self, stop: u64, bound: &mut Bound) -> Result<()> {
        self.limit(stop)?;
        self.send(stop, true, bound)?;
        if self.end != Some(stop) {
            #[cfg(test)]
            eprintln!(
                "screen original delivery incomplete interval: stop_us={stop} delivered_end_us={:?} pending_at_us={:?}",
                self.end,
                self.pending.as_ref().map(|p| p.at)
            );
            return Err(Error::Time);
        }
        self.pending = None;
        Ok(())
    }
}
