//! Explicit, main-thread AVAudioSession transaction, staged before the iOS
//! AudioQueue provider. Normal source factories remain unavailable. Only the
//! existing Source's actual thread join can settle its one child reservation.
use super::super::{audio_source, audio_worker::Settings, devices::Inventory};
use localtake_native_core::{Lifecycle, PreparedTake};
use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    time::Instant,
};
#[cfg(target_os = "ios")]
mod native;
#[cfg(target_os = "ios")]
pub(crate) use native::Native;
mod output;
pub(crate) use output::{Access as OutputAccess, Route as OutputRoute, Ticket as OutputTicket};
#[cfg(test)]
pub(crate) mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    Permission,
    Busy,
    Interrupted,
    Route,
    Platform(&'static str),
    Release(&'static str),
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => f.write_str("Gewählter iOS-Mikrofoneingang ist ungültig."),
            Self::Permission => f.write_str("iOS-Mikrofonzugriff fehlt oder wurde entzogen."),
            Self::Busy => f.write_str("iOS-Audiosession ist noch belegt."),
            Self::Interrupted => f.write_str(
                "iOS-Mikrofonauftrag wurde unterbrochen. Eingang erneut ausdrücklich wählen.",
            ),
            Self::Route => f.write_str("iOS-Mikrofonroute oder Aufnahmeformat hat sich geändert."),
            Self::Platform(step) => write!(f, "iOS-Audiosession: {step} fehlgeschlagen."),
            Self::Release(step) => write!(
                f,
                "iOS-Audiosession-Freigabe nicht bestätigt: {step}. Weitere Mikrofonstarts sind gesperrt."
            ),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Close {
    Pending,
    Closed,
}

// No Debug/Serialize: the opaque selected input identifier is volatile consent.
pub(crate) struct Route {
    pub uid: String,
    pub inputs: usize,
    pub sample_rate: f64,
    pub channels: isize,
    pub configured: bool,
}
impl Route {
    fn settings(&self, selected: &str) -> Result<Settings> {
        if self.inputs != 1
            || self.uid != selected
            || !self.configured
            || !self.sample_rate.is_finite()
            || self.sample_rate.fract() != 0.0
            || !(8000.0..=192000.0).contains(&self.sample_rate)
            || !(1..=8).contains(&self.channels)
        {
            return Err(Error::Route);
        }
        let settings = Settings {
            sample_rate: self.sample_rate as u32,
            channels: self.channels as u16,
        };
        settings.validate().map_err(|_| Error::Input)?;
        Ok(settings)
    }
}

/// Native getters, session mutation, and observer lifetime stay on main. No
/// backend method may start recording, ask permission, or choose a default.
pub(crate) trait Backend: 'static {
    fn supports_output(&self) -> bool {
        false
    }
    fn output_route(&self) -> Result<OutputRoute> {
        Err(Error::Route)
    }
    fn authorized(&self) -> bool;
    fn idle(&self) -> Result<()>;
    fn category(&mut self) -> Result<()>;
    /// Separate explicit receive-only transaction. Existing recording backends
    /// must opt in; output support alone cannot change their capture contract.
    fn playback_category(&mut self) -> Result<()> {
        Err(Error::Route)
    }
    fn activate(&mut self) -> Result<()>;
    fn inputs(&self) -> Result<Inventory>;
    fn select(&mut self, uid: &str) -> Result<()>;
    fn route(&self) -> Result<Route>;
    fn clear_preference(&mut self) -> Result<()>;
    fn deactivate(&mut self) -> Result<()>;
    fn restore_idle(&mut self) -> Result<()>;
}

const PREPARING: u8 = 0;
const READY: u8 = 1;
const RETIRED: u8 = 2;
const UNUSED: u8 = 0;
const HELD: u8 = 1;
const JOINED: u8 = 2;
const UNCERTAIN: u8 = 3;
#[derive(Clone, Copy)]
pub(super) enum Event {
    Route,
    Interruption,
    MediaLost,
    MediaReset,
}
pub(super) struct Signal {
    phase: AtomicU8,
    epoch: AtomicU64,
    worker: AtomicU8,
    input_generation: AtomicU64,
    output: AtomicU8,
    output_generation: AtomicU64,
    duplex: AtomicBool,
    uncertain: AtomicBool,
    lifecycle: Lifecycle,
    generation: u64,
}
impl Signal {
    fn new(lifecycle: Lifecycle) -> Self {
        Self {
            generation: lifecycle.interruption_count(),
            lifecycle,
            phase: AtomicU8::new(PREPARING),
            epoch: AtomicU64::new(0),
            worker: AtomicU8::new(UNUSED),
            input_generation: AtomicU64::new(0),
            output: AtomicU8::new(UNUSED),
            output_generation: AtomicU64::new(0),
            duplex: AtomicBool::new(false),
            uncertain: AtomicBool::new(false),
        }
    }
    fn current_lifecycle(&self) -> bool {
        self.generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
    }
    fn preparing(&self) -> Result<()> {
        if self.phase.load(Ordering::Acquire) != PREPARING || !self.current_lifecycle() {
            self.retire();
            return Err(Error::Interrupted);
        }
        Ok(())
    }
    pub(super) fn event(&self, event: Event) {
        let previous = self.epoch.fetch_add(1, Ordering::AcqRel);
        if previous == u64::MAX || !matches!(event, Event::Route) {
            self.retire();
        } else {
            // Configuration itself can change the route. A completed snapshot
            // must bracket a stable epoch before admission is committed.
            let _ =
                self.phase
                    .compare_exchange(READY, RETIRED, Ordering::AcqRel, Ordering::Acquire);
        }
    }
    fn commit(&self, epoch: u64) -> Result<()> {
        self.preparing()?;
        if self.epoch.load(Ordering::Acquire) != epoch {
            self.retire();
            return Err(Error::Route);
        }
        self.phase
            .compare_exchange(PREPARING, READY, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Interrupted)?;
        if self.epoch.load(Ordering::Acquire) != epoch || !self.current_lifecycle() {
            self.retire();
            return Err(Error::Interrupted);
        }
        Ok(())
    }
    pub(super) fn retire(&self) {
        self.phase.store(RETIRED, Ordering::Release);
    }
    fn ready(&self, epoch: u64) -> Result<()> {
        if self.phase.load(Ordering::Acquire) != READY
            || self.epoch.load(Ordering::Acquire) != epoch
            || !self.current_lifecycle()
            || self.uncertain.load(Ordering::Acquire)
        {
            self.retire();
            return Err(Error::Interrupted);
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Access {
    signal: Arc<Signal>,
    uid: Arc<str>,
    settings: Settings,
    epoch: u64,
    generation: u64,
}
impl Access {
    pub(super) fn source_pending(&self) -> bool {
        self.signal.worker.load(Ordering::Acquire) == HELD
    }
    /// Pure Rust revocation; never touches AVAudioSession or native objects.
    pub(crate) fn retire(&self) {
        self.signal.retire();
    }
    pub(crate) fn check(&self) -> audio_source::Result<()> {
        // An old input lease must not retire a newer input or a live output.
        if self.generation != self.signal.input_generation.load(Ordering::Acquire)
            || self.signal.worker.load(Ordering::Acquire) >= JOINED
        {
            return Err(audio_source::Error::Unavailable);
        }
        if self.signal.phase.load(Ordering::Acquire) != READY
            || self.signal.epoch.load(Ordering::Acquire) != self.epoch
            || !self.signal.current_lifecycle()
            || self.signal.uncertain.load(Ordering::Acquire)
        {
            self.signal.retire();
            return Err(audio_source::Error::Unavailable);
        }
        Ok(())
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
    pub(crate) fn selected_uid(&self) -> &str {
        &self.uid
    }
    fn spawn(
        &self,
        create: impl FnOnce(
            Access,
        ) -> audio_source::Result<(
            audio_source::Source,
            tokio::sync::watch::Receiver<audio_source::State>,
        )>,
    ) -> audio_source::Result<(
        audio_source::Source,
        tokio::sync::watch::Receiver<audio_source::State>,
    )> {
        self.check()?;
        self.signal
            .worker
            .compare_exchange(UNUSED, HELD, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| audio_source::Error::State)?;
        // A close racing the reservation may release only if no worker was
        // admitted. Recheck before invoking the real Source constructor.
        if let Err(e) = self.check() {
            self.signal.worker.store(UNUSED, Ordering::Release);
            return Err(e);
        }
        match create(self.clone()) {
            Ok((source, state)) => Ok((
                source.with_ios_session(JoinTicket(
                    Some(self.signal.clone()),
                    None,
                    self.generation,
                )),
                state,
            )),
            Err(e) => {
                // Source constructors return Err only before a thread exists.
                self.signal.retire();
                self.signal.worker.store(UNUSED, Ordering::Release);
                Err(e)
            }
        }
    }
    pub(crate) fn spawn_recording(
        &self,
        plan: PreparedTake,
        run: impl FnOnce(audio_source::Control, Access) -> audio_source::Result<()> + Send + 'static,
    ) -> audio_source::Result<(
        audio_source::Source,
        tokio::sync::watch::Receiver<audio_source::State>,
    )> {
        self.spawn(|access| audio_source::Source::spawn(plan, move |control| run(control, access)))
    }
    pub(crate) fn spawn_live(
        &self,
        origin: Instant,
        run: impl FnOnce(audio_source::Control, Access) -> audio_source::Result<()> + Send + 'static,
    ) -> audio_source::Result<(
        audio_source::Source,
        tokio::sync::watch::Receiver<audio_source::State>,
    )> {
        self.spawn(|access| {
            audio_source::Source::spawn_live(origin, move |control| run(control, access))
        })
    }
}

/// Constructed only around a successfully created Source. It never releases an
/// AVAudioSession or native object on the worker thread.
pub(crate) struct JoinTicket(
    Option<Arc<Signal>>,
    Option<Arc<dyn Fn() + Send + Sync>>,
    u64,
);
impl JoinTicket {
    pub(crate) fn notify(
        &mut self,
        notify: Arc<dyn Fn() + Send + Sync>,
    ) -> audio_source::Result<()> {
        if self.0.is_none() || self.1.is_some() {
            return Err(audio_source::Error::State);
        }
        self.1 = Some(notify);
        Ok(())
    }
    fn wake(&mut self) {
        if let Some(notify) = self.1.take() {
            // A failing dispatcher must not bypass Source's joined-result/CV
            // publication and make a subsequent Source Drop wait forever.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| notify()));
        }
    }
    /// Called by Source only after its actual JoinHandle::join. Providers must
    /// report uncertain native disposal through Error::Release/Thread, matching
    /// the existing AudioQueue owner's result contract.
    pub(crate) fn joined(mut self, result: audio_source::Result<()>) {
        let signal = self.0.take().unwrap();
        let released = !result.is_err_and(audio_source::Error::blocks_reuse);
        if self.2 != signal.input_generation.load(Ordering::Acquire)
            || signal
                .worker
                .compare_exchange(
                    HELD,
                    if released { JOINED } else { UNCERTAIN },
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
            || !released
        {
            signal.uncertain.store(true, Ordering::Release);
        }
        if !signal.duplex.load(Ordering::Acquire)
            || signal.output.load(Ordering::Acquire) != HELD
            || signal.uncertain.load(Ordering::Acquire)
        {
            signal.retire();
        }
        self.wake();
    }
}
impl Drop for JoinTicket {
    fn drop(&mut self) {
        if let Some(signal) = self.0.take() {
            signal.retire();
            signal.uncertain.store(true, Ordering::Release);
            if self.2 == signal.input_generation.load(Ordering::Acquire) {
                let _ = signal.worker.compare_exchange(
                    HELD,
                    UNCERTAIN,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            }
            self.wake();
        }
    }
}

#[derive(Default)]
struct Attempt {
    category: bool,
    activation: bool,
    preference: bool,
}
pub(crate) struct Owner<B: Backend> {
    backend: B,
    capture: bool,
    access: Access,
    occupied: Arc<AtomicBool>,
    attempt: Attempt,
    closed: Option<Result<Close>>,
    output_route: Option<output::Snapshot>,
    _main_only: PhantomData<Rc<()>>,
}
impl<B: Backend> Owner<B> {
    fn begin_with(
        uid: String,
        lifecycle: Lifecycle,
        occupied: Arc<AtomicBool>,
        capture: bool,
        make: impl FnOnce(Arc<Signal>) -> Result<B>,
    ) -> Result<Self> {
        let signal = Arc::new(Signal::new(lifecycle));
        signal.preparing()?;
        occupied
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Busy)?;
        let backend = match make(signal.clone()) {
            Ok(v) => v,
            Err(e) => {
                signal.retire();
                occupied.store(false, Ordering::Release);
                return Err(e);
            }
        };
        let mut owner = Self {
            backend,
            capture,
            occupied,
            attempt: Attempt::default(),
            closed: None,
            output_route: None,
            access: Access {
                signal,
                uid: uid.into(),
                settings: Settings {
                    sample_rate: 0,
                    channels: 0,
                },
                epoch: 0,
                generation: 0,
            },
            _main_only: PhantomData,
        };
        owner
            .access
            .signal
            .duplex
            .store(owner.backend.supports_output(), Ordering::Release);
        let prepared = (|| {
            if owner.capture && !owner.backend.authorized() {
                return Err(Error::Permission);
            }
            if !owner.capture && !owner.backend.supports_output() {
                return Err(Error::Route);
            }
            owner.backend.idle()?;
            owner.access.signal.preparing()?;
            owner.attempt.category = true;
            if owner.capture {
                owner.backend.category()?;
            } else {
                owner.backend.playback_category()?;
            }
            owner.access.signal.preparing()?;
            owner.attempt.activation = true;
            owner.backend.activate()?;
            owner.access.signal.preparing()?;
            Ok(())
        })();
        if let Err(error) = prepared {
            return match owner.close() {
                Err(cleanup) => Err(cleanup),
                _ => Err(error),
            };
        }
        Ok(owner)
    }
    fn prepare_with(
        uid: String,
        lifecycle: Lifecycle,
        occupied: Arc<AtomicBool>,
        make: impl FnOnce(Arc<Signal>) -> Result<B>,
    ) -> Result<Self> {
        if uid.is_empty() || uid.contains('\0') || uid.encode_utf16().count() > 4096 {
            return Err(Error::Input);
        }
        let mut owner = Self::begin_with(uid, lifecycle, occupied, true, make)?;
        let prepared = (|| {
            owner.attempt.preference = true;
            owner.backend.select(&owner.access.uid)?;
            owner.access.signal.preparing()?;
            let epoch = owner.access.signal.epoch.load(Ordering::Acquire);
            let settings = owner.backend.route()?.settings(&owner.access.uid)?;
            if !owner.backend.authorized() {
                return Err(Error::Permission);
            }
            owner.access.signal.commit(epoch)?;
            owner.access.settings = settings;
            owner.access.epoch = epoch;
            Ok(())
        })();
        if let Err(error) = prepared {
            return match owner.close() {
                Err(cleanup) => Err(cleanup),
                _ => Err(error),
            };
        }
        Ok(owner)
    }
    /// Explicit output-only ownership, sharing the same process slot, route
    /// epoch, notification and actual-join barriers as capture. No microphone
    /// policy, input inventory, input preference or Source access is acquired.
    fn prepare_playback_with(
        lifecycle: Lifecycle,
        occupied: Arc<AtomicBool>,
        make: impl FnOnce(Arc<Signal>) -> Result<B>,
    ) -> Result<Self> {
        let mut owner = Self::begin_with(String::new(), lifecycle, occupied, false, make)?;
        let prepared = (|| {
            owner.access.signal.preparing()?;
            let epoch = owner.access.signal.epoch.load(Ordering::Acquire);
            let route = owner.backend.output_route()?.snapshot()?;
            owner.access.signal.commit(epoch)?;
            owner.access.epoch = epoch;
            owner.output_route = Some(route);
            Ok(())
        })();
        if let Err(error) = prepared {
            return match owner.close() {
                Err(cleanup) => Err(cleanup),
                _ => Err(error),
            };
        }
        Ok(owner)
    }
    // One explicit metadata transaction. Never commits READY or exposes an
    // Access, selects a port, creates a Source, or keeps the session activated.
    // Return ports only after the same owner's acknowledged cleanup succeeds.
    fn probe_with(
        lifecycle: Lifecycle,
        occupied: Arc<AtomicBool>,
        make: impl FnOnce(Arc<Signal>) -> Result<B>,
    ) -> Result<Inventory> {
        let mut owner = Self::begin_with(String::new(), lifecycle, occupied, true, make)?;
        let result = (|| {
            owner.access.signal.preparing()?;
            let epoch = owner.access.signal.epoch.load(Ordering::Acquire);
            let ports = owner.backend.inputs()?;
            owner.access.signal.preparing()?;
            if owner.access.signal.epoch.load(Ordering::Acquire) != epoch {
                return Err(Error::Route);
            }
            if !owner.backend.authorized() {
                return Err(Error::Permission);
            }
            owner.access.signal.preparing()?;
            if owner.access.signal.epoch.load(Ordering::Acquire) != epoch {
                return Err(Error::Route);
            }
            Ok(ports)
        })();
        match owner.close() {
            Ok(Close::Closed) => result.map(|mut ports| {
                ports.issues.push(
                    "Audio-Session zur Eingangsprüfung kurz aktiviert und wieder freigegeben."
                        .into(),
                );
                ports
            }),
            Ok(Close::Pending) => Err(Error::Release("iOS-Eingangsprüfung nicht abgeschlossen")),
            Err(error) => Err(error),
        }
    }
    /// Explicit main-thread validation immediately before handing the private
    /// access capability to a future iOS queue provider. Never asks permission.
    pub(crate) fn access(&self) -> Result<Access> {
        if !self.capture {
            return Err(Error::Input);
        }
        self.access.check().map_err(|_| Error::Interrupted)?;
        let result = (|| {
            if !self.backend.authorized() {
                return Err(Error::Permission);
            }
            if self.backend.route()?.settings(&self.access.uid)? != self.access.settings {
                return Err(Error::Route);
            }
            self.access.check().map_err(|_| Error::Interrupted)?;
            Ok(self.access.clone())
        })();
        if result.is_err() {
            self.access.signal.retire();
        }
        result
    }
    /// Observes the actual Source reservation without retiring a live access.
    /// Ended status and a cancelled close future do not settle this reservation.
    pub(crate) fn source_pending(&self) -> bool {
        self.access.source_pending()
    }
    /// Read the already configured capture session on main. The input
    /// worker's generation and the output lease do not need to be altered.
    pub(super) fn input_inventory(&self) -> Result<Inventory> {
        if !self.capture {
            return Err(Error::Input);
        }
        let current = || {
            self.access.signal.ready(self.access.epoch)?;
            if self.backend.authorized() {
                Ok(())
            } else {
                Err(Error::Permission)
            }
        };
        current()?;
        let ports = self.backend.inputs()?;
        current()?;
        Ok(ports)
    }
    pub(crate) fn close(&mut self) -> Result<Close> {
        if let Some(result) = self.closed {
            return result;
        }
        self.access.signal.retire();
        if self.access.signal.output.load(Ordering::Acquire) == HELD {
            return Ok(Close::Pending);
        }
        match self.access.signal.worker.load(Ordering::Acquire) {
            HELD => return Ok(Close::Pending),
            UNCERTAIN => {
                let e = Err(Error::Release(
                    "iOS-Mikrofonthread oder native Freigabe unbestätigt",
                ));
                self.closed = Some(e);
                return e;
            }
            _ => {}
        }
        if self.access.signal.uncertain.load(Ordering::Acquire)
            || self.access.signal.output.load(Ordering::Acquire) == UNCERTAIN
        {
            let result = Err(Error::Release(
                "iOS-Ausgabethread oder native Freigabe unbestätigt",
            ));
            self.closed = Some(result);
            return result;
        }
        // Always attempt the remaining cleanup steps. A false native result
        // can still have changed the session. Never retry an uncertain close.
        let mut error = None;
        if self.attempt.preference && self.attempt.activation {
            if self.backend.clear_preference().is_err() {
                error = Some(Error::Release("iOS-Eingangspräferenz löschen"));
            }
        }
        if self.attempt.activation && self.backend.deactivate().is_err() {
            error.get_or_insert(Error::Release("iOS-Audio-Session deaktivieren"));
        }
        if self.attempt.category && self.backend.restore_idle().is_err() {
            error.get_or_insert(Error::Release("iOS-Audiokonfiguration zurücksetzen"));
        }
        let result = error.map_or(Ok(Close::Closed), Err);
        self.closed = Some(result);
        if result.is_ok() {
            self.occupied.store(false, Ordering::Release);
        }
        result
    }
}
impl<B: Backend> Drop for Owner<B> {
    fn drop(&mut self) {
        // Pending or uncertain closes leave this process slot occupied. The
        // backend can retire its pure-Rust observers without deactivating IO.
        let _ = self.close();
    }
}

#[cfg(target_os = "ios")]
fn process_slot() -> Arc<AtomicBool> {
    static ONE: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
    ONE.get_or_init(|| Arc::new(AtomicBool::new(false))).clone()
}
#[cfg(target_os = "ios")]
pub(crate) fn prepare(uid: String, lifecycle: Lifecycle) -> Result<Owner<native::Native>> {
    Owner::prepare_with(uid, lifecycle, process_slot(), native::Native::new)
}
#[cfg(target_os = "ios")]
pub(crate) fn prepare_duplex(uid: String, lifecycle: Lifecycle) -> Result<Owner<native::Native>> {
    Owner::prepare_with(uid, lifecycle, process_slot(), native::Native::duplex)
}
#[cfg(target_os = "ios")]
pub(crate) fn prepare_playback(lifecycle: Lifecycle) -> Result<Owner<native::Native>> {
    Owner::prepare_playback_with(lifecycle, process_slot(), native::Native::playback)
}
#[cfg(target_os = "ios")]
pub(crate) fn probe(lifecycle: Lifecycle) -> Result<Inventory> {
    Owner::<native::Native>::probe_with(lifecycle, process_slot(), native::Native::new)
}
