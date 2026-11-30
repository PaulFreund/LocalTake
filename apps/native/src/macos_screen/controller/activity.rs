//! A local preview owns only capture/conversion; it has no encoder or publisher.
//! Both variants retain the existing source/SDK joins before replacement.
use super::{Driver, Handle, Progress, Result, Session, Source, Status};
use crate::macos_screen::source::{Sink, preview::Preview};
use crate::macos_screen::stream::LiveFrame;
use std::sync::Arc;

pub(super) enum Activity<D: Driver> {
    Live(Session<D>),
    Preview(Source<D>),
}
struct Local;
impl Sink for Local {
    fn frame(&self, _: u64, _: &LiveFrame<'_>) -> Result<()> {
        // Source performs its existing clock/color/alpha checks and bounded
        // thumbnail offer after this call. No packet or recording output exists.
        Ok(())
    }
    fn close(&self) {}
}
impl<D: Driver> Activity<D> {
    pub(super) fn start(&mut self) -> Result<()> {
        match self {
            Self::Live(session) => session.start(),
            Self::Preview(source) => source.control().start(Arc::new(Local)),
        }
    }
    pub(super) fn stop(&self) {
        match self {
            Self::Live(session) => session.handle().stop(),
            Self::Preview(source) => source.control().stop(),
        }
    }
    pub(super) fn handle(&self) -> Option<Handle> {
        match self {
            Self::Live(session) => Some(session.handle()),
            Self::Preview(_) => None,
        }
    }
    pub(super) fn preview(&self) -> Preview {
        match self {
            Self::Live(session) => session.preview(),
            Self::Preview(source) => source.control().preview(),
        }
    }
    pub(super) fn status(&self) -> (Progress, Option<Status>) {
        match self {
            Self::Live(session) => {
                let status = session.handle().progress();
                (status.progress(), Some(status))
            }
            Self::Preview(source) => (source.control().progress(), None),
        }
    }
    pub(super) fn progress(&mut self) -> (Progress, Option<Status>) {
        match self {
            Self::Live(session) => {
                let status = session.progress();
                (status.progress(), Some(status))
            }
            Self::Preview(source) => (source.progress(), None),
        }
    }
}
