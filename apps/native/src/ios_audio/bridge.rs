//! Bounded synchronous Source factories backed by asynchronous main-thread
//! session preparation. Only Rust Access crosses the reply; Source creation,
//! cancellation and its real join remain on the existing caller/Source workers.
//! Private until explicit input selection and room shutdown are integrated.
use super::{
    session::{self, Access, Close},
    sources::{self, Sources},
};
use crate::audio_source::{self, Capture, Control, Source, State};
use localtake_native_core::Lifecycle;
use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
use tokio::sync::watch;
#[cfg(target_os = "ios")]
mod native;
#[cfg(target_os = "ios")]
pub(crate) use native::{install, install_duplex, install_playback};
mod output;
#[cfg(test)]
mod tests;

type Result<T> = audio_source::Result<T>;
type Spawned = (Source, watch::Receiver<State>);
type Dispatch = Arc<dyn Fn(Wake) -> std::result::Result<(), ()> + Send + Sync>;
type Run = Arc<dyn Fn(Control, Access) -> Result<()> + Send + Sync>;
const LIMIT: Duration = Duration::from_secs(2);
const WAITING: u8 = 0;
const PROCESSING: u8 = 1;
const ANSWERED: u8 = 2;
const CLAIMED: u8 = 3;
const CANCELLED: u8 = 4;
const SETTLED: u8 = 5;
fn interrupted() -> audio_source::Error {
    audio_source::Error::Session(session::Error::Interrupted)
}
fn error(value: sources::Error) -> audio_source::Error {
    match value {
        sources::Error::Session(e) => audio_source::Error::Session(e),
        sources::Error::Source(e) => e,
    }
}

struct Request {
    id: u64,
    origin: Instant,
    deadline: Instant,
    phase: AtomicU8,
    reply: mpsc::SyncSender<Result<Access>>,
}
impl Request {
    fn cancel(&self, error: audio_source::Error) {
        self.phase.store(CANCELLED, Ordering::Release);
        let _ = self.reply.try_send(Err(error));
    }
}
struct StateWire {
    closed: bool,
    fault: Option<audio_source::Error>,
    next: u64,
    pending: Option<Arc<Request>>,
    active: Option<(u64, Access)>,
    pending_output: Option<Arc<output::Request>>,
    active_output: Option<(u64, session::OutputAccess)>,
}
impl StateWire {
    fn close(&mut self, fault: Option<audio_source::Error>) {
        self.closed = true;
        if self.fault.is_none() {
            self.fault = fault;
        }
        if let Some((_, access)) = &self.active {
            access.retire();
        }
        if let Some(request) = &self.pending {
            request.cancel(self.fault.unwrap_or_else(interrupted));
        }
        if let Some((_, access)) = &self.active_output {
            access.retire();
        }
        if let Some(request) = &self.pending_output {
            request.cancel(self.fault.unwrap_or_else(interrupted));
        }
    }
    fn failure(&self) -> Option<audio_source::Error> {
        self.fault.or_else(|| self.closed.then(interrupted))
    }
}
struct Wire {
    main: ThreadId,
    lifecycle: Lifecycle,
    generation: u64,
    queued: AtomicBool,
    state: Mutex<StateWire>,
}
impl Wire {
    fn state(&self) -> MutexGuard<'_, StateWire> {
        match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => {
                let mut state = poisoned.into_inner();
                state.close(Some(audio_source::Error::Thread));
                state
            }
        }
    }
    fn current(&self) -> bool {
        self.generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
    }
    fn check(&self) -> Result<()> {
        let mut state = self.state();
        if !self.current() {
            state.close(None);
        }
        state.failure().map_or(Ok(()), Err)
    }
    fn fail(&self) {
        self.state().close(Some(audio_source::Error::Thread));
    }
}

/// A queued job contains only shared Rust state, never a native owner, Source
/// or Slint handle. Any Access retained by that state remains volatile Rust data.
pub(crate) struct Wake(Arc<Wire>);
impl Wake {
    pub(crate) fn fail(self) {
        self.0.queued.store(false, Ordering::Release);
        self.0.fail();
    }
    pub(crate) fn deliver<B: session::Backend>(self, owner: &Owner<B>) -> Result<Close> {
        if !Arc::ptr_eq(&self.0, &owner.wire) {
            self.fail();
            return Err(interrupted());
        }
        self.0.queued.store(false, Ordering::Release);
        owner.service()
    }
}

#[derive(Clone)]
pub(crate) struct Client {
    input_id: Arc<str>,
    wire: Arc<Wire>,
    dispatch: Dispatch,
    run: Run,
}
impl Client {
    /// A quiescent input has neither an outstanding admission nor a
    /// reservation held by a Source that has yet to join.
    pub(super) fn input_released(&self) -> bool {
        let state = self.wire.state();
        let pending = state.pending.as_ref().is_some_and(|request| {
            matches!(
                request.phase.load(Ordering::Acquire),
                WAITING | PROCESSING | ANSWERED | CLAIMED
            )
        });
        !pending
            && state
                .active
                .as_ref()
                .is_none_or(|(_, access)| !access.source_pending())
    }
    /// Rust-only lifecycle/cancellation admission; never runs a native job.
    pub(super) fn current(&self) -> bool {
        self.wire.check().is_ok()
    }
    #[cfg(test)]
    pub(crate) fn waiting_roles_for_test(&self) -> (bool, bool) {
        let state = self.wire.state();
        (
            state
                .pending
                .as_ref()
                .is_some_and(|r| r.phase.load(Ordering::Acquire) == WAITING),
            state
                .pending_output
                .as_ref()
                .is_some_and(|r| r.phase.load(Ordering::Acquire) == WAITING),
        )
    }
    pub(super) fn input_id(&self) -> &str {
        &self.input_id
    }
    /// Pure Rust revocation. Safe under the selection mutex: no dispatch,
    /// native callback, Source destruction or join occurs here.
    pub(crate) fn revoke(&self) {
        self.wire.state().close(None);
    }
    fn wake(&self) -> Result<()> {
        if let Some(error) = self.wire.state().fault {
            return Err(error);
        }
        if self.wire.queued.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        // Err means no job was submitted. A panic also closes this scope; it
        // cannot escape a Source join notification and bypass joined publication.
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (self.dispatch)(Wake(self.wire.clone()))
        })) {
            Ok(Ok(())) => Ok(()),
            _ => {
                self.wire.queued.store(false, Ordering::Release);
                self.wire.fail();
                Err(audio_source::Error::Thread)
            }
        }
    }
    fn cancel(&self, request: &Request, error: audio_source::Error) {
        {
            let state = self.wire.state();
            if let Some((id, access)) = &state.active {
                if *id == request.id {
                    access.retire();
                }
            }
            request.cancel(error);
        }
        let _ = self.wake();
    }
    fn prepare(&self, origin: Instant) -> Result<Grant> {
        if thread::current().id() == self.wire.main {
            return Err(audio_source::Error::Session(session::Error::Platform(
                "synchroner Mikrofonauftrag am Hauptthread",
            )));
        }
        if origin > Instant::now() {
            return Err(audio_source::Error::Timestamp);
        }
        self.wire.check()?;
        let (send, receive) = mpsc::sync_channel(1);
        let request = {
            let mut state = self.wire.state();
            if let Some(e) = state.failure() {
                return Err(e);
            }
            if state.pending.is_some() {
                return Err(audio_source::Error::Session(session::Error::Busy));
            }
            state.next = state
                .next
                .checked_add(1)
                .ok_or(audio_source::Error::State)?;
            let request = Arc::new(Request {
                id: state.next,
                origin,
                deadline: Instant::now() + LIMIT,
                phase: AtomicU8::new(WAITING),
                reply: send,
            });
            state.pending = Some(request.clone());
            request
        };
        if let Err(e) = self.wake() {
            self.cancel(&request, e);
            return Err(e);
        }
        let result = (|| loop {
            self.wire.check()?;
            let remaining = request.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(audio_source::Error::Timeout);
            }
            match receive.recv_timeout(remaining.min(Duration::from_millis(10))) {
                Ok(reply) => {
                    let access = reply?;
                    self.wire.check()?;
                    if Instant::now() >= request.deadline {
                        return Err(audio_source::Error::Timeout);
                    }
                    request
                        .phase
                        .compare_exchange(ANSWERED, CLAIMED, Ordering::AcqRel, Ordering::Acquire)
                        .map_err(|_| interrupted())?;
                    access.check()?;
                    return Ok(access);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(audio_source::Error::Thread);
                }
            }
        })();
        match result {
            Ok(access) => Ok(Grant {
                client: self.clone(),
                request,
                access,
                settled: false,
            }),
            Err(e) => {
                self.cancel(&request, e);
                Err(e)
            }
        }
    }
    pub(crate) fn live_factory(&self) -> audio_source::LiveFactory {
        let client = self.clone();
        Arc::new(move |origin| client.prepare(origin)?.spawn(Capture::Live(origin)))
    }
    pub(crate) fn factory(&self) -> audio_source::Factory {
        let client = self.clone();
        Arc::new(move |plan| {
            client
                .prepare(plan.origin())?
                .spawn(Capture::Recording(plan))
        })
    }
}
struct Grant {
    client: Client,
    request: Arc<Request>,
    access: Access,
    settled: bool,
}
impl Grant {
    fn spawn(mut self, capture: Capture) -> Result<Spawned> {
        self.client.wire.check()?;
        if self.request.phase.load(Ordering::Acquire) != CLAIMED {
            return Err(interrupted());
        }
        let run = self.client.run.clone();
        let (mut source, updates) = match capture {
            Capture::Live(origin) => self.access.spawn_live(origin, move |c, a| run(c, a)),
            Capture::Recording(plan) => self.access.spawn_recording(plan, move |c, a| run(c, a)),
        }?;
        let client = self.client.clone();
        source.notify_ios_join(Arc::new(move || {
            let _ = client.wake();
        }))?;
        self.client.wire.check()?;
        self.request
            .phase
            .compare_exchange(CLAIMED, SETTLED, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| interrupted())?;
        self.settled = true;
        // A concurrent room close retires Access before any provider admission.
        // Any Source discarded here is dropped/joined on this caller, never main.
        self.client.wire.check()?;
        self.client.wake()?;
        Ok((source, updates))
    }
}
impl Drop for Grant {
    fn drop(&mut self) {
        if !self.settled {
            self.client.cancel(&self.request, interrupted());
        }
    }
}

pub(crate) struct Owner<B: session::Backend> {
    sources: RefCell<Sources<B>>,
    wire: Arc<Wire>,
    busy: Cell<bool>,
}
struct Busy<'a>(&'a Cell<bool>);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
impl<B: session::Backend> Owner<B> {
    pub(crate) fn new(
        sources: Sources<B>,
        lifecycle: Lifecycle,
        dispatch: Dispatch,
        run: Run,
    ) -> session::Result<(Self, Client)> {
        let input_id = Arc::from(sources.input_id());
        let wire = Arc::new(Wire {
            main: thread::current().id(),
            generation: lifecycle.interruption_count(),
            lifecycle,
            queued: AtomicBool::new(false),
            state: Mutex::new(StateWire {
                closed: false,
                fault: None,
                next: 0,
                pending: None,
                active: None,
                pending_output: None,
                active_output: None,
            }),
        });
        if !wire.current() {
            return Err(session::Error::Interrupted);
        }
        let client = Client {
            input_id,
            wire: wire.clone(),
            dispatch,
            run,
        };
        Ok((
            Self {
                sources: RefCell::new(sources),
                wire,
                busy: Cell::new(false),
            },
            client,
        ))
    }
    pub(crate) fn close(&self) -> Result<Close> {
        self.wire.state().close(None);
        self.service()
    }
    pub(super) fn input_inventory(&self) -> session::Result<Option<crate::devices::Inventory>> {
        if self.busy.replace(true) {
            return Err(session::Error::Busy);
        }
        let _busy = Busy(&self.busy);
        self.sources.borrow().input_inventory()
    }
    pub(crate) fn service(&self) -> Result<Close> {
        if self.busy.replace(true) {
            return Ok(Close::Pending);
        }
        let _guard = Busy(&self.busy);
        // An answered output grant must remain alive until its worker claims it
        // or cancels. Do not reap its unused session to prepare a later input.
        let output_in_flight = self
            .wire
            .state()
            .pending_output
            .as_ref()
            .is_some_and(|request| {
                matches!(
                    request.phase.load(Ordering::Acquire),
                    PROCESSING | ANSWERED | CLAIMED
                )
            });
        if self.wire.check().is_ok() && !output_in_flight {
            let pending = self.wire.state().pending.clone();
            if let Some(request) = pending {
                if Instant::now() >= request.deadline {
                    request.cancel(audio_source::Error::Timeout);
                }
                if request
                    .phase
                    .compare_exchange(WAITING, PROCESSING, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    // No wire mutex is held across native code or reentrancy.
                    let reply = self
                        .sources
                        .borrow_mut()
                        .acquire(request.origin)
                        .map_err(error);
                    let mut state = self.wire.state();
                    if let Ok(access) = &reply {
                        state.active = Some((request.id, access.clone()));
                    }
                    if state.failure().is_some()
                        || !self.wire.current()
                        || Instant::now() >= request.deadline
                        || request
                            .phase
                            .compare_exchange(
                                PROCESSING,
                                ANSWERED,
                                Ordering::AcqRel,
                                Ordering::Acquire,
                            )
                            .is_err()
                    {
                        if let Some((id, access)) = &state.active {
                            if *id == request.id {
                                access.retire();
                            }
                        }
                        request.cancel(state.failure().unwrap_or_else(interrupted));
                    } else if request.reply.try_send(reply).is_err() {
                        if let Some((id, access)) = &state.active {
                            if *id == request.id {
                                access.retire();
                            }
                        }
                        request.cancel(audio_source::Error::Thread);
                    }
                }
            }
        }
        self.service_output();
        let closing = {
            let mut state = self.wire.state();
            if !self.wire.current() {
                state.close(None);
            }
            if state.closed {
                true
            } else {
                if let Some(request) = &state.pending {
                    match request.phase.load(Ordering::Acquire) {
                        CANCELLED | SETTLED => {
                            state.pending.take();
                        }
                        _ => return Ok(Close::Pending),
                    }
                }
                if let Some(request) = &state.pending_output {
                    match request.phase.load(Ordering::Acquire) {
                        CANCELLED | SETTLED => {
                            state.pending_output.take();
                        }
                        _ => return Ok(Close::Pending),
                    }
                }
                false
            }
        };
        let result = if closing {
            self.sources.borrow_mut().close()
        } else {
            self.sources.borrow_mut().reap()
        }
        .map_err(audio_source::Error::Session);
        let mut state = self.wire.state();
        match result {
            Ok(Close::Closed) => {
                state.active.take();
                if closing {
                    state.active_output.take();
                }
            }
            Err(e) => state.close(Some(e)),
            _ => {}
        }
        result
    }
}
impl<B: session::Backend> Drop for Owner<B> {
    fn drop(&mut self) {
        self.wire.state().close(None);
        // Sources' own Drop preserves quarantine when the Source has not joined.
        // Native resources never move into a queued main job or a worker reply.
    }
}
