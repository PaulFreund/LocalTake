//! Bounded, explicit Screen presentation holds. Source timestamps are retained
//! unchanged. This owns no source, thread, clock authority, file or permission.
use super::{
    screen_frame::Frame,
    video_encoder::Settings,
    video_worker::screen::{HOLD_US, Kind, LOOKAHEAD_US, Origin},
};
use std::{collections::VecDeque, sync::Arc};
const MAX_FRAMES: usize = 8;
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_TIME: u64 = 9_007_199_254_740_991;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    Late,
    Capacity,
    State,
    Empty,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Input => "Screen-Zeit oder Bildformat ungültig.",
            Self::Late => {
                "Screen-Bild oder Stop liegt vor bereits ausgegebener Zeit. Teilbestand erhalten."
            }
            Self::Capacity => "Screen-Zeitpuffer voll. Keine stille Bildverwerfung.",
            Self::State => "Screen-Kadenz bereits beendet oder fehlgeschlagen.",
            Self::Empty => "Kein bestätigtes Screen-Bild für den Aufnahmezeitraum.",
        })
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
struct Raw {
    qpc: i64,
    at: u64,
    bytes: Arc<[u8]>,
}
pub(crate) struct Picture {
    pub(crate) at_us: u64,
    pub(crate) duration_us: u32,
    pub(crate) origin: Origin,
    pub(crate) bytes: Arc<[u8]>,
}
pub(crate) struct Cadence {
    start: u64,
    cursor: Option<u64>,
    current: Option<Raw>,
    pending: VecDeque<Raw>,
    bytes: usize,
    frame_bytes: usize,
    last_raw: Option<(i64, u64)>,
    last_now: Option<u64>,
    stop: Option<u64>,
    emitted: u64,
    finished: bool,
    failed: Option<Error>,
}
impl Cadence {
    pub(crate) fn new(start_us: u64, settings: Settings) -> Result<Self> {
        let frame_bytes = settings.frame_bytes().map_err(|_| Error::Input)?;
        if start_us > MAX_TIME || settings.rate_num != 30 || settings.rate_den != 1 {
            return Err(Error::Input);
        }
        Ok(Self {
            start: start_us,
            cursor: None,
            current: None,
            pending: VecDeque::new(),
            bytes: 0,
            frame_bytes,
            last_raw: None,
            last_now: None,
            stop: None,
            emitted: 0,
            finished: false,
            failed: None,
        })
    }
    fn active(&self) -> Result<()> {
        if let Some(e) = self.failed {
            return Err(e);
        }
        if self.finished {
            return Err(Error::State);
        }
        Ok(())
    }
    fn latch<T>(&mut self, r: Result<T>) -> Result<T> {
        if let Err(e) = &r {
            self.failed = Some(*e);
        }
        r
    }
    /// Only a frame already admitted by the strict QPC/color bridge belongs here.
    /// Post-stop frames are ignored explicitly; no captured time is fabricated.
    pub(crate) fn push(&mut self, frame: Frame) -> Result<bool> {
        self.active()?;
        let r = (|| {
            if frame.qpc_100ns <= 0
                || frame.local_us > MAX_TIME
                || frame.nv12.len() != self.frame_bytes
                || self
                    .last_raw
                    .is_some_and(|(q, t)| frame.qpc_100ns <= q || frame.local_us <= t)
            {
                return Err(Error::Input);
            }
            if self.stop.is_some_and(|stop| frame.local_us >= stop) {
                return Ok(false);
            }
            if self.emitted > 0 && self.cursor.is_some_and(|at| frame.local_us < at) {
                return Err(Error::Late);
            }
            let raw = Raw {
                qpc: frame.qpc_100ns,
                at: frame.local_us,
                bytes: frame.nv12.into(),
            };
            // Before Start, retain only the latest known source state. Nothing
            // before Start is an original picture; its use at Start is a hold.
            if raw.at <= self.start && self.emitted == 0 {
                self.pending.clear();
                self.current = None;
                self.bytes = 0;
            }
            if self.pending.len() + usize::from(self.current.is_some()) >= MAX_FRAMES
                || self.bytes + self.frame_bytes > MAX_BYTES
            {
                return Err(Error::Capacity);
            }
            self.last_raw = Some((raw.qpc, raw.at));
            self.bytes += self.frame_bytes;
            self.pending.push_back(raw);
            Ok(true)
        })();
        self.latch(r)
    }
    pub(crate) fn stop(&mut self, stop_us: u64) -> Result<()> {
        self.active()?;
        let r = (|| {
            if stop_us < self.start || stop_us > MAX_TIME || self.stop.is_some_and(|s| s != stop_us)
            {
                return Err(Error::Input);
            }
            if self.cursor.is_some_and(|at| stop_us < at) {
                return Err(Error::Late);
            }
            self.stop = Some(stop_us);
            while self.pending.back().is_some_and(|r| r.at >= stop_us) {
                self.pending.pop_back();
                self.bytes -= self.frame_bytes;
            }
            Ok(())
        })();
        self.latch(r)
    }
    /// Drain on the source owner, never on the UI. 100ms lookahead reduces late
    /// source/stop races; a later frame crossing committed time still fails.
    /// A real provider must keep consuming through Stop+lookahead, then join.
    pub(crate) fn next(&mut self, now_us: u64) -> Result<Option<Picture>> {
        if self.finished {
            return Ok(None);
        }
        self.active()?;
        let r = (|| {
            if now_us > MAX_TIME || self.last_now.is_some_and(|n| now_us < n) {
                return Err(Error::Input);
            }
            self.last_now = Some(now_us);
            let safe = now_us.saturating_sub(LOOKAHEAD_US);
            let end = self.stop.map_or(safe, |s| s.min(safe));
            loop {
                if self.current.is_none() {
                    if !self.pending.front().is_some_and(|f| f.at <= end) {
                        if self.stop.is_some_and(|s| safe >= s) {
                            return Err(Error::Empty);
                        }
                        return Ok(None);
                    }
                    let raw = self.pending.pop_front().unwrap();
                    self.cursor = Some(raw.at.max(self.start));
                    self.current = Some(raw);
                }
                let at = self.cursor.unwrap();
                if self.stop.is_some_and(|stop| at == stop && safe >= stop) {
                    self.finished = true;
                    self.current = None;
                    self.pending.clear();
                    self.bytes = 0;
                    return Ok(None);
                }
                if self.pending.front().is_some_and(|f| f.at <= at) {
                    let next = self.pending.pop_front().unwrap();
                    if next.at < at && self.emitted > 0 {
                        return Err(Error::Late);
                    }
                    self.bytes -= self.frame_bytes;
                    self.current = Some(next);
                    continue;
                }
                let next_source = self.pending.front().map(|f| f.at).filter(|t| *t <= end);
                let regular_end = at.checked_add(u64::from(HOLD_US)).ok_or(Error::Input)?;
                let until = if let Some(t) = next_source {
                    regular_end.min(t)
                } else if regular_end <= end {
                    regular_end
                } else if self.stop.is_some_and(|s| s <= safe) {
                    end
                } else {
                    return Ok(None);
                };
                if until <= at || until > end {
                    return Ok(None);
                }
                let raw = self.current.as_ref().unwrap();
                let origin = Origin {
                    qpc_100ns: raw.qpc,
                    source_us: raw.at,
                    kind: if raw.at == at {
                        Kind::Captured
                    } else {
                        Kind::Held
                    },
                };
                let picture = Picture {
                    at_us: at,
                    duration_us: (until - at) as u32,
                    origin,
                    bytes: raw.bytes.clone(),
                };
                origin
                    .validate(at, picture.duration_us)
                    .map_err(|_| Error::Input)?;
                self.cursor = Some(until);
                self.emitted += 1;
                return Ok(Some(picture));
            }
        })();
        self.latch(r)
    }
    pub(crate) fn finished(&self) -> bool {
        self.finished
    }
    pub(crate) fn next_deadline_us(&self) -> Option<u64> {
        if self.finished || self.failed.is_some() {
            return None;
        }
        let Some(at) = self
            .cursor
            .or_else(|| self.pending.front().map(|r| r.at.max(self.start)))
        else {
            return self.stop?.checked_add(LOOKAHEAD_US);
        };
        let next = at.checked_add(u64::from(HOLD_US))?;
        let next = self
            .pending
            .front()
            .map_or(next, |r| if r.at > at { next.min(r.at) } else { next });
        self.stop
            .map_or(next, |s| next.min(s))
            .checked_add(LOOKAHEAD_US)
    }
}
#[cfg(test)]
#[path = "../../../tests/windows-screen-cadence/cadence_tests.rs"]
mod tests;
