//! Three packed NV12 allocations, one latest frame, no SDK sample retention.
//! Native PTS and callback arrival stay distinct. Relative PTS is not room time.
use super::{Error, Phase, Result, Shared};
use crate::video_source::Color;
use crate::video_source::color_tags as color;
pub(crate) use crate::video_source::macos::Time;
use std::{
    sync::{Arc, Mutex, TryLockError, Weak},
    time::{Duration, Instant},
};
pub(crate) mod bgra;
pub(crate) mod ordered;
pub(super) mod pixels;
#[derive(Clone, Copy)]
pub(super) enum Key {
    Primaries,
    Transfer,
    Matrix,
}
#[derive(Clone, Copy)]
pub(super) enum Tag {
    Unknown,
    Bt709,
    Bt601,
    Srgb,
}
pub(super) const VIDEO: u32 = u32::from_be_bytes(*b"420v");
pub(super) const FULL: u32 = u32::from_be_bytes(*b"420f");
const SLOTS: usize = 3;
const NS: i128 = 1_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub width: usize,
    pub height: usize,
}
impl Plan {
    pub(crate) fn validate(self) -> Result<Self> {
        if self.width < 2
            || self.height < 2
            || !self.width.is_multiple_of(2)
            || !self.height.is_multiple_of(2)
            || self.width.max(self.height) > 3840
            || self.width.min(self.height) > 2160
        {
            return Err(Error::Format);
        }
        self.bytes()?;
        Ok(self)
    }
    pub(super) fn bytes(self) -> Result<usize> {
        self.width
            .checked_mul(self.height)
            .and_then(|n| n.checked_mul(3))
            .map(|n| n / 2)
            .ok_or(Error::Format)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Orientation {
    Unknown,
    Exif(u8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chroma {
    Unknown,
    Center,
}
impl Orientation {
    pub(super) fn from_tag(value: Option<i64>) -> Self {
        match value {
            Some(1..=8) => Self::Exif(value.unwrap() as u8),
            _ => Self::Unknown,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Meta {
    pub pts: Time,
    pub duration: Time,
    pub received: Instant,
    pub orientation: Orientation,
}
fn valid(time: Time) -> bool {
    time.flags == 1 && time.epoch == 0 && time.value >= 0 && time.scale > 0
}
fn compare(a: Time, b: Time) -> Result<std::cmp::Ordering> {
    if !valid(a) || !valid(b) {
        return Err(Error::Time);
    }
    Ok((i128::from(a.value) * i128::from(b.scale))
        .cmp(&(i128::from(b.value) * i128::from(a.scale))))
}
/// Outward rounded duration from the first accepted PTS, without float/arrival
/// anchoring. There is deliberately no host/room timestamp conversion here.
fn relative(pts: Time, first: Time) -> Result<(u64, u64)> {
    if compare(pts, first)? == std::cmp::Ordering::Less {
        return Err(Error::Time);
    }
    let n = (i128::from(pts.value) * i128::from(first.scale)
        - i128::from(first.value) * i128::from(pts.scale))
    .checked_mul(NS)
    .ok_or(Error::Time)?;
    let d = i128::from(pts.scale) * i128::from(first.scale);
    let low = n / d;
    let high = low + i128::from(n % d != 0);
    if high > 366 * 24 * 60 * 60 * NS {
        return Err(Error::Time);
    }
    Ok((
        u64::try_from(low).map_err(|_| Error::Time)?,
        u64::try_from(high).map_err(|_| Error::Time)?,
    ))
}
pub(super) fn classify(format: u32, mut attachment: impl FnMut(Key) -> Tag) -> Color {
    if !matches!(format, VIDEO | FULL) {
        return Color::Unknown;
    }
    let color = color::read(color::NV12_VIDEO, |key| {
        let key = match key {
            color::Key::Primaries => Key::Primaries,
            color::Key::Transfer => Key::Transfer,
            color::Key::Matrix => Key::Matrix,
        };
        match attachment(key) {
            Tag::Unknown => color::Tag::Unknown,
            Tag::Bt709 => color::Tag::Bt709,
            Tag::Bt601 => color::Tag::Bt601,
            Tag::Srgb => color::Tag::Srgb,
        }
    });
    match (format, color) {
        (FULL, Color::Bt709Limited(transfer)) => Color::Bt709Full(transfer),
        (FULL, Color::Bt601Limited(transfer)) => Color::Bt601Full(transfer),
        _ => color,
    }
}
struct Record {
    bytes: Vec<u8>,
    meta: Meta,
    color: Color,
    chroma: Chroma,
    relative_ns: (u64, u64),
    sequence: u64,
    clock: Option<crate::video_source::macos::Stamp>,
}
struct State {
    free: Vec<Vec<u8>>,
    latest: Option<Record>,
    first: Option<Time>,
    previous: Option<Meta>,
    sequence: u64,
    busy: bool,
    closed: bool,
}
pub(super) struct Pool {
    plan: Plan,
    copy_period: Option<Duration>,
    state: Mutex<State>,
}
impl Pool {
    pub(super) fn new(plan: Plan) -> Result<Arc<Self>> {
        Self::with_cadence(plan, None)
    }
    pub(super) fn live(plan: Plan, fps: u32) -> Result<Arc<Self>> {
        if !(1..=15).contains(&fps) {
            return Err(Error::Format);
        }
        Self::with_cadence(
            plan,
            Some(Duration::from_nanos(
                1_000_000_000u64.div_ceil(u64::from(fps)),
            )),
        )
    }
    fn with_cadence(plan: Plan, copy_period: Option<Duration>) -> Result<Arc<Self>> {
        let plan = plan.validate()?;
        let bytes = plan.bytes()?;
        let mut free = Vec::with_capacity(SLOTS);
        for _ in 0..SLOTS {
            let mut buffer = Vec::new();
            buffer.try_reserve_exact(bytes).map_err(|_| Error::Format)?;
            buffer.resize(bytes, 0);
            free.push(buffer);
        }
        Ok(Arc::new(Self {
            plan,
            copy_period,
            state: Mutex::new(State {
                free,
                latest: None,
                first: None,
                previous: None,
                sequence: 0,
                busy: false,
                closed: false,
            }),
        }))
    }
    pub(super) fn submit<P: pixels::Pixel>(
        self: &Arc<Self>,
        meta: Meta,
        pixel: &P,
        active: impl Fn() -> bool,
    ) -> Result<bool> {
        if !active() {
            return Ok(false);
        }
        if !valid(meta.pts) || (meta.duration.flags != 0 && !valid(meta.duration)) {
            return Err(Error::Time);
        }
        let (buffer, first, sequence) = {
            let mut state = match self.state.try_lock() {
                Ok(state) => state,
                Err(TryLockError::WouldBlock) => return Ok(false),
                Err(TryLockError::Poisoned(_)) => return Err(Error::State),
            };
            if state.closed || state.busy {
                return Ok(false);
            }
            if let Some(previous) = state.previous {
                match compare(meta.pts, previous.pts)? {
                    std::cmp::Ordering::Less => return Err(Error::Time),
                    std::cmp::Ordering::Equal => return Ok(false),
                    _ => {}
                }
                if meta.received < previous.received {
                    return Err(Error::Time);
                }
                if self
                    .copy_period
                    .is_some_and(|period| meta.received.duration_since(previous.received) < period)
                {
                    return Ok(false);
                }
            }
            // Reuse the unpublished latest allocation before taking another
            // one. Held readers can exhaust exactly three allocations.
            let buffer = state
                .latest
                .take()
                .map(|r| r.bytes)
                .or_else(|| state.free.pop());
            let Some(buffer) = buffer else {
                return Ok(false);
            };
            let sequence = state.sequence.checked_add(1).ok_or(Error::State)?;
            state.busy = true;
            (buffer, state.first.unwrap_or(meta.pts), sequence)
        };
        struct Reservation {
            pool: Arc<Pool>,
            buffer: Option<Vec<u8>>,
        }
        impl Drop for Reservation {
            fn drop(&mut self) {
                let mut state = self.pool.state.lock().unwrap_or_else(|e| e.into_inner());
                state.busy = false;
                if !state.closed
                    && let Some(buffer) = self.buffer.take()
                {
                    state.free.push(buffer);
                }
            }
        }
        let mut reservation = Reservation {
            pool: self.clone(),
            buffer: Some(buffer),
        };
        let relative_ns = relative(meta.pts, first)?;
        let color = pixels::copy(pixel, self.plan, reservation.buffer.as_mut().unwrap())?;
        let chroma = pixel.chroma();
        if !active() {
            return Ok(false);
        }
        let mut state = self.state.lock().map_err(|_| Error::State)?;
        if state.closed || !active() {
            return Ok(false);
        }
        state.latest = Some(Record {
            bytes: reservation.buffer.take().unwrap(),
            meta,
            color,
            chroma,
            relative_ns,
            sequence,
            clock: None,
        });
        state.first.get_or_insert(first);
        state.previous = Some(meta);
        state.sequence = sequence;
        Ok(true)
    }
    pub(super) fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        state.latest.take();
        state.free.clear();
    }
}
pub(crate) struct Frames {
    pool: Arc<Pool>,
    shared: Arc<Shared>,
}
#[derive(Clone)]
pub(super) struct Stop {
    pool: Arc<Pool>,
    shared: Arc<Shared>,
}
impl Stop {
    pub(super) fn close(&self) {
        self.pool.close();
        self.shared.close(None);
    }
}
impl Frames {
    pub(super) fn bind(pool: Arc<Pool>, shared: Arc<Shared>) -> Self {
        Self { pool, shared }
    }
    pub(crate) fn latest(&self) -> Result<Option<Frame>> {
        self.shared.check();
        let phase = self.shared.lock().phase();
        match phase {
            Phase::Starting => return Ok(None),
            Phase::Running => {}
            _ => {
                self.pool.close();
                return Err(Error::Interrupted);
            }
        }
        let record = self
            .pool
            .state
            .lock()
            .map_err(|_| Error::State)?
            .latest
            .take();
        let Some(record) = record else {
            return Ok(None);
        };
        let frame = Frame {
            record: Some(record),
            pool: Arc::downgrade(&self.pool),
            shared: self.shared.clone(),
            plan: self.pool.plan,
        };
        if !frame.current() {
            return Err(Error::Interrupted);
        }
        Ok(Some(frame))
    }
    pub(super) fn current(&self) -> bool {
        self.shared.active()
    }
    pub(super) fn close(&self) {
        self.pool.close();
        self.shared.close(None);
    }
    pub(super) fn stopper(&self) -> Stop {
        Stop {
            pool: self.pool.clone(),
            shared: self.shared.clone(),
        }
    }
}
pub(crate) struct Frame {
    record: Option<Record>,
    pool: Weak<Pool>,
    shared: Arc<Shared>,
    plan: Plan,
}
impl Frame {
    pub(crate) fn current(&self) -> bool {
        self.shared.active()
    }
    pub(crate) fn bytes(&self) -> Result<&[u8]> {
        if !self.current() {
            return Err(Error::Interrupted);
        }
        Ok(&self.record.as_ref().unwrap().bytes)
    }
    pub(crate) fn plan(&self) -> Plan {
        self.plan
    }
    pub(crate) fn meta(&self) -> Meta {
        self.record.as_ref().unwrap().meta
    }
    pub(crate) fn color(&self) -> Color {
        self.record.as_ref().unwrap().color
    }
    pub(crate) fn chroma(&self) -> Chroma {
        self.record.as_ref().unwrap().chroma
    }
    pub(super) fn same_source(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.pool, &other.pool) && Arc::ptr_eq(&self.shared, &other.shared)
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.record.as_ref().unwrap().sequence
    }
    pub(crate) fn relative_pts_ns(&self) -> (u64, u64) {
        self.record.as_ref().unwrap().relative_ns
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        if let (Some(pool), Some(record)) = (self.pool.upgrade(), self.record.take()) {
            let mut state = pool.state.lock().unwrap_or_else(|e| e.into_inner());
            if !state.closed {
                state.free.push(record.bytes);
            }
        }
    }
}
#[cfg(test)]
mod tests;
