//! Explicitly selected input endpoint. Its owned thread negotiates the native
//! format before the caller creates a WAV track, and starts only after a bound
//! StartedTake and writer input arrive. A separate live mode has no take or
//! writer and needs its own explicit start. No enumeration/default microphone.
use super::audio_worker::{self, Settings};
use localtake_native_core::{PreparedTake, StartedTake};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::Instant,
};
use tokio::sync::watch;

#[path = "audio_source/timeline.rs"]
mod timeline;
#[cfg(any(target_os = "android", test))]
pub(crate) use timeline::MAX_PACKET_BYTES;
pub(crate) use timeline::{Correlation, Format, LiveTimeline, Packet, Timeline};
#[cfg(target_os = "android")]
#[path = "audio_source/android.rs"]
mod android;
#[cfg(windows)]
#[path = "audio_source/windows.rs"]
mod windows;
// The explicit Mac input has its own one-room admission. Generic factories
// below stay unavailable on Mac; no default source is introduced here.
#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[allow(dead_code)]
mod macos;
#[cfg(target_os = "ios")]
pub(crate) use macos::ios::run as run_ios;
#[cfg(any(target_os = "macos", test))]
pub(crate) use macos::selection as macos_input;
#[cfg(target_os = "macos")]
pub(crate) use macos::verify_queue_uid;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) use macos::{
    Permit as MacQueuePermit, events as macos_queue_events, ffi as macos_queue_ffi,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    State,
    Unavailable,
    Permission,
    Timestamp,
    Timeout,
    Thread,
    Release(&'static str, i32),
    Worker(audio_worker::Error),
    Platform(&'static str, i32),
    #[cfg(any(target_os = "ios", test))]
    Session(super::ios_audio::session::Error),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => f.write_str("Mikrofonformat oder Audiopaket nicht unterstützt."),
            Self::State => f.write_str("Mikrofon ist nicht für diesen Aufnahmeauftrag bereit."),
            Self::Unavailable => f.write_str("Gewählter Mikrofoneingang nicht verfügbar."),
            Self::Permission => f.write_str("Mikrofonzugriff fehlt oder wurde entzogen."),
            Self::Timestamp => f.write_str(
                "Mikrofon-Samplefolge oder Gerätezeit unterbrochen. Teilbestand prüfen.",
            ),
            Self::Timeout => f.write_str("Mikrofon liefert keine bestätigten Audiopakete."),
            Self::Thread => f.write_str("Mikrofonthread konnte nicht bestätigt beendet werden."),
            Self::Release(step, code) => write!(
                f,
                "Mikrofonfreigabe nicht bestätigt: {step} fehlgeschlagen (0x{:08X}). Weitere Mikrofonstarts in diesem Raum sind gesperrt.",
                *code as u32
            ),
            Self::Worker(e) => e.fmt(f),
            Self::Platform(step, hr) => write!(f, "{step} fehlgeschlagen (0x{:08X}).", *hr as u32),
            #[cfg(any(target_os = "ios", test))]
            Self::Session(error) => error.fmt(f),
        }
    }
}
impl Error {
    pub(crate) fn blocks_reuse(self) -> bool {
        // A panic/join failure can bypass a provider's explicit close result.
        // Do not infer a released native callback lifetime from that outcome.
        match self {
            Self::Release(..) | Self::Thread => true,
            #[cfg(any(target_os = "ios", test))]
            Self::Session(super::ios_audio::session::Error::Release(_)) => true,
            _ => false,
        }
    }
}
impl std::error::Error for Error {}
impl From<audio_worker::Error> for Error {
    fn from(value: audio_worker::Error) -> Self {
        Self::Worker(value)
    }
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Preparing,
    Prepared(Format),
    Running,
    Ended(Result<()>),
}

// No Debug/Serialize: endpoint IDs are volatile, opaque consent information.
#[derive(Clone)]
pub(crate) struct Microphone {
    id: String,
}
impl Microphone {
    pub(crate) fn selected(id: String) -> Result<Self> {
        if id.is_empty() || id.encode_utf16().count() > 4096 || id.contains('\0') {
            return Err(Error::Input);
        }
        #[cfg(target_os = "android")]
        super::android_audio_contract::input_id(&id)?;
        Ok(Self { id })
    }
    pub(crate) fn factory(self) -> Factory {
        Arc::new(move |plan| {
            #[cfg(windows)]
            {
                let microphone = self.clone();
                Source::spawn(plan, move |control| windows::run(&microphone.id, control))
            }
            #[cfg(target_os = "android")]
            {
                let microphone = self.clone();
                Source::spawn(plan, move |control| android::run(&microphone.id, control))
            }
            #[cfg(not(any(windows, target_os = "android")))]
            {
                let _ = (&self, plan);
                Err(Error::Unavailable)
            }
        })
    }
    pub(crate) fn live_factory(self) -> LiveFactory {
        Arc::new(move |origin| {
            #[cfg(windows)]
            {
                let microphone = self.clone();
                Source::spawn_live(origin, move |control| windows::run(&microphone.id, control))
            }
            #[cfg(target_os = "android")]
            {
                let microphone = self.clone();
                Source::spawn_live(origin, move |control| android::run(&microphone.id, control))
            }
            #[cfg(not(any(windows, target_os = "android")))]
            {
                let _ = (&self, origin);
                Err(Error::Unavailable)
            }
        })
    }
}
pub(crate) type Factory =
    Arc<dyn Fn(PreparedTake) -> Result<(Source, watch::Receiver<State>)> + Send + Sync>;
pub(crate) type LiveFactory =
    Arc<dyn Fn(Instant) -> Result<(Source, watch::Receiver<State>)> + Send + Sync>;

#[derive(Clone)]
pub(crate) enum Capture {
    Recording(PreparedTake),
    Live(Instant),
}
impl Capture {
    pub(crate) fn origin(&self) -> Instant {
        match self {
            Self::Recording(plan) => plan.origin(),
            Self::Live(origin) => *origin,
        }
    }
}

/// Disposable bounded live adapter. Must never wait for network/file capacity.
pub(crate) trait Observer: Send + Sync {
    fn samples(&self, settings: Settings, absolute: u64, values: &[f32]);
    fn close(&self);
}

pub(crate) struct Start {
    pub(crate) take: StartedTake,
    pub(crate) samples: audio_worker::Input,
    pub(crate) observer: Option<Arc<dyn Observer>>,
}
pub(crate) enum CaptureStart {
    Recording(Start),
    Live(Arc<dyn Observer>),
}
#[derive(Default)]
struct Commands {
    start: Option<CaptureStart>,
    started: bool,
    stopped: bool,
    observer: Option<Arc<dyn Observer>>,
    #[cfg(all(target_os = "android", debug_assertions))]
    prepared_at: Option<Instant>,
}
struct Mailbox {
    commands: Mutex<Commands>,
    wake: Condvar,
    /// Set by a capture callback that delivered input (see `Arrivals`).
    arrived: std::sync::atomic::AtomicBool,
    #[cfg(windows)]
    stop_event: windows::Event,
}
impl Mailbox {
    fn new() -> Result<Self> {
        Ok(Self {
            commands: Mutex::new(Commands::default()),
            wake: Condvar::new(),
            arrived: std::sync::atomic::AtomicBool::new(false),
            #[cfg(windows)]
            stop_event: windows::Event::new(true)?,
        })
    }
}
/// Lock-free input notification for capture callbacks: sets a flag and wakes
/// the source thread without taking the commands mutex.
#[derive(Clone)]
#[cfg_attr(not(any(target_os = "macos", target_os = "ios", test)), allow(dead_code))]
pub(crate) struct Arrivals(Arc<Mailbox>);
#[cfg_attr(not(any(target_os = "macos", target_os = "ios", test)), allow(dead_code))]
impl Arrivals {
    pub(crate) fn notify(&self) {
        self.0.arrived.store(true, std::sync::atomic::Ordering::Release);
        self.0.wake.notify_all();
    }
}
#[derive(Clone)]
pub(crate) struct Control {
    mailbox: Arc<Mailbox>,
    pub(crate) plan: Capture,
    updates: watch::Sender<State>,
}
impl Control {
    pub(crate) fn prepared(&self, format: Format) -> Result<bool> {
        format.settings().validate()?;
        let commands = self.mailbox.commands.lock().unwrap();
        #[cfg(all(target_os = "android", debug_assertions))]
        let mut commands = commands;
        if commands.stopped {
            return Ok(false);
        }
        if *self.updates.borrow() != State::Preparing {
            return Err(Error::State);
        }
        #[cfg(all(target_os = "android", debug_assertions))]
        {
            commands.prepared_at = Some(Instant::now());
        }
        self.updates.send_replace(State::Prepared(format));
        Ok(true)
    }
    pub(crate) fn stopped(&self) -> bool {
        self.mailbox.commands.lock().unwrap().stopped
    }
    /// Recording-only helper for isolated providers/probes.
    #[allow(dead_code)]
    pub(crate) fn wait_start(&self) -> Option<Start> {
        match self.wait_capture()? {
            CaptureStart::Recording(start) => Some(start),
            CaptureStart::Live(_) => None,
        }
    }
    pub(crate) fn wait_capture(&self) -> Option<CaptureStart> {
        let mut commands = self.mailbox.commands.lock().unwrap();
        loop {
            if commands.stopped {
                return None;
            }
            if let Some(start) = commands.start.take() {
                return Some(start);
            }
            commands = self.mailbox.wake.wait(commands).unwrap();
        }
    }
    pub(crate) fn running(&self) -> Result<bool> {
        let commands = self.mailbox.commands.lock().unwrap();
        if commands.stopped {
            return Ok(false);
        }
        if !commands.started || !matches!(*self.updates.borrow(), State::Prepared(_)) {
            return Err(Error::State);
        }
        self.updates.send_replace(State::Running);
        Ok(true)
    }
    /// A handle a capture callback uses to end `wait_for_input` early.
    #[cfg_attr(not(any(target_os = "macos", target_os = "ios", test)), allow(dead_code))]
    pub(crate) fn arrivals(&self) -> Arrivals {
        Arrivals(self.mailbox.clone())
    }
    /// Like `wait_until`, but also returns as soon as a callback reports input
    /// (the Mac drain polled every 10 ms; audio first, Paul 04.12.). A report
    /// racing the wait still ends at the deadline.
    #[cfg_attr(not(any(target_os = "macos", target_os = "ios", test)), allow(dead_code))]
    pub(crate) fn wait_for_input(&self, deadline: Instant) -> bool {
        use std::sync::atomic::Ordering;
        let mut commands = self.mailbox.commands.lock().unwrap();
        while !commands.stopped {
            let now = Instant::now();
            if now >= deadline || self.mailbox.arrived.swap(false, Ordering::AcqRel) {
                return true;
            }
            commands = self
                .mailbox
                .wake
                .wait_timeout(commands, deadline - now)
                .unwrap()
                .0;
        }
        false
    }
    pub(crate) fn wait_until(&self, deadline: Instant) -> bool {
        let mut commands = self.mailbox.commands.lock().unwrap();
        while !commands.stopped {
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            commands = self
                .mailbox
                .wake
                .wait_timeout(commands, deadline - now)
                .unwrap()
                .0;
        }
        false
    }
    fn stop(&self) {
        let observer = {
            let mut commands = self.mailbox.commands.lock().unwrap();
            commands.stopped = true;
            commands.observer.take()
        };
        if let Some(observer) = observer {
            observer.close();
        }
        self.mailbox.wake.notify_all();
        #[cfg(windows)]
        self.mailbox.stop_event.signal();
    }
}
pub(crate) struct Source {
    control: Control,
    thread: Option<JoinHandle<Result<()>>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<Option<Result<()>>>, Condvar)>,
    original_mute: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(any(target_os = "ios", test))]
    ios_session: Option<super::ios_audio::session::JoinTicket>,
}
impl Source {
    pub(crate) fn original_mute(&self) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        self.original_mute.clone()
    }
    #[cfg(all(target_os = "android", debug_assertions))]
    pub(crate) fn prepared_age_at(&self, now: Instant) -> Option<std::time::Duration> {
        self.control
            .mailbox
            .commands
            .lock()
            .unwrap()
            .prepared_at
            .and_then(|prepared| now.checked_duration_since(prepared))
    }
    pub(crate) fn spawn(
        plan: PreparedTake,
        run: impl FnOnce(Control) -> Result<()> + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        Self::spawn_for(Capture::Recording(plan), run)
    }
    pub(crate) fn spawn_live(
        origin: Instant,
        run: impl FnOnce(Control) -> Result<()> + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        if origin > Instant::now() {
            return Err(Error::Timestamp);
        }
        Self::spawn_for(Capture::Live(origin), run)
    }
    fn spawn_for(
        plan: Capture,
        run: impl FnOnce(Control) -> Result<()> + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        let (updates, state) = watch::channel(State::Preparing);
        let control = Control {
            mailbox: Arc::new(Mailbox::new()?),
            plan,
            updates,
        };
        let context = control.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-audio-source".into())
            .spawn(move || {
                struct Retire(watch::Sender<State>, Control);
                impl Drop for Retire {
                    fn drop(&mut self) {
                        self.1.stop();
                        if !matches!(*self.0.borrow(), State::Ended(_)) {
                            self.0.send_replace(State::Ended(Err(Error::Thread)));
                        }
                    }
                }
                let updates = context.updates.clone();
                let _retire = Retire(updates.clone(), context.clone());
                let result = run(context);
                updates.send_replace(State::Ended(result));
                result
            })
            .map_err(|_| Error::Thread)?;
        Ok((
            Self {
                control,
                thread: Some(thread),
                joining: None,
                joined: Arc::new((Mutex::new(None), Condvar::new())),
                original_mute: None,
                #[cfg(any(target_os = "ios", test))]
                ios_session: None,
            },
            state,
        ))
    }
    pub(crate) fn start(&self, take: StartedTake, samples: audio_worker::Input) -> Result<()> {
        let mut commands = self.control.mailbox.commands.lock().unwrap();
        let State::Prepared(format) = *self.control.updates.borrow() else {
            return Err(Error::State);
        };
        let Capture::Recording(plan) = &self.control.plan else {
            return Err(Error::State);
        };
        if commands.stopped
            || commands.started
            || take.prepared().token() != plan.token()
            || !samples.bound_to(plan, format.settings())
        {
            return Err(Error::State);
        }
        if let Some(mute) = &self.original_mute {
            samples.bind_original_mute(mute.clone())?;
        }
        commands.started = true;
        commands.start = Some(CaptureStart::Recording(Start {
            take,
            samples,
            observer: commands.observer.clone(),
        }));
        self.control.mailbox.wake.notify_all();
        Ok(())
    }
    pub(crate) fn with_original_mute(mut self, mute: Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.original_mute = Some(mute);
        self
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn with_ios_session(
        mut self,
        ticket: super::ios_audio::session::JoinTicket,
    ) -> Self {
        self.ios_session = Some(ticket);
        self
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn notify_ios_join(&mut self, notify: Arc<dyn Fn() + Send + Sync>) -> Result<()> {
        self.ios_session
            .as_mut()
            .ok_or(Error::State)?
            .notify(notify)
    }
    pub(crate) fn start_live(&self, observer: Arc<dyn Observer>) -> Result<()> {
        let mut commands = self.control.mailbox.commands.lock().unwrap();
        if !matches!(self.control.plan, Capture::Live(_))
            || !matches!(*self.control.updates.borrow(), State::Prepared(_))
            || commands.stopped
            || commands.started
            || commands.observer.is_some()
        {
            return Err(Error::State);
        }
        commands.started = true;
        commands.observer = Some(observer.clone());
        commands.start = Some(CaptureStart::Live(observer));
        self.control.mailbox.wake.notify_all();
        Ok(())
    }
    pub(crate) fn observe(&self, observer: Arc<dyn Observer>) -> Result<()> {
        let mut commands = self.control.mailbox.commands.lock().unwrap();
        if commands.started || commands.stopped || commands.observer.is_some() {
            return Err(Error::State);
        }
        commands.observer = Some(observer);
        Ok(())
    }
    pub(crate) fn request_close(&self) {
        self.control.stop();
    }
    pub(crate) async fn close(&mut self) -> Result<()> {
        self.request_close();
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            #[cfg(any(target_os = "ios", test))]
            let ios_session = self.ios_session.take();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                let result = thread.join().unwrap_or(Err(Error::Thread));
                #[cfg(any(target_os = "ios", test))]
                if let Some(ticket) = ios_session {
                    ticket.joined(result);
                }
                *joined.0.lock().unwrap() = Some(result);
                joined.1.notify_all();
            }));
        }
        if let Some(joining) = &mut self.joining {
            joining.await.map_err(|_| Error::Thread)?;
            self.joining.take();
        }
        self.joined.0.lock().unwrap().ok_or(Error::Thread)?
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            let result = thread.join().unwrap_or(Err(Error::Thread));
            #[cfg(any(target_os = "ios", test))]
            if let Some(ticket) = self.ios_session.take() {
                ticket.joined(result);
            }
            let _ = result;
        } else {
            let mut joined = self.joined.0.lock().unwrap();
            while joined.is_none() {
                joined = self.joined.1.wait(joined).unwrap();
            }
        }
    }
}
#[cfg(test)]
#[path = "audio_source_tests.rs"]
mod tests;
