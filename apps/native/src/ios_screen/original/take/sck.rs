//! Private real SDK construction on Main, sharing the actual take/port/leases.
//! Proposed codec times remain unqualified; no normal UI/factory enables this.
use super::*;
use crate::ios_screen::{
    frames::bgra::Storage,
    sck::{bridge::Bridge, native::Capture},
};
impl Take<Bridge<Capture>> {
    pub(in crate::ios_screen) fn start_sck<S: Session + 'static>(
        &mut self,
        start: StartedTake,
        scope: &Scope,
        raw: Plan,
        storage: Storage,
        wake: Wake,
        codec: impl FnOnce() -> Result<Encoder<S>> + Send + 'static,
        proposed: impl FnMut(&Frame) -> Result<Time> + Send + 'static,
    ) -> Result<()> {
        let prepared = self.prepared.clone();
        let bound = scope.clone();
        self.start(
            start,
            scope,
            raw,
            move |permit| Bridge::for_take(permit, bound, prepared, raw, storage),
            wake,
            codec,
            proposed,
        )
    }
}
