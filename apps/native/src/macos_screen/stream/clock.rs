//! Reuse the exact rational/outward projection source, with this adapter's
//! Time/Error types. No fork or changes to the camera's arithmetic/tests.
use super::{Error, Result, Time};
use std::time::Instant;
#[path = "../../video_source/macos/clock.rs"]
mod projection;
pub(crate) use projection::{Relation, Stamp};
#[derive(Clone, Copy)]
pub(super) struct Observation {
    pub status: i32,
    pub before: Instant,
    pub host: Time,
    pub after: Instant,
    pub relation: Relation,
    pub checked: Instant,
}
pub(super) fn project(origin: Instant, source: Time, observed: Observation) -> Result<Stamp> {
    if observed.status != 0 {
        return Err(Error::Clock(observed.status));
    }
    projection::Anchor::new(origin, observed.before, observed.host, observed.after)?.map(
        source,
        observed.relation,
        observed.checked,
    )
}
pub(super) fn follows(current: Stamp, previous: Stamp) -> bool {
    current.follows(previous)
}
#[derive(Clone, Copy)]
pub(super) struct Binding {
    source: usize,
    host: usize,
}
impl Binding {
    pub(super) fn new(
        source: usize,
        source_is_clock: bool,
        host: usize,
        host_is_clock: bool,
    ) -> Result<Self> {
        if source == 0 || host == 0 || !source_is_clock || !host_is_clock {
            return Err(Error::Time);
        }
        Ok(Self { source, host })
    }
    pub(super) fn check(self, current_source: usize, current_host: usize) -> Result<()> {
        if current_source == self.source && current_host == self.host {
            Ok(())
        } else {
            Err(Error::Changed)
        }
    }
}
