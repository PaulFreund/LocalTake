//! Private main-thread owner. Live and original modes share this one driver,
//! worker permission and joiner. Selection/Capture never cross to the worker.
#[cfg(target_os = "macos")]
use super::stream;
use super::{
    Error, Result,
    retirement::{Retirement, joins::Thread},
    stream::{LiveConverter, LiveFrame, Plan, Progress, Reader},
};
use crate::video_encoder::Settings;
use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
mod original;
pub(crate) mod preview;
pub(crate) use original::observer::Observer;
mod retire;
mod worker;
/// Only the borrowed observer callback/admission is closed. The live encoder
/// owner must still be serviced and actually joined independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObserverStatus {
    Open,
    Closing,
    Closed(Result<()>),
}
#[cfg(target_os = "macos")]
static BUDGET: AtomicUsize = AtomicUsize::new(0);

/// Private synchronous output. Implementations must do bounded work, never
/// wait for SDK/IO/queue capacity, honor the complete color/chroma contract and
/// not touch UI or SDK owners. Short pure-Rust data mutex contention is allowed.
/// No existing camera/room encoder Observer is implicitly accepted here.
pub(crate) trait Sink: Send + Sync + 'static {
    fn frame(&self, at_us: u64, frame: &LiveFrame<'_>) -> Result<()>;
    fn close(&self);
}
pub(crate) trait Driver {
    fn reader(&self) -> Result<Reader>;
    fn start(&mut self) -> Result<()>;
    fn progress(&mut self) -> Progress;
    fn stop(&mut self) -> Progress;
}
struct Start {
    at_us: u64,
    sink: Arc<dyn Sink>,
}
#[derive(Default)]
struct Gate {
    started: bool,
    start: Option<Start>,
    stopped: bool,
    revision: u64,
    fault: Option<Error>,
    joined: Option<Result<()>>,
    join_retained: bool,
    original: original::State,
    #[cfg(test)]
    exit_hook: Option<Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    publish_hook: Option<Arc<dyn Fn() + Send + Sync>>,
}
struct Context {
    reader: Reader,
    origin: Instant,
    gate: Mutex<Gate>,
    wake: Condvar,
    recording: Option<original::Config>,
    preview: preview::Preview,
}
impl Context {
    fn lock(&self) -> std::sync::MutexGuard<'_, Gate> {
        self.gate.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn changed(&self) {
        let mut gate = self.lock();
        gate.revision = gate.revision.wrapping_add(1);
        self.wake.notify_all();
    }
    fn stop(&self) {
        self.preview.close();
        {
            let mut gate = self.lock();
            gate.stopped = true;
            gate.revision = gate.revision.wrapping_add(1);
            self.wake.notify_all();
        }
        self.reader.stop();
    }
    fn fail(&self, error: Error) {
        self.preview.close();
        {
            let mut gate = self.lock();
            gate.fault.get_or_insert(error);
            gate.stopped = true;
            gate.revision = gate.revision.wrapping_add(1);
            self.wake.notify_all();
        }
        if self.lock().join_retained {
            if let Some(config) = &self.recording {
                config.fail(error);
            }
        }
        self.reader.fail(error);
    }
    fn joined(&self, result: Result<()>) {
        self.preview.close();
        let result = original::joined(self, result);
        #[cfg(test)]
        {
            let hook = self.lock().publish_hook.take();
            if let Some(hook) = hook {
                hook();
            }
        }
        {
            self.lock().joined = Some(result);
        }
        if let Err(error) = result {
            self.fail(error);
        } else {
            self.changed();
        }
    }
    fn progress(&self) -> Progress {
        let native = self.reader.progress();
        let gate = self.lock();
        if let Progress::Retained(error) = native {
            return Progress::Retained(error);
        }
        if gate.join_retained {
            return Progress::Retained(Error::Worker);
        }
        if let Progress::Ended(result) = native {
            return match gate.joined {
                Some(joined) => {
                    Progress::Ended(result.and(gate.fault.map_or(Ok(()), Err)).and(joined))
                }
                None => Progress::Closing,
            };
        }
        if gate.stopped || gate.fault.is_some() {
            Progress::Closing
        } else {
            native
        }
    }
}
#[derive(Clone)]
pub(crate) struct Control(Arc<Context>);
impl Control {
    pub(crate) fn preview(&self) -> preview::Preview {
        self.0.preview.clone()
    }
    pub(crate) fn start(&self, sink: Arc<dyn Sink>) -> Result<()> {
        if self.0.recording.is_some() {
            return Err(Error::State);
        }
        let now = Instant::now();
        if now < self.0.origin {
            return Err(Error::Time);
        }
        let at_us = u64::try_from(now.duration_since(self.0.origin).as_micros())
            .map_err(|_| Error::Time)?;
        if at_us > 9_007_199_254_740_991 {
            return Err(Error::Time);
        }
        let mut gate = self.0.lock();
        if self.0.reader.progress() != Progress::Prepared
            || gate.started
            || gate.stopped
            || gate.joined.is_some()
            || gate.fault.is_some()
        {
            return Err(Error::State);
        }
        gate.started = true;
        gate.start = Some(Start { at_us, sink });
        gate.revision = gate.revision.wrapping_add(1);
        self.0.wake.notify_all();
        Ok(())
    }
    pub(crate) fn stop(&self) {
        if original::abort(&self.0) {
            self.0.fail(Error::Interrupted);
            return;
        }
        self.0.stop();
    }
    pub(crate) fn progress(&self) -> Progress {
        self.0.progress()
    }
    pub(crate) fn worker_joined(&self) -> bool {
        self.0.lock().joined.is_some()
    }
    pub(crate) fn dropped(&self) -> u64 {
        self.0.reader.dropped()
    }
    #[cfg(test)]
    pub(super) fn set_exit_hook(&self, hook: Arc<dyn Fn() + Send + Sync>) {
        self.0.lock().exit_hook = Some(hook);
    }
    #[cfg(test)]
    pub(super) fn set_publish_hook(&self, hook: Arc<dyn Fn() + Send + Sync>) {
        self.0.lock().publish_hook = Some(hook);
    }
}

pub(crate) struct Source<D: Driver> {
    driver: Option<D>,
    control: Control,
    worker: Option<Thread>,
    reaper: std::sync::mpsc::SyncSender<retire::Job>,
    start_sent: bool,
    _main: PhantomData<Rc<()>>,
}
impl<D: Driver> Source<D> {
    // Production uses one process budget matching the picker guard budget.
    // Fake-only tests pass an isolated counter, never a real native selection.
    #[cfg(test)]
    pub(super) fn prepare_with(
        create: impl FnOnce() -> Result<D>,
        plan: Plan,
        settings: Settings,
        origin: Instant,
        budget: &AtomicUsize,
    ) -> Result<Self> {
        Self::prepare_inner(create, plan, settings, origin, budget, None, None)
    }
    pub(super) fn prepare_observed(
        create: impl FnOnce() -> Result<D>,
        plan: Plan,
        settings: Settings,
        origin: Instant,
        budget: &AtomicUsize,
        retirement: &Retirement,
    ) -> Result<Self> {
        Self::prepare_inner(
            create,
            plan,
            settings,
            origin,
            budget,
            Some(retirement),
            None,
        )
    }
    fn prepare_inner(
        create: impl FnOnce() -> Result<D>,
        plan: Plan,
        settings: Settings,
        origin: Instant,
        budget: &AtomicUsize,
        retirement: Option<&Retirement>,
        recording: Option<original::Request>,
    ) -> Result<Self> {
        if origin > Instant::now() {
            return Err(Error::Time);
        }
        let converter = if recording.is_none() {
            Some(LiveConverter::new(plan, settings)?)
        } else {
            None
        };
        let reaper = retire::sender()?;
        let mut count = budget.load(Ordering::Acquire);
        loop {
            if count >= super::MAX_GUARDS {
                return Err(Error::Limit);
            }
            match budget.compare_exchange(count, count + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => break,
                Err(current) => count = current,
            }
        }
        let mut driver = create()?;
        let reader = driver.reader()?;
        if driver.progress() != Progress::Prepared {
            reader.stop();
            drop(driver);
            return Err(Error::State);
        }
        let config = recording.as_ref().map(original::Request::config);
        let mut ordered = match recording {
            Some(request) => Some((
                reader.originals_for(&request.prepared, settings, request.consent)?,
                request.bound,
            )),
            None => None,
        };
        let context = Arc::new(Context {
            reader: reader.clone(),
            origin,
            gate: Mutex::new(Gate::default()),
            wake: Condvar::new(),
            recording: config,
            preview: preview::Preview::default(),
        });
        let weak = Arc::downgrade(&context);
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Some(context) = weak.upgrade() {
                context.changed();
            }
        });
        if let Some((originals, _)) = &mut ordered {
            originals.subscribe(wake)?;
        } else {
            reader.subscribe(wake)?;
        }
        let mut source = Self {
            driver: Some(driver),
            control: Control(context.clone()),
            worker: None,
            reaper,
            start_sent: false,
            _main: PhantomData,
        };
        let thread = Thread::spawn(
            std::thread::Builder::new().name("localtake-mac-screen-live".into()),
            retirement,
            move || {
                let result = match ordered {
                    Some((originals, bound)) => original::run(context.clone(), originals, bound),
                    None => worker::run(context.clone(), converter.unwrap()),
                };
                #[cfg(test)]
                {
                    let hook = context.lock().exit_hook.take();
                    if let Some(hook) = hook {
                        hook();
                    }
                }
                result
            },
        )?;
        source.worker = Some(thread);
        Ok(source)
    }
    pub(crate) fn control(&self) -> Control {
        self.control.clone()
    }
    /// Caller must drive this on main, including asynchronous start/stop. A
    /// wake not serviced by that caller never stands in for SDK completion.
    pub(crate) fn progress(&mut self) -> Progress {
        original::check_output(&self.control.0);
        original::stop_due(&self.control.0);
        let stopped = self.control.0.lock().stopped;
        let native = if stopped {
            self.driver.as_mut().unwrap().stop()
        } else {
            let start = self.control.0.lock().started;
            if start && !self.start_sent && original::start_due(&self.control.0) {
                self.start_sent = true;
                if let Err(error) = self.driver.as_mut().unwrap().start() {
                    self.control.0.fail(error);
                }
            }
            self.driver.as_mut().unwrap().progress()
        };
        if matches!(
            native,
            Progress::Closing | Progress::Retained(_) | Progress::Ended(_)
        ) {
            self.control.stop();
        }
        if self.worker.as_ref().is_some_and(Thread::is_finished) {
            // is_finished is only a readiness observation. Even final TLS
            // teardown may still run: the actual join stays off main.
            retire::enqueue(
                &self.reaper,
                retire::Job {
                    thread: self.worker.take().unwrap(),
                    context: self.control.0.clone(),
                },
            );
        }
        self.control.progress()
    }
    pub(crate) fn stop(&mut self) -> Progress {
        self.control.stop();
        self.progress()
    }
}
impl<D: Driver> Drop for Source<D> {
    fn drop(&mut self) {
        self.control.stop();
        if let Some(driver) = self.driver.as_mut() {
            driver.stop();
        }
        self.driver.take(); // Capture drop keeps unknown SDK ownership on main.
        if let Some(thread) = self.worker.take() {
            retire::enqueue(
                &self.reaper,
                retire::Job {
                    thread,
                    context: self.control.0.clone(),
                },
            );
        }
    }
}

#[cfg(target_os = "macos")]
impl Driver for stream::Capture {
    fn reader(&self) -> Result<Reader> {
        stream::Capture::reader(self)
    }
    fn start(&mut self) -> Result<()> {
        stream::Capture::start(self)
    }
    fn progress(&mut self) -> Progress {
        stream::Capture::progress(self)
    }
    fn stop(&mut self) -> Progress {
        stream::Capture::stop(self)
    }
}
#[cfg(target_os = "macos")]
impl Source<stream::Capture> {
    pub(crate) fn prepare(
        selection: super::Selection,
        plan: Plan,
        settings: Settings,
        origin: Instant,
        main: objc2::MainThreadMarker,
    ) -> Result<Self> {
        Self::prepare_observed(
            move || stream::Capture::prepare(selection, plan, origin, main),
            plan,
            settings,
            origin,
            &BUDGET,
            &super::Picker::retirement(),
        )
    }
}
