//! AudioQueue data path and owned source worker. The native registration is
//! reached only by an explicit scoped input. Generic Mac microphone factories
//! remain disabled; queue routing, permission and change guards are retained.
use super::{
    CaptureStart, Correlation, Error, Format, LiveTimeline, Packet, Result, Settings, Timeline,
    audio_worker,
};
use std::time::Instant;
pub(crate) mod events;
pub(crate) mod ffi;
mod input;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod ios;
#[cfg(target_os = "macos")]
mod native;
mod queue;
pub(crate) use queue::Permit;
#[cfg(target_os = "macos")]
pub(crate) use route::verify_queue_uid;
mod route;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod selection;

enum Delivery {
    Recording(Timeline, audio_worker::Input, Settings),
    Live(LiveTimeline, std::sync::Arc<dyn super::Observer>, Settings),
    Failed,
}
impl Delivery {
    fn new(
        start: CaptureStart,
        format: Format,
        correlation: Correlation,
        origin: Instant,
    ) -> Result<Self> {
        match start {
            CaptureStart::Recording(start) => {
                let mut timeline = Timeline::new(start.take, format, correlation)?;
                timeline.observe(start.observer);
                Ok(Self::Recording(timeline, start.samples, format.settings()))
            }
            CaptureStart::Live(observer) => Ok(Self::Live(
                LiveTimeline::new(origin, format, correlation, observer.clone())?,
                observer,
                format.settings(),
            )),
        }
    }
    fn drain(
        &mut self,
        input: &mut input::Consumer,
        now: Instant,
        mut admitted: impl FnMut() -> Result<()>,
    ) -> Result<usize> {
        if matches!(self, Self::Failed) {
            return Err(Error::State);
        }
        let result = (|| {
            let expected = match self {
                Self::Recording(_, _, settings) | Self::Live(_, _, settings) => *settings,
                Self::Failed => return Err(Error::State),
            };
            if input.settings() != expected {
                return Err(Error::Input);
            }
            let mut count = 0;
            for _ in 0..input::SLOTS {
                admitted()?;
                let Some(lease) = input.next()? else { break };
                admitted()?;
                match self {
                    Self::Recording(timeline, samples, _) => {
                        timeline.push(samples, lease.packet(), now)?
                    }
                    Self::Live(timeline, _, _) => timeline.push(lease.packet(), now)?,
                    Self::Failed => return Err(Error::State),
                }
                count += 1;
            }
            Ok(count)
        })();
        if let Err(error) = result {
            input.close();
            match self {
                Self::Recording(_, samples, _) => samples.fail(match error {
                    Error::Worker(e) => e,
                    Error::Timestamp => audio_worker::Error::Clock,
                    Error::Input => audio_worker::Error::Input,
                    _ => audio_worker::Error::Interrupted,
                }),
                Self::Live(_, observer, _) => observer.close(),
                Self::Failed => {}
            }
            *self = Self::Failed;
        }
        result
    }
}

#[cfg(test)]
mod tests;
