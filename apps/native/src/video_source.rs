//! One explicitly selected recording or live-only source. It owns/joins its OS
//! thread; room snapshots and profile files never contain a device identifier.
use super::{video_encoder::Settings, video_worker};
use localtake_native_core::{PreparedTake, StartedTake};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tokio::sync::watch;

#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) mod color_tags;

#[cfg(any(target_os = "android", target_os = "macos", test))]
pub(crate) mod admission;

#[cfg(any(target_os = "android", test))]
#[path = "video_source/android_format.rs"]
mod android_format;

#[cfg(target_os = "android")]
#[allow(dead_code)] // Ownership bridge is gated until clock/encoder acceptance.
#[path = "video_source/android.rs"]
pub(crate) mod android;
#[cfg(all(target_os = "android", feature = "android-camera2-source-probe"))]
#[path = "../../../tests/android-camera2-source/probe.rs"]
pub(crate) mod camera2_probe;
#[cfg(windows)]
#[path = "video_source/windows.rs"]
mod windows;

#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[allow(dead_code)] // Private camera owner; normal factories await Mac acceptance.
#[path = "video_source/macos.rs"]
pub(crate) mod macos;

#[cfg(any(target_os = "ios", test))]
#[allow(dead_code)] // Private live camera; normal iOS factory awaits Apple acceptance.
pub(crate) mod ios;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    #[cfg_attr(windows, allow(dead_code))] // Unsupported-platform factory result.
    Unavailable,
    Timestamp,
    Timeout,
    Thread,
    Worker(video_worker::Error),
    Platform(&'static str, i32),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => f.write_str("Gewähltes Kameraformat wird nicht direkt unterstützt."),
            Self::Unavailable => f.write_str("Keine Kamera für diese Sitzung freigegeben."),
            Self::Timestamp => {
                f.write_str("Gerätezeit oder Bildfolge ist nicht bestätigt. Teilbestand prüfen.")
            }
            Self::Timeout => f.write_str("Die Kamera liefert keine bestätigten Bilder mehr."),
            Self::Thread => f.write_str("Quellenthread konnte nicht bestätigt beendet werden."),
            Self::Worker(error) => error.fmt(f),
            Self::Platform(step, code) => {
                write!(f, "{step} fehlgeschlagen (0x{:08X}).", *code as u32)
            }
        }
    }
}
impl std::error::Error for Error {}
impl From<video_worker::Error> for Error {
    fn from(value: video_worker::Error) -> Self {
        Self::Worker(value)
    }
}
pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Preparing,
    Prepared,
    Running,
    Ended(Result<()>),
}

/// Nonlinear source RGB transfer; never inferred from the YUV matrix or size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transfer {
    Bt709,
    Srgb,
}
/// Known colors require explicit BT.709/sRGB primaries (D65), matrix, range and
/// transfer. Unsupported/missing metadata permits a luma-only diagnostic;
/// thumbnail conversion never changes the original NV12 bytes.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Color {
    #[default]
    Unknown,
    Bt601Limited(Transfer),
    Bt601Full(Transfer),
    Bt709Limited(Transfer),
    Bt709Full(Transfer),
}
/// Source-thread tap. Implementations must use bounded, nonblocking work and
/// never touch a UI, device or network here. close must retire in-flight frames.
pub(crate) trait Observer: Send + Sync {
    fn frame(&self, settings: Settings, color: Color, at_us: u64, bytes: &[u8]);
    fn close(&self);
}

// No Debug/Serialize and no default/fallback camera. Constructed only by an
// explicit UI action over a current inventory; kept in process memory.
#[derive(Clone)]
pub(crate) struct Camera {
    id: String,
    #[cfg(target_os = "android")]
    app: slint::android::AndroidApp,
}
impl Camera {
    #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
    pub(crate) fn synthetic_probe(app: slint::android::AndroidApp) -> Self {
        Self {
            id: "android-camera:73796e746865746963".into(),
            app,
        }
    }
    pub(crate) fn selected(id: String) -> Result<Self> {
        #[cfg(target_os = "android")]
        if !super::android_cameras::CAPTURE_SUPPORTED {
            return Err(Error::Unavailable);
        }
        if id.is_empty() || id.encode_utf16().count() > 4096 || id.contains('\0') {
            return Err(Error::Input);
        }
        Ok(Self {
            id,
            #[cfg(target_os = "android")]
            app: super::android_platform::activity().ok_or(Error::Unavailable)?,
        })
    }
    pub(crate) fn factory(self) -> Factory {
        Arc::new(move |plan, settings, frames| {
            #[cfg(windows)]
            {
                let camera = self.clone();
                Source::spawn(plan, settings, frames, move |control| {
                    windows::run(&camera.id, control)
                })
            }
            #[cfg(target_os = "android")]
            {
                let camera = self.clone();
                Source::spawn(plan, settings, frames, move |control| {
                    android::run(camera.app, &camera.id, control)
                })
            }
            #[cfg(not(any(windows, target_os = "android")))]
            {
                let _ = (&self, plan, settings, frames);
                Err(Error::Unavailable)
            }
        })
    }
    pub(crate) fn live_factory(self) -> LiveFactory {
        Arc::new(move |origin| {
            #[cfg(windows)]
            {
                let camera = self.clone();
                Source::spawn_live(origin, live_settings(), move |control| {
                    windows::run(&camera.id, control)
                })
            }
            #[cfg(target_os = "android")]
            {
                let camera = self.clone();
                Source::spawn_live(origin, live_settings(), move |control| {
                    android::run(camera.app, &camera.id, control)
                })
            }
            #[cfg(not(any(windows, target_os = "android")))]
            {
                let _ = (&self, origin);
                Err(Error::Unavailable)
            }
        })
    }
    /// Local-only lobby preview in full HD (never sent, never recorded). A
    /// camera without direct NV12 1080p30 fails; the lobby then uses the live
    /// stream instead.
    #[cfg(windows)]
    pub(crate) fn preview_factory(self) -> LiveFactory {
        Arc::new(move |origin| {
            let camera = self.clone();
            let settings = Settings {
                width: 1920,
                height: 1080,
                ..live_settings()
            };
            Source::spawn_live(origin, settings, move |control| {
                windows::run(&camera.id, control)
            })
        })
    }
}
// Bounded native camera input between takes. Exact direct NV12 720p30 is
// required; never substitute another device or lower an original profile.
pub(crate) fn live_settings() -> Settings {
    Settings {
        width: 1280,
        height: 720,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
pub(crate) type LiveFactory =
    Arc<dyn Fn(Instant) -> Result<(Source, watch::Receiver<State>)> + Send + Sync>;
pub(crate) type Factory = Arc<
    dyn Fn(PreparedTake, Settings, video_worker::Input) -> Result<(Source, watch::Receiver<State>)>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub(crate) enum Capture {
    Recording {
        plan: PreparedTake,
        frames: video_worker::Input,
    },
    Live(Instant),
}
impl Capture {
    pub(crate) fn origin(&self) -> Instant {
        match self {
            Self::Recording { plan, .. } => plan.origin(),
            Self::Live(origin) => *origin,
        }
    }
    fn token(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Recording { plan, .. } => Some(plan.token()),
            Self::Live(_) => None,
        }
    }
}
pub(crate) enum CaptureStart {
    Recording(StartedTake),
    Live(u64),
}

#[derive(Default)]
struct Commands {
    start: Option<CaptureStart>,
    started: bool,
    stopped: bool,
    generation: u64,
    observer: Option<Arc<dyn Observer>>,
}
#[derive(Default)]
struct Mailbox {
    commands: Mutex<Commands>,
    wake: Condvar,
}
/// Provider side. All waits wake on shutdown; callbacks may only signal this
/// object, never touch Slint or the room actor.
#[derive(Clone)]
pub(crate) struct Control {
    mailbox: Arc<Mailbox>,
    pub(crate) plan: Capture,
    pub(crate) settings: Settings,
    updates: watch::Sender<State>,
}
impl Control {
    fn observe(&self, color: Color, at_us: u64, bytes: &[u8]) {
        let observer = {
            let commands = self.mailbox.commands.lock().unwrap();
            if commands.stopped {
                return;
            }
            commands.observer.clone()
        };
        if let Some(observer) = observer {
            observer.frame(self.settings, color, at_us, bytes);
        }
    }
    fn retire_observer(&self) {
        let observer = self.mailbox.commands.lock().unwrap().observer.take();
        if let Some(observer) = observer {
            observer.close();
        }
    }
    pub(crate) fn prepared(&self) -> bool {
        let commands = self.mailbox.commands.lock().unwrap();
        if commands.stopped || *self.updates.borrow() != State::Preparing {
            return false;
        }
        self.updates.send_replace(State::Prepared);
        true
    }
    pub(crate) fn stopped(&self) -> bool {
        self.mailbox.commands.lock().unwrap().stopped
    }
    pub(crate) fn wake(&self) {
        let mut commands = self.mailbox.commands.lock().unwrap();
        commands.generation = commands.generation.wrapping_add(1);
        self.mailbox.wake.notify_all();
    }
    pub(crate) fn generation(&self) -> u64 {
        self.mailbox.commands.lock().unwrap().generation
    }
    /// Recording-only helper for isolated providers/probes.
    #[allow(dead_code)]
    pub(crate) fn wait_start(&self) -> Option<StartedTake> {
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
                self.updates.send_replace(State::Running);
                return Some(start);
            }
            commands = self.mailbox.wake.wait(commands).unwrap();
        }
    }
    /// Nonblocking start check for providers which must also observe a device
    /// failure while waiting for the user's explicit start command.
    pub(crate) fn take_capture(&self) -> Option<CaptureStart> {
        let mut commands = self.mailbox.commands.lock().unwrap();
        if commands.stopped {
            return None;
        }
        let start = commands.start.take()?;
        self.updates.send_replace(State::Running);
        Some(start)
    }
    /// No polling timer while prepared. Callers snapshot generation before
    /// querying device state so a concurrent callback cannot be lost.
    pub(crate) fn wait_change(&self, generation: u64) -> bool {
        let mut commands = self.mailbox.commands.lock().unwrap();
        while !commands.stopped && commands.generation == generation {
            commands = self.mailbox.wake.wait(commands).unwrap();
        }
        !commands.stopped
    }
    /// Event wait, not a polling timer. False means stop, a deadline is a
    /// provider failure unless the caller was deliberately waiting for a frame.
    pub(crate) fn wait_event(&self, generation: u64, deadline: Instant) -> Result<bool> {
        let mut commands = self.mailbox.commands.lock().unwrap();
        loop {
            if commands.stopped {
                return Ok(false);
            }
            if commands.generation != generation {
                return Ok(true);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Timeout);
            }
            commands = self
                .mailbox
                .wake
                .wait_timeout(commands, deadline - now)
                .unwrap()
                .0;
        }
    }
    pub(crate) fn wait_until(&self, deadline: Instant) -> bool {
        loop {
            let generation = self.generation();
            match self.wait_event(generation, deadline) {
                Ok(false) => return false,
                Err(Error::Timeout) => return !self.stopped(),
                _ => {}
            }
        }
    }
    pub(crate) fn stop(&self) {
        self.mailbox.commands.lock().unwrap().stopped = true;
        self.mailbox.wake.notify_all();
        self.retire_observer();
    }
}
pub(crate) struct Source {
    control: Control,
    thread: Option<JoinHandle<Result<()>>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<Option<Result<()>>>, Condvar)>,
}
impl Source {
    pub(crate) fn spawn(
        plan: PreparedTake,
        settings: Settings,
        frames: video_worker::Input,
        run: impl FnOnce(Control) -> Result<()> + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        Self::spawn_for(Capture::Recording { plan, frames }, settings, run)
    }
    pub(crate) fn spawn_live(
        origin: Instant,
        settings: Settings,
        run: impl FnOnce(Control) -> Result<()> + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        if origin > Instant::now() {
            return Err(Error::Timestamp);
        }
        Self::spawn_for(Capture::Live(origin), settings, run)
    }
    fn spawn_for(
        plan: Capture,
        settings: Settings,
        run: impl FnOnce(Control) -> Result<()> + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        settings.frame_bytes().map_err(|_| Error::Input)?;
        let (updates, state) = watch::channel(State::Preparing);
        let control = Control {
            mailbox: Arc::new(Mailbox::default()),
            plan,
            settings,
            updates,
        };
        let context = control.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-video-source".into())
            .spawn(move || {
                let updates = context.updates.clone();
                // Rust unwinding must also wake the adapter and preserve the join.
                struct Retire(watch::Sender<State>, Control);
                impl Drop for Retire {
                    fn drop(&mut self) {
                        self.1.retire_observer();
                        if !matches!(*self.0.borrow(), State::Ended(_)) {
                            self.0.send_replace(State::Ended(Err(Error::Thread)));
                        }
                    }
                }
                let _retire = Retire(updates.clone(), context.clone());
                let result = run(context);
                _retire.1.retire_observer();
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
            },
            state,
        ))
    }
    pub(crate) fn start(&self, plan: StartedTake) -> Result<()> {
        let mut commands = self.control.mailbox.commands.lock().unwrap();
        if commands.stopped
            || commands.started
            || Some(plan.prepared().token()) != self.control.plan.token()
            || *self.control.updates.borrow() != State::Prepared
        {
            return Err(Error::Input);
        }
        commands.started = true;
        commands.start = Some(CaptureStart::Recording(plan));
        commands.generation = commands.generation.wrapping_add(1);
        self.control.mailbox.wake.notify_all();
        Ok(())
    }
    pub(crate) fn settings(&self) -> Settings {
        self.control.settings
    }
    pub(crate) fn start_live(&self, observer: Arc<dyn Observer>) -> Result<()> {
        let mut commands = self.control.mailbox.commands.lock().unwrap();
        if !matches!(self.control.plan, Capture::Live(_))
            || commands.stopped
            || commands.started
            || commands.observer.is_some()
            || *self.control.updates.borrow() != State::Prepared
        {
            return Err(Error::Input);
        }
        let start_us = u64::try_from(self.control.plan.origin().elapsed().as_micros())
            .map_err(|_| Error::Timestamp)?;
        if start_us > 9_007_199_254_740_991 {
            return Err(Error::Timestamp);
        }
        commands.started = true;
        commands.observer = Some(observer);
        commands.start = Some(CaptureStart::Live(start_us));
        commands.generation = commands.generation.wrapping_add(1);
        self.control.mailbox.wake.notify_all();
        Ok(())
    }
    pub(crate) fn observe(&self, observer: Arc<dyn Observer>) -> Result<()> {
        let mut commands = self.control.mailbox.commands.lock().unwrap();
        if !matches!(self.control.plan, Capture::Recording { .. })
            || commands.started
            || commands.stopped
            || commands.observer.is_some()
            || !matches!(
                *self.control.updates.borrow(),
                State::Preparing | State::Prepared
            )
        {
            return Err(Error::Input);
        }
        #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
        let observer = super::android_source_probe::controller::observe(observer);
        commands.observer = Some(observer);
        Ok(())
    }
    pub(crate) fn request_close(&self) {
        self.control.stop();
    }
    pub(crate) async fn close(&mut self) -> Result<()> {
        self.control.stop();
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                *joined.0.lock().unwrap() = Some(thread.join().unwrap_or(Err(Error::Thread)));
                joined.1.notify_all();
            }));
        }
        if let Some(joining) = &mut self.joining {
            joining.await.map_err(|_| Error::Thread)?;
            self.joining.take();
        }
        #[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
        {
            super::android_source_probe::capacity::joined(
                self.control.plan.token(),
                self.joined.0.lock().unwrap().ok_or(Error::Thread)?,
            );
        }
        self.joined.0.lock().unwrap().ok_or(Error::Thread)?
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.control.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        } else {
            let mut joined = self.joined.0.lock().unwrap();
            while joined.is_none() {
                joined = self.joined.1.wait(joined).unwrap();
            }
        }
    }
}

/// One-frame lookahead: retain source timestamps, derive contiguous durations
/// from the next real timestamp, and reject large gaps instead of hiding them.
pub(crate) struct Timeline {
    pending: Option<(u64, Vec<u8>)>,
    start_us: u64,
    nominal_us: u32,
    bytes: usize,
    color: Color,
    token: Option<uuid::Uuid>,
    settings: Settings,
    last: Option<u64>,
    failed: Option<Error>,
}
impl Timeline {
    pub(crate) fn new(start: &StartedTake, settings: Settings) -> Result<Self> {
        let bytes = settings.frame_bytes().map_err(|_| Error::Input)?;
        Ok(Self {
            pending: None,
            start_us: (start.local_start_ms() * 1000.).round() as u64,
            nominal_us: (1_000_000u64 * u64::from(settings.rate_den) / u64::from(settings.rate_num))
                as u32,
            bytes,
            color: Color::Unknown,
            token: Some(start.prepared().token()),
            settings,
            last: None,
            failed: None,
        })
    }
    pub(crate) fn live(start_us: u64, settings: Settings) -> Result<Self> {
        let bytes = settings.frame_bytes().map_err(|_| Error::Input)?;
        if start_us > 9_007_199_254_740_991 {
            return Err(Error::Timestamp);
        }
        Ok(Self {
            pending: None,
            start_us,
            nominal_us: (1_000_000u64 * u64::from(settings.rate_den) / u64::from(settings.rate_num))
                as u32,
            bytes,
            color: Color::Unknown,
            token: None,
            settings,
            last: None,
            failed: None,
        })
    }
    pub(crate) fn set_color(&mut self, color: Color) {
        self.color = color;
    }
    #[cfg(windows)]
    fn set_nominal_frame_duration(&mut self, duration_us: u32) {
        self.nominal_us = duration_us;
    }
    pub(crate) fn push(&mut self, control: &Control, at_us: u64, bytes: Vec<u8>) -> Result<()> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        if self.token != control.plan.token() || self.settings != control.settings {
            return Err(Error::Input);
        }
        let result = self.push_inner(control, at_us, bytes);
        if self.token.is_none() {
            self.failed = result.as_ref().err().copied();
        }
        result
    }
    fn push_inner(&mut self, control: &Control, at_us: u64, bytes: Vec<u8>) -> Result<()> {
        if at_us > 9_007_199_254_740_991 {
            return Err(Error::Timestamp);
        }
        if bytes.len() != self.bytes {
            return Err(Error::Input);
        }
        if at_us < self.start_us {
            // A recording source already streams while prepared (device
            // start-up, 30.11.). Its pictures keep the live view and the own
            // preview going until the shared start; the take never sees them.
            if self.token.is_some() && self.last.is_none() {
                control.observe(self.color, at_us, &bytes);
            }
            return Ok(());
        }
        if let Some(previous) = self.last {
            // A recording keeps the strict cadence (a lost picture is an
            // error). Live only orders pictures and may skip some under load
            // (TASK-0261), bounded by one second.
            let limit = if self.token.is_some() {
                u64::from(self.nominal_us) * 5 / 2
            } else {
                1_000_000
            };
            let duration = at_us
                .checked_sub(previous)
                .filter(|d| *d > 0 && *d <= limit)
                .ok_or(Error::Timestamp)?;
            if let Some((previous, bytes)) = self.pending.take() {
                let Capture::Recording { frames, .. } = &control.plan else {
                    return Err(Error::Input);
                };
                frames.frame(
                    control.plan.origin() + Duration::from_micros(previous),
                    duration as u32,
                    bytes,
                )?;
            }
        }
        control.observe(self.color, at_us, &bytes);
        self.last = Some(at_us);
        if self.token.is_some() {
            self.pending = Some((at_us, bytes));
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self, control: &Control) -> Result<()> {
        if self.token != control.plan.token() || self.settings != control.settings {
            return Err(Error::Input);
        }
        if let Some(error) = self.failed {
            return Err(error);
        }
        if let Some((at, bytes)) = self.pending.take() {
            let Capture::Recording { frames, .. } = &control.plan else {
                return Err(Error::Input);
            };
            frames.frame(
                control.plan.origin() + Duration::from_micros(at),
                self.nominal_us,
                bytes,
            )?;
        }
        Ok(())
    }
}

/// Correlation of MFTIME/QPC with the exact room monotonic origin. Missing
/// driver timestamps never fall back to callback arrival time.
pub(crate) struct DeviceClock {
    qpc_hns: i64,
    local_us: i128,
}
impl DeviceClock {
    pub(crate) fn new(
        origin: Instant,
        before: Instant,
        qpc_hns: i64,
        after: Instant,
    ) -> Result<Self> {
        let bracket = after
            .checked_duration_since(before)
            .ok_or(Error::Timestamp)?;
        if bracket > Duration::from_millis(5) || qpc_hns < 0 {
            return Err(Error::Timestamp);
        }
        let elapsed = before
            .checked_duration_since(origin)
            .ok_or(Error::Timestamp)?
            .as_micros() as i128;
        Ok(Self {
            qpc_hns,
            local_us: elapsed + bracket.as_micros() as i128 / 2,
        })
    }
    pub(crate) fn local_us(&self, device_hns: u64, now_us: u64) -> Result<u64> {
        let local = self.local_us + (i128::from(device_hns) - i128::from(self.qpc_hns)) / 10;
        if local < 0 || local > i128::from(now_us) + 5_000 || i128::from(now_us) - local > 1_000_000
        {
            return Err(Error::Timestamp);
        }
        u64::try_from(local).map_err(|_| Error::Timestamp)
    }
}

#[cfg(test)]
#[path = "video_source_tests.rs"]
mod tests;
