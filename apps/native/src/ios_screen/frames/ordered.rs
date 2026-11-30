//! Ordered, bounded owned copies for a future original recorder. This port has
//! no SDK owner, capture activation, clock qualification or recording route.
//! Stop drains the admitted prefix, including an in-flight copy. Interruption
//! discards that unfinished copy, preserves the completed prefix and fails.
//! Completion below concerns this port only, never SDK/worker retirement.
use super::{
    Color, Error, Meta, Plan, Record, Result, SLOTS, Time,
    bgra::{self, Storage},
    compare, pixels, relative, valid,
};
use crate::video_source::macos::Stamp;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, TryLockError, Weak,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
};

const ACCEPTING: u8 = 0;
const DRAINING: u8 = 1;
const LOST: u8 = 2;
const ABORTED: u8 = 3;
struct State {
    free: Vec<Vec<u8>>,
    ready: VecDeque<Record>,
    writing: bool,
    borrowed: usize,
    first: Option<Time>,
    previous: Option<Meta>,
    previous_clock: Option<Stamp>,
    sequence: u64,
    fault: Option<Error>,
}
pub(crate) struct Port {
    plan: Plan,
    requires_clock: bool,
    storage: Storage,
    take: Option<localtake_native_core::PreparedTake>,
    room_closing: Option<Arc<AtomicBool>>,
    mode: AtomicU8,
    bound: AtomicBool,
    video_admission: AtomicBool,
    reader: OnceLock<SyncSender<()>>,
    state: Mutex<State>,
}
/// Allocation identity only. A weak token retains neither queued pixels nor
/// the SDK owner, and cannot mistake matching metadata for the same source.
pub(in crate::ios_screen) struct Source(Weak<Port>);
impl Source {
    pub(in crate::ios_screen) fn contains(&self, frame: &Frame) -> bool {
        self.0.ptr_eq(&Arc::downgrade(&frame.pool))
    }
}
impl Port {
    pub(in crate::ios_screen) fn plan(&self) -> Plan {
        self.plan
    }
    pub(in crate::ios_screen) fn is_bound(&self) -> bool {
        self.bound.load(Ordering::Acquire)
    }
    pub(in crate::ios_screen) fn bound_to(
        &self,
        other: &localtake_native_core::PreparedTake,
    ) -> bool {
        self.take.as_ref().is_some_and(|take| {
            take.token() == other.token()
                && take.origin() == other.origin()
                && take.room_id() == other.room_id()
                && take.participant_id() == other.participant_id()
                && take.recording_id() == other.recording_id()
                && take.clock().id == other.clock().id
        })
    }
    pub(in crate::ios_screen) fn source(self: &Arc<Self>) -> Source {
        Source(Arc::downgrade(self))
    }
    pub(crate) fn new(plan: Plan) -> Result<Arc<Self>> {
        Self::allocate(plan, false, Storage::Nv12, None)
    }
    /// SDK-clock stamps and pixels share the same bounded record. This does
    /// not bind the clock's origin to a room/take or qualify an original.
    pub(in crate::ios_screen) fn timed(plan: Plan) -> Result<Arc<Self>> {
        Self::allocate(plan, true, Storage::Nv12, None)
    }
    pub(in crate::ios_screen) fn timed_bgra(plan: Plan) -> Result<Arc<Self>> {
        Self::allocate(plan, true, Storage::BgraSrgb, None)
    }
    /// Fixed original context. No SDK call, source readiness, origin replacement
    /// or acquisition qualification follows from allocating this port.
    pub(in crate::ios_screen) fn for_take(
        plan: Plan,
        storage: Storage,
        scope: &crate::ios_screen::original::scope::Scope,
        prepared: &localtake_native_core::PreparedTake,
    ) -> Result<Arc<Self>> {
        scope.capture_consent(prepared)?;
        Self::allocate(
            plan,
            true,
            storage,
            Some((prepared.clone(), scope.closing_flag())),
        )
    }
    pub(in crate::ios_screen) fn room_is_closing(&self) -> bool {
        self.room_closing
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }
    pub(in crate::ios_screen) fn storage(&self) -> Storage {
        self.storage
    }
    fn allocate(
        plan: Plan,
        requires_clock: bool,
        storage: Storage,
        binding: Option<(localtake_native_core::PreparedTake, Arc<AtomicBool>)>,
    ) -> Result<Arc<Self>> {
        let plan = plan.validate()?;
        let (take, room_closing) = match binding {
            Some((take, closing)) => (Some(take), Some(closing)),
            None => (None, None),
        };
        let bytes = storage.bytes(plan)?;
        let mut free = Vec::with_capacity(SLOTS);
        let mut ready = VecDeque::new();
        ready.try_reserve_exact(SLOTS).map_err(|_| Error::Format)?;
        for _ in 0..SLOTS {
            let mut buffer = Vec::new();
            buffer.try_reserve_exact(bytes).map_err(|_| Error::Format)?;
            buffer.resize(bytes, 0);
            free.push(buffer);
        }
        Ok(Arc::new(Self {
            plan,
            requires_clock,
            storage,
            take,
            room_closing,
            mode: AtomicU8::new(ACCEPTING),
            bound: AtomicBool::new(false),
            video_admission: AtomicBool::new(false),
            reader: OnceLock::new(),
            state: Mutex::new(State {
                free,
                ready,
                writing: false,
                borrowed: 0,
                first: None,
                previous: None,
                previous_clock: None,
                sequence: 0,
                fault: None,
            }),
        }))
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => {
                let mut state = poisoned.into_inner();
                self.fail(&mut state, Error::State);
                state
            }
        }
    }
    fn fail(&self, state: &mut State, error: Error) {
        let error = if self.mode.load(Ordering::Acquire) == LOST {
            Error::Loss
        } else {
            error
        };
        state.fault.get_or_insert(error);
        self.mode.store(ABORTED, Ordering::Release);
    }
    /// Atomic loss reporting must work even when the queue mutex is contended.
    /// The single transition also prevents observing a successful drain in the
    /// gap between closing admission and publishing its loss reason.
    fn loss(&self) -> Result<bool> {
        let result =
            match self
                .mode
                .compare_exchange(ACCEPTING, LOST, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) | Err(LOST) => Err(Error::Loss),
                Err(_) => Ok(false),
            };
        self.notify_reader();
        result
    }
    fn error(&self, state: &State) -> Option<Error> {
        state
            .fault
            .or_else(|| (self.mode.load(Ordering::Acquire) == LOST).then_some(Error::Loss))
    }
    pub(crate) fn failure(&self) -> Option<Error> {
        self.error(&self.lock())
    }
    pub(crate) fn stop(&self) {
        let _ =
            self.mode
                .compare_exchange(ACCEPTING, DRAINING, Ordering::AcqRel, Ordering::Acquire);
        self.notify_reader();
    }
    pub(crate) fn interrupt(&self) {
        self.fail(&mut self.lock(), Error::Interrupted);
        self.notify_reader();
    }
    /// One consumer, one pending wake token. Publication never waits for it;
    /// frames stay exclusively in the three-buffer port, not in this channel.
    pub(in crate::ios_screen) fn attach_reader(&self) -> Result<Receiver<()>> {
        let (send, receive) = mpsc::sync_channel(1);
        self.reader.set(send).map_err(|_| Error::Busy)?;
        Ok(receive)
    }
    fn notify_reader(&self) {
        if let Some(reader) = self.reader.get() {
            let _ = reader.try_send(());
        }
    }
    /// The SDK owner changes this under its Life mutex. Callback admission may
    /// close while port reservation remains open for an earlier admitted copy.
    pub(in crate::ios_screen) fn set_video_admission(&self, enabled: bool) {
        self.video_admission.store(enabled, Ordering::Release);
    }
    pub(in crate::ios_screen) fn video_admission(&self) -> bool {
        self.video_admission.load(Ordering::Acquire)
    }
    pub(in crate::ios_screen) fn accepting(&self) -> bool {
        self.mode.load(Ordering::Acquire) == ACCEPTING
    }
    /// SDK admission can report loss while normal stop is draining too. Never
    /// clear a prior abort or wait for the queue mutex on this loss path.
    pub(in crate::ios_screen) fn reported_loss(&self) {
        self.mode.fetch_max(LOST, Ordering::AcqRel);
        self.notify_reader();
    }
    pub(in crate::ios_screen) fn abort(&self, error: Error) {
        self.fail(&mut self.lock(), error);
        self.notify_reader();
    }
    pub(in crate::ios_screen) fn bind_once(&self) -> Result<()> {
        if self.bound.load(Ordering::Acquire) {
            return Err(Error::Busy);
        }
        let state = self.lock();
        if !self.accepting()
            || state.writing
            || state.borrowed != 0
            || !state.ready.is_empty()
            || state.sequence != 0
            || state.free.len() != SLOTS
        {
            return Err(Error::State);
        }
        self.bound
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| Error::Busy)
    }
    pub(in crate::ios_screen) fn submit<P: pixels::Pixel>(
        self: &Arc<Self>,
        meta: Meta,
        pixel: &P,
    ) -> Result<bool> {
        self.submit_checked(meta, pixel, || Ok(()))
    }
    /// Validation runs after SDK unlock and before publication, outside queue
    /// locks. An admitted original copy must recheck its consent generation.
    pub(in crate::ios_screen) fn submit_checked<P: pixels::Pixel>(
        self: &Arc<Self>,
        meta: Meta,
        pixel: &P,
        validate: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        self.copy_checked(
            meta,
            None,
            Storage::Nv12,
            |out| pixels::copy(pixel, self.plan, out).map(|color| (color, pixel.chroma())),
            validate,
        )
    }
    pub(in crate::ios_screen) fn submit_timed<P: pixels::Pixel>(
        self: &Arc<Self>,
        meta: Meta,
        pixel: &P,
        clock: Stamp,
        validate: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        self.copy_checked(
            meta,
            Some(clock),
            Storage::Nv12,
            |out| pixels::copy(pixel, self.plan, out).map(|color| (color, pixel.chroma())),
            validate,
        )
    }
    pub(in crate::ios_screen) fn submit_timed_bgra<P: bgra::Pixel>(
        self: &Arc<Self>,
        meta: Meta,
        pixel: &P,
        clock: Stamp,
        validate: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        self.copy_checked(
            meta,
            Some(clock),
            Storage::BgraSrgb,
            |out| {
                bgra::copy(pixel, self.plan, out)?;
                // Raw RGB has no YUV matrix/range or chroma siting. The explicit
                // storage tag carries the independently checked sRGB contract.
                Ok((Color::Unknown, super::Chroma::Unknown))
            },
            validate,
        )
    }
    fn copy_checked(
        self: &Arc<Self>,
        meta: Meta,
        clock: Option<Stamp>,
        storage: Storage,
        copy: impl FnOnce(&mut [u8]) -> Result<(Color, super::Chroma)>,
        validate: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        if self.mode.load(Ordering::Acquire) != ACCEPTING {
            return Ok(false);
        }
        let (buffer, relative_ns, sequence) = {
            let mut state = match self.state.try_lock() {
                Ok(state) => state,
                Err(TryLockError::WouldBlock) => return self.loss(),
                Err(TryLockError::Poisoned(poisoned)) => {
                    self.fail(&mut poisoned.into_inner(), Error::State);
                    return Err(Error::State);
                }
            };
            if self.mode.load(Ordering::Acquire) != ACCEPTING {
                return Ok(false);
            }
            if state.writing {
                return self.loss();
            }
            let checked = (|| {
                if storage != self.storage {
                    return Err(Error::Format);
                }
                if self.requires_clock != clock.is_some() {
                    return Err(Error::Time);
                }
                if let Some(clock) = clock {
                    if self
                        .take
                        .as_ref()
                        .is_some_and(|take| clock.origin() != take.origin())
                    {
                        return Err(Error::Time);
                    }
                    let (low, high) = clock.local_bounds_ns();
                    if clock.source() != meta.pts
                        || low > high
                        || state.previous_clock.is_some_and(|previous| {
                            let (prev_low, prev_high) = previous.local_bounds_ns();
                            low <= prev_low || high <= prev_high
                        })
                    {
                        return Err(Error::Time);
                    }
                    if !matches!(meta.orientation, super::Orientation::Exif(1..=8)) {
                        return Err(Error::Format);
                    }
                }
                if !valid(meta.pts) || (meta.duration.flags != 0 && !valid(meta.duration)) {
                    return Err(Error::Time);
                }
                if let Some(previous) = state.previous
                    && (compare(meta.pts, previous.pts)? != std::cmp::Ordering::Greater
                        || meta.received < previous.received)
                {
                    return Err(Error::Time);
                }
                Ok((
                    relative(meta.pts, state.first.unwrap_or(meta.pts))?,
                    state.sequence.checked_add(1).ok_or(Error::State)?,
                ))
            })();
            let (relative_ns, sequence) = match checked {
                Ok(value) => value,
                Err(error) => {
                    self.fail(&mut state, error);
                    return Err(error);
                }
            };
            let Some(buffer) = state.free.pop() else {
                return self.loss();
            };
            state.writing = true;
            (buffer, relative_ns, sequence)
        };
        let mut write = Write {
            pool: self.clone(),
            buffer: Some(buffer),
            completed: false,
        };
        let copied = copy(write.buffer.as_mut().unwrap()).and_then(|copied| {
            validate()?;
            if self.requires_clock
                && self.storage == Storage::Nv12
                && (copied.0 == Color::Unknown || copied.1 == super::Chroma::Unknown)
            {
                return Err(Error::Format);
            }
            Ok(copied)
        });
        let mut state = self.lock();
        write.completed = true;
        let (color, chroma) = match copied {
            Ok(value) => value,
            Err(error) => {
                self.fail(&mut state, error);
                return Err(error);
            }
        };
        if self.mode.load(Ordering::Acquire) == ABORTED {
            return Err(self.error(&state).unwrap_or(Error::State));
        }
        // No cadence filter, overwrite, duplicate suppression or queue growth.
        // DRAINING/LOST still admit this already reserved copy into the prefix.
        state.ready.push_back(Record {
            bytes: write.buffer.take().unwrap(),
            meta,
            color,
            chroma,
            relative_ns,
            sequence,
            clock,
        });
        state.first.get_or_insert(meta.pts);
        state.previous = Some(meta);
        state.previous_clock = clock;
        state.sequence = sequence;
        Ok(true)
    }
    /// Completed copies remain readable after stop/failure. Consumers must
    /// observe failure and completion before declaring an original complete.
    pub(crate) fn take(self: &Arc<Self>) -> Option<Frame> {
        let mut state = self.lock();
        let record = state.ready.pop_front()?;
        state.borrowed += 1;
        Some(Frame {
            record: Some(record),
            pool: self.clone(),
        })
    }
    pub(crate) fn completion(&self) -> Result<bool> {
        let state = self.lock();
        if self.mode.load(Ordering::Acquire) == ACCEPTING
            || state.writing
            || !state.ready.is_empty()
            || state.borrowed != 0
        {
            return Ok(false);
        }
        self.error(&state).map_or(Ok(true), Err)
    }
}
struct Write {
    pool: Arc<Port>,
    buffer: Option<Vec<u8>>,
    completed: bool,
}
impl Drop for Write {
    fn drop(&mut self) {
        let mut state = self.pool.lock();
        if !self.completed {
            self.pool.fail(&mut state, Error::State);
        }
        state.writing = false;
        if let Some(buffer) = self.buffer.take() {
            state.free.push(buffer);
        }
        drop(state);
        self.pool.notify_reader();
    }
}
pub(crate) struct Frame {
    record: Option<Record>,
    pool: Arc<Port>,
}
impl Frame {
    pub(in crate::ios_screen) fn bound_take(&self) -> Option<&localtake_native_core::PreparedTake> {
        self.pool.take.as_ref()
    }
    pub(crate) fn storage(&self) -> Storage {
        self.pool.storage
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.record.as_ref().unwrap().bytes
    }
    pub(crate) fn plan(&self) -> Plan {
        self.pool.plan
    }
    pub(crate) fn meta(&self) -> Meta {
        self.record.as_ref().unwrap().meta
    }
    pub(crate) fn color(&self) -> Color {
        self.record.as_ref().unwrap().color
    }
    pub(crate) fn chroma(&self) -> super::Chroma {
        self.record.as_ref().unwrap().chroma
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.record.as_ref().unwrap().sequence
    }
    pub(crate) fn relative_pts_ns(&self) -> (u64, u64) {
        self.record.as_ref().unwrap().relative_ns
    }
    pub(in crate::ios_screen) fn sdk_clock(&self) -> Option<Stamp> {
        self.record.as_ref().unwrap().clock
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(record) = self.record.take() {
            let mut state = self.pool.lock();
            state.borrowed -= 1;
            state.free.push(record.bytes);
            drop(state);
            self.pool.notify_reader();
        }
    }
}
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timed_tests;
