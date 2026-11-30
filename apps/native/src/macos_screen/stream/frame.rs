//! Owned BGRA8 copies; the SDK sample and borrowed pixels never escape.
use super::{Error, Result, Stamp, clock, loss};
use std::{
    cmp::Ordering,
    collections::VecDeque,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering as Order},
    },
};
const SLOTS: usize = 3;
const MAX_ORIGINAL_SLOTS: usize = 12;
const MAX_OWNED_BYTES: usize = 3 * 3840 * 2160 * 4;
const MAX_WIDTH: usize = 3840;
const MAX_HEIGHT: usize = 2160;
const MAX_NATIVE_STRIDE: usize = 16 * 1024;
// A borrowed SDK buffer may pad each 4K row to16KiB. Owned copies remain
// tightly packed and the same three-slot pool bounds them to99,532,800 bytes.
pub(super) const MAX_NATIVE_BYTES: usize = MAX_NATIVE_STRIDE * MAX_HEIGHT;
pub(super) const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
pub(super) fn complete(status: i64) -> Result<bool> {
    match status {
        0 => Ok(true),
        1..=5 => Ok(false),
        _ => Err(Error::Format),
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Time {
    pub value: i64,
    pub scale: i32,
    pub flags: u32,
    pub epoch: i64,
}
impl Time {
    pub(super) fn valid(self) -> bool {
        self.flags == 1 && self.epoch == 0 && self.value >= 0 && self.scale > 0
    }
    fn compare(self, other: Self) -> Result<Ordering> {
        if !self.valid() || !other.valid() {
            return Err(Error::Time);
        }
        Ok((i128::from(self.value) * i128::from(other.scale))
            .cmp(&(i128::from(other.value) * i128::from(self.scale))))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub width: usize,
    pub height: usize,
    pub fps: u32,
    pub cursor: bool,
}
impl Plan {
    pub(crate) fn validate(self) -> Result<Self> {
        if !(2..=MAX_WIDTH).contains(&self.width)
            || !(2..=MAX_HEIGHT).contains(&self.height)
            || !self.width.is_multiple_of(2)
            || !self.height.is_multiple_of(2)
            || !(1..=60).contains(&self.fps)
        {
            return Err(Error::Format);
        }
        Ok(self)
    }
    pub(super) fn bytes(self) -> usize {
        self.width * self.height * 4
    }
    // Keep the existing UHD byte ceiling. Smaller original profiles can absorb
    // a short consumer scheduling delay without losing accepted pictures.
    pub(super) fn original_slots(self) -> usize {
        (MAX_OWNED_BYTES / self.bytes()).min(MAX_ORIGINAL_SLOTS)
    }
    pub(super) fn period(self) -> Time {
        Time {
            value: 1,
            scale: self.fps as i32,
            flags: 1,
            epoch: 0,
        }
    }
    pub(super) fn extent(self, size: usize, stride: usize) -> Result<usize> {
        let row = self.width.checked_mul(4).ok_or(Error::Format)?;
        if size > MAX_NATIVE_BYTES || stride < row || stride > MAX_NATIVE_STRIDE {
            return Err(Error::Format);
        }
        let extent = stride
            .checked_mul(self.height - 1)
            .and_then(|n| n.checked_add(row))
            .ok_or(Error::Format)?;
        if extent > size {
            return Err(Error::Format);
        }
        Ok(extent)
    }
    pub(super) fn copy(self, source: &[u8], stride: usize, out: &mut [u8]) -> Result<()> {
        let extent = self.extent(source.len(), stride)?;
        if source.len() < extent || out.len() != self.bytes() {
            return Err(Error::Format);
        }
        let row = self.width * 4;
        for r in 0..self.height {
            out[r * row..(r + 1) * row].copy_from_slice(&source[r * stride..r * stride + row]);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Color {
    Unknown,
    Srgb,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Meta {
    pub pts: Time,
    pub duration: Time,
    pub display_time: Option<u64>,
    pub color: Color,
}
struct Record {
    bytes: Vec<u8>,
    meta: Meta,
    sequence: u64,
    timing: Option<Stamp>,
}
struct State {
    free: Vec<Vec<u8>>,
    latest: Option<Record>,
    originals: Option<VecDeque<Record>>,
    abandoned: bool,
    closed: bool,
    previous: Option<Time>,
    sequence: u64,
    previous_timing: Option<Stamp>,
}
pub(super) struct Pool {
    plan: Plan,
    origin: Option<std::time::Instant>,
    state: Mutex<State>,
    accepting: AtomicBool,
    dropped: AtomicU64,
    ordered: AtomicBool,
    lost: AtomicBool,
    first_loss: loss::First,
    original_not_before_us: AtomicU64,
    complete_seen: AtomicBool,
    #[cfg(test)]
    synthetic_callback: Mutex<()>,
}
impl Pool {
    pub(super) fn new(plan: Plan) -> Arc<Self> {
        Self::with_origin(plan, None)
    }
    pub(super) fn with_origin(plan: Plan, origin: Option<std::time::Instant>) -> Arc<Self> {
        assert!(plan.validate().is_ok());
        Arc::new(Self {
            plan,
            origin,
            state: Mutex::new(State {
                free: (0..SLOTS).map(|_| vec![0; plan.bytes()]).collect(),
                latest: None,
                originals: None,
                abandoned: false,
                closed: false,
                previous: None,
                sequence: 0,
                previous_timing: None,
            }),
            accepting: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
            ordered: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            first_loss: loss::First::default(),
            original_not_before_us: AtomicU64::new(0),
            complete_seen: AtomicBool::new(false),
            #[cfg(test)]
            synthetic_callback: Mutex::new(()),
        })
    }
    pub(super) fn plan(&self) -> Plan {
        self.plan
    }
    pub(super) fn origin(&self) -> Option<std::time::Instant> {
        self.origin
    }
    // Called under Life's admission lock, before any SDK start. Irreversible:
    // an original reader cannot turn an already lossy live stream into proof.
    pub(super) fn arm_originals(&self) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| Error::State)?;
        if state.closed
            || state.abandoned
            || state.sequence != 0
            || state.latest.is_some()
            || state.free.len() != SLOTS
            || self.accepting.load(Order::Acquire)
            || self.dropped() != 0
            || self.ordered.load(Order::Acquire)
        {
            return Err(Error::State);
        }
        let slots = self.plan.original_slots();
        let mut extra = Vec::new();
        for _ in SLOTS..slots {
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(self.plan.bytes())
                .map_err(|_| Error::Limit)?;
            bytes.resize(self.plan.bytes(), 0);
            extra.push(bytes);
        }
        let mut queue = VecDeque::new();
        queue.try_reserve_exact(slots).map_err(|_| Error::Limit)?;
        state.free.extend(extra);
        state.originals = Some(queue);
        self.ordered.store(true, Order::Release);
        Ok(())
    }
    pub(super) fn original_start_at(&self, at_us: u64) -> Result<()> {
        let state = self.state.lock().map_err(|_| Error::State)?;
        if !self.ordered()
            || state.closed
            || state.sequence != 0
            || self.accepting.load(Order::Acquire)
        {
            return Err(Error::State);
        }
        self.original_not_before_us.store(at_us, Order::Release);
        Ok(())
    }
    pub(super) fn loss(&self) -> Option<Error> {
        self.lost.load(Order::Acquire).then_some(Error::Loss)
    }
    pub(super) fn loss_reason(&self) -> Option<loss::Reason> {
        self.first_loss.get()
    }
    pub(super) fn note_loss(&self, reason: loss::Reason) {
        self.first_loss.note(reason);
    }
    pub(super) fn ordered(&self) -> bool {
        self.ordered.load(Order::Acquire)
    }
    // Positive fake-SDK cases choose an uncontended callback schedule. Direct
    // ingress pressure tests do not take this gate, so the real try_lock/loss
    // contract below remains exercised. No gate exists in a normal build.
    #[cfg(test)]
    pub(super) fn synthetic_callback(&self) -> std::sync::MutexGuard<'_, ()> {
        self.synthetic_callback
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
    #[cfg(test)]
    pub(in crate::macos_screen) fn synthetic_originals_taken(&self) -> bool {
        // An acquisition acknowledgement only. It does not assert successful
        // conversion, observer return, encoding, SDK retirement or worker join.
        self.state
            .lock()
            .unwrap()
            .originals
            .as_ref()
            .is_some_and(VecDeque::is_empty)
    }
    // Called only through an admitted Flight. Notices consume no pixel slot,
    // ordinal, timestamp or presentation interval and never revive admission.
    pub(super) fn frame_status(&self, raw: i64) -> Result<bool> {
        use super::status::Status;
        let status = Status::decode(raw)?;
        if !self.ordered() {
            let picture = status == Status::Complete;
            if !picture {
                self.skip();
            }
            return Ok(picture);
        }
        if let Some(error) = self.loss() {
            return Err(error);
        }
        match status {
            Status::Complete => {
                self.complete_seen.store(true, Order::Release);
                Ok(true)
            }
            Status::Idle => Ok(false),
            Status::Started if !self.complete_seen.load(Order::Acquire) => Ok(false),
            // A new start after a Complete notice may hide a discontinuity.
            // Blank/suspend/unsolicited stop need an explicit partial result.
            _ => Err(Error::Interrupted),
        }
    }
    fn skipped(&self, reason: loss::Reason) -> Result<bool> {
        self.skip_for(reason);
        self.loss().map_or(Ok(false), Err)
    }
    pub(super) fn accept(&self, yes: bool) {
        self.accepting.store(yes, Order::Release);
    }
    pub(super) fn dropped(&self) -> u64 {
        self.dropped.load(Order::Acquire)
    }
    pub(super) fn skip(&self) {
        self.skip_for(loss::Reason::CallbackSkipped);
    }
    pub(super) fn skip_for(&self, reason: loss::Reason) {
        if self.ordered.load(Order::Acquire) {
            self.note_loss(reason);
            self.lost.store(true, Order::Release);
            self.accept(false);
        }
        let mut n = self.dropped.load(Order::Acquire);
        while n < u64::MAX {
            match self
                .dropped
                .compare_exchange_weak(n, n + 1, Order::AcqRel, Order::Acquire)
            {
                Ok(_) => return,
                Err(now) => n = now,
            }
        }
    }
    #[cfg(test)]
    pub(super) fn fill(
        self: &Arc<Self>,
        meta: Meta,
        copy: impl FnOnce(&mut [u8]) -> Result<()>,
    ) -> Result<bool> {
        self.fill_record(meta, None, copy)
    }
    pub(super) fn fill_timed(
        self: &Arc<Self>,
        meta: Meta,
        timing: Stamp,
        copy: impl FnOnce(&mut [u8]) -> Result<()>,
    ) -> Result<bool> {
        if let Some(error) = self.loss() {
            return Err(error);
        }
        if timing.source() != meta.pts {
            return Err(Error::Time);
        }
        if self.ordered() {
            let (low, high) = timing.local_bounds_ns();
            let at_us = (low + (high - low) / 2) / 1000;
            if at_us < self.original_not_before_us.load(Order::Acquire) {
                // Authorized SDK warmup is not an original acquisition. Do not
                // copy pixels, consume a slot/ordinal or rewrite source time.
                return Ok(false);
            }
        }
        self.fill_record(meta, Some(timing), copy)
    }
    fn fill_record(
        self: &Arc<Self>,
        meta: Meta,
        timing: Option<Stamp>,
        copy: impl FnOnce(&mut [u8]) -> Result<()>,
    ) -> Result<bool> {
        if let Some(error) = self.loss() {
            return Err(error);
        }
        if !self.accepting.load(Order::Acquire) {
            return Ok(false);
        }
        if !meta.pts.valid() {
            return Err(Error::Time);
        }
        if self.ordered() {
            self.complete_seen.store(true, Order::Release);
        }
        let buffer = {
            let Ok(mut state) = self.state.try_lock() else {
                #[cfg(test)]
                eprintln!(
                    "pool admission: mutex busy; ordered={}, dropped={}, pts={:?}",
                    self.ordered(),
                    self.dropped(),
                    meta.pts
                );
                return self.skipped(loss::Reason::MutexBusy);
            };
            if state.closed {
                return Ok(false);
            }
            let Some(buffer) = state.free.pop() else {
                #[cfg(test)]
                eprintln!(
                    "pool admission: no slot; ordered={}, queued={:?}, sequence={}, dropped={}, pts={:?}",
                    self.ordered(),
                    state.originals.as_ref().map(VecDeque::len),
                    state.sequence,
                    self.dropped(),
                    meta.pts
                );
                return self.skipped(loss::Reason::Capacity);
            };
            buffer
        };
        let mut writer = Writer {
            pool: self.clone(),
            buffer: Some(buffer),
        };
        copy(writer.buffer.as_mut().unwrap())?;
        let mut state = self.state.lock().map_err(|_| Error::State)?;
        if state.abandoned {
            self.note_loss(loss::Reason::AbandonedCopy);
            return Err(Error::Loss);
        }
        // A copy admitted before stop remains part of the ordered prefix.
        // The existing SDK fence precedes close; no new SDK owner is added.
        if state.closed {
            return if state.originals.is_some() {
                self.skipped(loss::Reason::ClosedCopy)
            } else {
                Ok(false)
            };
        }
        if !self.accepting.load(Order::Acquire) && state.originals.is_none() {
            return Ok(false);
        }
        if let Some(previous) = state.previous {
            if meta.pts.compare(previous)? != Ordering::Greater {
                return Err(Error::Time);
            }
        }
        if let Some(previous) = state.previous_timing {
            if !timing.is_some_and(|current| clock::follows(current, previous)) {
                return Err(Error::Time);
            }
        }
        let sequence = state.sequence.checked_add(1).ok_or(Error::Limit)?;
        state.sequence = sequence;
        state.previous = Some(meta.pts);
        state.previous_timing = timing;
        let record = Record {
            bytes: writer.buffer.take().unwrap(),
            meta,
            sequence,
            timing,
        };
        if let Some(queue) = &mut state.originals {
            queue.push_back(record);
        } else {
            if let Some(old) = state.latest.replace(record) {
                state.free.push(old.bytes);
                self.skip();
            }
        }
        Ok(true)
    }
    pub(super) fn take(self: &Arc<Self>) -> Option<Frame> {
        #[cfg(test)]
        let _callback = self.synthetic_callback();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.originals.is_some() {
            return None;
        }
        state.latest.take().map(|record| Frame {
            pool: self.clone(),
            record: Some(record),
        })
    }
    pub(super) fn take_original(self: &Arc<Self>) -> Result<Option<Frame>> {
        #[cfg(test)]
        let _callback = self.synthetic_callback();
        let mut state = self.state.lock().map_err(|_| Error::State)?;
        let queue = state.originals.as_mut().ok_or(Error::State)?;
        Ok(queue.pop_front().map(|record| Frame {
            pool: self.clone(),
            record: Some(record),
        }))
    }
    pub(super) fn abandon_originals(&self) {
        self.accept(false);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.abandoned = true;
        if let Some(queue) = &mut state.originals {
            queue.clear();
        }
    }
    pub(super) fn close(&self) {
        self.accept(false);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        state.latest.take();
        state.free.clear();
    }
}
struct Writer {
    pool: Arc<Pool>,
    buffer: Option<Vec<u8>>,
}
impl Drop for Writer {
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take() {
            let mut state = self.pool.state.lock().unwrap_or_else(|e| e.into_inner());
            if !state.closed {
                state.free.push(buffer);
            }
        }
    }
}
pub(crate) struct Frame {
    pool: Arc<Pool>,
    record: Option<Record>,
}
impl Frame {
    pub(super) fn origin(&self) -> Option<std::time::Instant> {
        self.pool.origin
    }
    pub(super) fn source(&self) -> Weak<Pool> {
        Arc::downgrade(&self.pool)
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.record.as_ref().unwrap().bytes
    }
    pub(crate) fn meta(&self) -> Meta {
        self.record.as_ref().unwrap().meta
    }
    pub(crate) fn timing(&self) -> Option<Stamp> {
        self.record.as_ref().unwrap().timing
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.record.as_ref().unwrap().sequence
    }
    pub(crate) fn plan(&self) -> Plan {
        self.pool.plan
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        let record = self.record.take().unwrap();
        #[cfg(test)]
        let _callback = self.pool.synthetic_callback();
        let mut state = self.pool.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.closed {
            state.free.push(record.bytes);
        }
    }
}

#[cfg(test)]
#[path = "original/tests.rs"]
mod original_tests;
