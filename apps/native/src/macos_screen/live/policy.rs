//! Live presentation only. These intervals never modify capture metadata.
use super::{Error, Result};
pub(crate) const HOLD_US: u64 = 500_000;
pub(crate) const LOOKAHEAD_US: u64 = 100_000;
pub(crate) const MAX_GAP_US: u64 = 1_000_000;
pub(crate) const MAX_TIME: u64 = 9_007_199_254_740_991;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Captured,
    Held,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Wait,
    SkipNext,
    Emit(u32),
    Reset(u64),
}
pub(crate) fn choose(at: u64, kind: Kind, now: u64, next: Option<u64>) -> Result<Action> {
    if at > MAX_TIME || now > MAX_TIME || next.is_some_and(|n| n > MAX_TIME) {
        return Err(Error::Time);
    }
    if next.is_some_and(|n| n <= at) {
        return Ok(Action::SkipNext);
    }
    if now.saturating_sub(at) > MAX_GAP_US || next.is_some_and(|n| n - at > MAX_GAP_US) {
        return Ok(Action::Reset(next.map_or(now, |n| n.max(now))));
    }
    let duration = match next {
        Some(next) => next - at,
        None => {
            let elapsed = now.saturating_sub(at);
            let wait = match kind {
                Kind::Captured => LOOKAHEAD_US,
                Kind::Held => HOLD_US,
            };
            if elapsed < wait {
                return Ok(Action::Wait);
            }
            elapsed
        }
    }
    .min(HOLD_US);
    if duration == 0 || at.checked_add(duration).is_none_or(|end| end > MAX_TIME) {
        return Err(Error::Time);
    }
    Ok(Action::Emit(duration as u32))
}
pub(super) fn deadline(at: u64, kind: Kind) -> Result<u64> {
    at.checked_add(match kind {
        Kind::Captured => LOOKAHEAD_US,
        Kind::Held => HOLD_US,
    })
    .filter(|end| *end <= MAX_TIME)
    .ok_or(Error::Time)
}
