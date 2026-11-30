//! Source completion is measured; held presentation intervals are explicit.
//! One pending immutable image, no source clock, worker, timer or permission.
use super::super::super::super::video_worker::{self, android_screen::Source};
use super::OriginalCopy;
use std::sync::Arc;
const HOLD: u64 = 500_000;
const LOOKAHEAD: u64 = 100_000;
const MAX_TIME: u64 = 9_007_199_254_740_991;
type Result<T> = std::result::Result<T, video_worker::Error>;
struct Pending {
    image: Arc<OriginalCopy>,
    at: u64,
}
pub(crate) struct Delivery {
    start: u64,
    pending: Option<Pending>,
    previous: Option<super::Info>,
    end: Option<u64>,
    last_now: Option<u64>,
    cut: bool,
    finished: bool,
    failed: Option<video_worker::Error>,
}
impl Delivery {
    pub(crate) fn new(start: u64) -> Result<Self> {
        if start > MAX_TIME {
            return Err(video_worker::Error::Input);
        }
        Ok(Self {
            start,
            pending: None,
            previous: None,
            end: None,
            last_now: None,
            cut: false,
            finished: false,
            failed: None,
        })
    }
    fn active(&self) -> Result<()> {
        if let Some(e) = self.failed {
            return Err(e);
        }
        if self.finished {
            return Err(video_worker::Error::State);
        }
        Ok(())
    }
    fn latch<T>(&mut self, result: Result<T>, bound: &Source) -> Result<T> {
        if let Err(e) = result {
            #[cfg(test)]
            eprintln!(
                "android original delivery reject: error={e:?} start={} end={:?} pending={:?} now={:?} sequence={:?}",
                self.start,
                self.end,
                self.pending.as_ref().map(|p| p.at),
                self.last_now,
                self.previous.as_ref().map(|p| p.sequence())
            );
            self.failed = Some(e);
            bound.fail(e);
        }
        result
    }
    fn limit(&self, stop: u64) -> Result<()> {
        if stop < self.start || stop > MAX_TIME || self.end.is_some_and(|end| end > stop) {
            #[cfg(test)]
            eprintln!(
                "android original stop reject: stop={stop} start={} end={:?}",
                self.start, self.end
            );
            return Err(video_worker::Error::Input);
        }
        Ok(())
    }
    fn send(&mut self, end: u64, complete: bool, bound: &mut Source) -> Result<()> {
        let Some(p) = &mut self.pending else {
            return Ok(());
        };
        if end < p.at || end > MAX_TIME {
            #[cfg(test)]
            eprintln!(
                "android original interval reject: end={end} pending={}",
                p.at
            );
            return Err(video_worker::Error::Input);
        }
        while end - p.at >= HOLD || complete && end > p.at {
            let duration = (end - p.at).min(HOLD) as u32;
            bound.present(p.image.clone(), p.at, duration)?;
            p.at += u64::from(duration);
            self.end = Some(p.at);
        }
        Ok(())
    }
    pub(crate) fn frame(
        &mut self,
        image: Arc<OriginalCopy>,
        stop: Option<u64>,
        bound: &mut Source,
    ) -> Result<()> {
        self.active()?;
        let r = (|| {
            let info = image.info();
            let at = info.timing().at_us();
            if at < self.start
                || self
                    .previous
                    .as_ref()
                    .map_or(info.sequence() != 1, |old| !info.follows(old))
            {
                #[cfg(test)]
                eprintln!(
                    "android original sequence reject: at={at} start={} sequence={} old={:?} follows={:?} source={:?} anchor={:?} raw={:?} signal={:?} observed={:?}",
                    self.start,
                    info.sequence(),
                    self.previous.as_ref().map(|p| p.sequence()),
                    self.previous.as_ref().map(|p| info.follows(p)),
                    self.previous.as_ref().map(|p| info.same_source(p)),
                    self.previous
                        .as_ref()
                        .map(|p| info.timing().fact().anchor() == p.timing().fact().anchor()),
                    self.previous.as_ref().map(|p| (
                        info.timing().fact().raw_image_ns(),
                        p.timing().fact().raw_image_ns()
                    )),
                    self.previous.as_ref().map(|p| (
                        info.timing().fact().signal_ns(),
                        p.timing().fact().signal_ns()
                    )),
                    self.previous
                        .as_ref()
                        .map(|p| info.timing().fact().observed().before
                            >= p.timing().fact().observed().after)
                );
                return Err(video_worker::Error::Input);
            }
            self.previous = Some(info.clone());
            if let Some(stop) = stop {
                self.limit(stop)?;
                if at >= stop {
                    self.cut = true;
                    return Ok(());
                }
            }
            if self.cut {
                #[cfg(test)]
                eprintln!("android original cut reject: at={at} stop={stop:?}");
                return Err(video_worker::Error::Input);
            }
            self.send(at, true, bound)?;
            self.pending = Some(Pending { image, at });
            Ok(())
        })();
        self.latch(r, bound)
    }
    pub(crate) fn advance(
        &mut self,
        now: u64,
        stop: Option<u64>,
        bound: &mut Source,
    ) -> Result<()> {
        self.active()?;
        let r = (|| {
            if now > MAX_TIME || self.last_now.is_some_and(|n| now < n) {
                #[cfg(test)]
                eprintln!(
                    "android original clock reject: now={now} last={:?}",
                    self.last_now
                );
                return Err(video_worker::Error::Input);
            }
            self.last_now = Some(now);
            if let Some(stop) = stop {
                self.limit(stop)?;
            }
            let end = stop.map_or(now.saturating_sub(LOOKAHEAD), |s| {
                s.min(now.saturating_sub(LOOKAHEAD))
            });
            if self.pending.as_ref().is_some_and(|p| end < p.at) {
                return Ok(());
            }
            self.send(end, false, bound)
        })();
        self.latch(r, bound)
    }
    pub(crate) fn deadline_us(&self) -> Option<u64> {
        if self.finished || self.failed.is_some() {
            return None;
        }
        self.pending
            .as_ref()?
            .at
            .checked_add(HOLD + LOOKAHEAD)
            .filter(|n| *n <= MAX_TIME)
    }
    pub(crate) fn finish(&mut self, stop: u64, bound: &mut Source) -> Result<()> {
        self.active()?;
        let r = (|| {
            self.limit(stop)?;
            self.send(stop, true, bound)?;
            if self.end != Some(stop) {
                return Err(video_worker::Error::Input);
            }
            self.pending = None;
            self.finished = true;
            Ok(())
        })();
        self.latch(r, bound)
    }
}
