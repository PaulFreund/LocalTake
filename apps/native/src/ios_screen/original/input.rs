//! A private source/take and proposed-presentation contract. These checks do
//! NOT qualify ReplayKit acquisition time, invoke a recorder or publish Complete.
//! A native opener/recording route remains unavailable pending that evidence.
use super::picture::{Converter, Picture};
use crate::ios_screen::{
    Error, Result,
    frames::ordered::{Frame, Source},
};
use crate::video_encoder::{Settings, Time};
use localtake_native_core::{PreparedTake, StartedTake, StoppedTake};

const MAX_TIME: u64 = 9_007_199_254_740_991;
fn micros(ms: f64) -> Result<u64> {
    let us = (ms * 1000.).round();
    if !us.is_finite() || !(0. ..=MAX_TIME as f64).contains(&us) {
        return Err(Error::Time);
    }
    Ok(us as u64)
}
fn same_take(a: &PreparedTake, b: &PreparedTake) -> bool {
    a.token() == b.token()
        && a.origin() == b.origin()
        && a.room_id() == b.room_id()
        && a.participant_id() == b.participant_id()
        && a.recording_id() == b.recording_id()
        && a.clock().id == b.clock().id
}
pub(in crate::ios_screen) struct Input {
    prepared: PreparedTake,
    source: Source,
    source_id: uuid::Uuid,
    converter: Converter,
    started: Option<StartedTake>,
    end: Option<u64>,
    frames: u64,
    failed: bool,
    stopped: bool,
}
impl Input {
    /// Called with the actual port in the joint owner's consumer factory. No
    /// active check: normal stop must still drain its already admitted prefix.
    pub(super) fn new(prepared: PreparedTake, settings: Settings, source: Source) -> Result<Self> {
        Ok(Self {
            prepared,
            source,
            source_id: uuid::Uuid::new_v4(),
            converter: Converter::new(settings)?,
            started: None,
            end: None,
            frames: 0,
            failed: false,
            stopped: false,
        })
    }
    pub(in crate::ios_screen) fn prepared(&self) -> &PreparedTake {
        &self.prepared
    }
    pub(in crate::ios_screen) fn start(&mut self, start: StartedTake) -> Result<()> {
        let result = (|| {
            if self.failed
                || self.stopped
                || self.started.is_some()
                || !same_take(&self.prepared, start.prepared())
            {
                return Err(Error::State);
            }
            micros(start.local_start_ms())?;
            self.started = Some(start);
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn interval(&self, frame: &Frame, time: Time) -> Result<u64> {
        if self.failed || self.stopped {
            return Err(Error::State);
        }
        let start = self.started.as_ref().ok_or(Error::State)?;
        if !self.source.contains(frame) {
            return Err(Error::State);
        }
        if let Some(bound) = frame.bound_take() {
            if !same_take(&self.prepared, bound) {
                return Err(Error::State);
            }
            let clock = frame.sdk_clock().ok_or(Error::Time)?;
            if clock.origin() != self.prepared.origin() || clock.source() != frame.meta().pts {
                return Err(Error::Time);
            }
        }
        if !(1..=1_000_000).contains(&time.duration_us)
            || time.timestamp_us > MAX_TIME
            || self.end.unwrap_or(micros(start.local_start_ms())?) != time.timestamp_us
        {
            return Err(Error::Time);
        }
        time.timestamp_us
            .checked_add(u64::from(time.duration_us))
            .filter(|end| *end <= MAX_TIME)
            .ok_or(Error::Time)
    }
    /// An explicitly supplied codec interval is checked, never manufactured
    /// from native PTS or callback arrival. It is NOT an acquisition-clock proof.
    pub(in crate::ios_screen) fn frame<'a>(
        &'a mut self,
        frame: &'a Frame,
        time: Time,
    ) -> Result<Sample<'a>> {
        let checked = self.interval(frame, time).and_then(|end| {
            self.frames
                .checked_add(1)
                .map(|count| (end, count))
                .ok_or(Error::State)
        });
        let (end, count) = match checked {
            Ok(v) => v,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        let picture = match self.converter.convert(frame) {
            Ok(picture) => picture,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        self.end = Some(end);
        self.frames = count;
        Ok(Sample {
            picture,
            time,
            prepared: &self.prepared,
            source_id: self.source_id,
        })
    }
    /// Only the proposed presentation window is complete. SDK retirement,
    /// codec/store drain and actual joins remain separate mandatory facts.
    pub(in crate::ios_screen) fn stop(&mut self, stop: &StoppedTake) -> Result<Prefix> {
        let result = (|| {
            let start = self.started.as_ref().ok_or(Error::State)?;
            if self.failed
                || self.stopped
                || !same_take(&self.prepared, stop.started().prepared())
                || start.local_start_ms() != stop.started().local_start_ms()
                || start.server_start_ms() != stop.started().server_start_ms()
            {
                return Err(Error::State);
            }
            let end = micros(stop.local_stop_ms())?;
            if self.frames == 0 || self.end != Some(end) {
                return Err(Error::Time);
            }
            self.stopped = true;
            Ok(Prefix {
                prepared: self.prepared.clone(),
                frames: self.frames,
                end_us: end,
            })
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
pub(crate) struct Sample<'a> {
    picture: Picture<'a>,
    time: Time,
    prepared: &'a PreparedTake,
    source_id: uuid::Uuid,
}
impl Sample<'_> {
    pub(crate) fn picture(&self) -> &Picture<'_> {
        &self.picture
    }
    pub(crate) fn time(&self) -> Time {
        self.time
    }
    pub(crate) fn prepared(&self) -> &PreparedTake {
        self.prepared
    }
    /// One ordered Input instance, not an SDK device or acquisition-clock ID.
    pub(crate) fn source_id(&self) -> uuid::Uuid {
        self.source_id
    }
}
/// A checked explicit presentation prefix, not a recording Completion/report
/// and never convertible here into a durable Complete marker.
pub(in crate::ios_screen) struct Prefix {
    pub prepared: PreparedTake,
    pub frames: u64,
    pub end_us: u64,
}
#[cfg(test)]
mod tests;
