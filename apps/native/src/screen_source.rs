//! One explicitly admitted Screen source. Retains the immutable selection until
//! actual native/source joins. This owns no picker/UI, live publication or file.
use super::{
    screen_cadence::Cadence, screen_capture as capture, screen_frame as frame, video_worker,
};
use localtake_native_core::{PreparedTake, Quality, StartedTake, StoppedTake};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tokio::sync::watch;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    Interrupted,
    LostFrames,
    Thread,
    Capture(capture::Error),
    Frame(frame::Error),
    Cadence(super::screen_cadence::Error),
    Writer(video_worker::Error),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => {
                f.write_str("Screen-Start/Stop gehört nicht zum vorbereiteten Quellauftrag.")
            }
            Self::Interrupted => {
                f.write_str("Screen ohne bestätigten Stop beendet. Teilbestand erhalten.")
            }
            Self::LostFrames => {
                f.write_str("Screen-Rohbilder im Übergabepuffer ersetzt. Teilbestand prüfen.")
            }
            Self::Thread => {
                f.write_str("Screen-Quellenthread konnte nicht bestätigt beendet werden.")
            }
            Self::Capture(e) => e.fmt(f),
            Self::Frame(e) => e.fmt(f),
            Self::Cadence(e) => e.fmt(f),
            Self::Writer(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Preparing,
    Prepared,
    Running,
    Ended(Result<()>),
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Completion {
    pub(crate) end: Result<()>,
    pub(crate) capture: Option<capture::Completion>,
    pub(crate) source_frames: u64,
    pub(crate) presentation_pictures: u64,
    pub(crate) held_pictures: u64,
    pub(crate) first_source: Option<(i64, u64)>,
    pub(crate) last_source: Option<(i64, u64)>,
    pub(crate) actual_source_thread_joined: bool,
}
impl Completion {
    fn empty(end: Result<()>) -> Self {
        Self {
            end,
            capture: None,
            source_frames: 0,
            presentation_pictures: 0,
            held_pictures: 0,
            first_source: None,
            last_source: None,
            actual_source_thread_joined: false,
        }
    }
}
/// Construct only after explicit selection and a separately established color
/// contract. BGRA8 alone is insufficient. No Debug/Serialize or current-UI lookup.
#[derive(Clone)]
pub(crate) struct Screen {
    pub(crate) selected: capture::Selected,
    pub(crate) color: frame::Color,
    pub(crate) format: capture::Format,
}
impl Screen {
    pub(crate) fn is_selection(&self, selected: &capture::Selected) -> bool {
        self.selected.same_selection(selected)
    }
    pub(crate) fn uses_guarded_sdr(&self) -> bool {
        matches!(self.format, capture::Format::SdrScRgb16)
    }
    #[allow(dead_code)] // Explicit known-SDR fixtures; ordinary UI uses guarded_sdr.
    pub(crate) fn new(selected: capture::Selected, color: frame::Color) -> Result<Self> {
        if !matches!(color, frame::Color::OpaqueSdrSrgb709) {
            return Err(Error::Frame(frame::Error::Color));
        }
        let (w, h) = selected.size();
        frame::Profile::new(w, h, Quality::P2160).map_err(Error::Frame)?;
        Ok(Self {
            selected,
            color,
            format: capture::Format::PreviewBgra8,
        })
    }
    /// Offer the supported SDR subset without claiming the target is SDR.
    /// The FP16 producer rejects unsupported color/alpha on every used frame.
    pub(crate) fn guarded_sdr(selected: capture::Selected) -> Result<Self> {
        let (w, h) = selected.size();
        frame::Profile::new(w, h, Quality::P2160).map_err(Error::Frame)?;
        Ok(Self {
            selected,
            color: frame::Color::OpaqueSdrSrgb709,
            format: capture::Format::SdrScRgb16,
        })
    }
    pub(crate) fn settings(&self, quality: Quality) -> Result<super::video_encoder::Settings> {
        let (w, h) = self.selected.size();
        Ok(frame::Profile::new(w, h, quality)
            .map_err(Error::Frame)?
            .settings())
    }
    #[allow(dead_code)] // Direct source fixtures; normal recorder uses open_tapped.
    pub(crate) fn open(
        &self,
        plan: PreparedTake,
        quality: Quality,
        input: video_worker::Input,
    ) -> Result<(Source, watch::Receiver<State>)> {
        self.open_tapped(plan, quality, input, None)
    }
    pub(crate) fn open_tapped(
        &self,
        plan: PreparedTake,
        quality: Quality,
        input: video_worker::Input,
        live: Option<super::live_camera::Input>,
    ) -> Result<(Source, watch::Receiver<State>)> {
        let (w, h) = self.selected.size();
        let profile = frame::Profile::new(w, h, quality).map_err(Error::Frame)?;
        input
            .validate_screen_binding(&plan, profile.settings())
            .map_err(Error::Writer)?;
        let screen = self.clone();
        Source::spawn(plan.clone(), move |commands, updates| {
            run(screen, profile, plan, input, live, commands, updates)
        })
    }
}
#[derive(Default)]
struct Commands {
    prepared: bool,
    started: bool,
    started_at: Option<f64>,
    ended: bool,
    aborted: bool,
    start: Option<StartedTake>,
    stop: Option<StoppedTake>,
    native_stop: Option<capture::Stop>,
    wake: Option<capture::Wake>,
}
impl Commands {
    fn wake(&self) {
        if let Some(wake) = &self.wake {
            wake.request();
        }
    }
    fn abort(&mut self) {
        self.aborted = true;
        if let Some(stop) = &self.native_stop {
            stop.request();
        }
        self.wake();
    }
}
pub(crate) struct Source {
    plan: PreparedTake,
    commands: Arc<Mutex<Commands>>,
    thread: Option<JoinHandle<Completion>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<Option<Completion>>, Condvar)>,
}
impl Source {
    fn spawn(
        plan: PreparedTake,
        run: impl FnOnce(Arc<Mutex<Commands>>, watch::Sender<State>) -> Completion + Send + 'static,
    ) -> Result<(Self, watch::Receiver<State>)> {
        let (commands, (updates, state)) = (
            Arc::new(Mutex::new(Commands::default())),
            watch::channel(State::Preparing),
        );
        let context = commands.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-screen-source".into())
            .spawn(move || {
                struct Retire(Arc<Mutex<Commands>>, watch::Sender<State>);
                impl Drop for Retire {
                    fn drop(&mut self) {
                        let mut c = self.0.lock().unwrap_or_else(|e| e.into_inner());
                        c.ended = true;
                        c.native_stop.take();
                        c.wake.take();
                        if !matches!(*self.1.borrow(), State::Ended(_)) {
                            self.1.send_replace(State::Ended(Err(Error::Thread)));
                        }
                    }
                }
                let guard = Retire(context.clone(), updates.clone());
                let completion = run(context, updates.clone());
                updates.send_replace(State::Ended(completion.end));
                drop(guard);
                completion
            })
            .map_err(|_| Error::Thread)?;
        Ok((
            Self {
                plan,
                commands,
                thread: Some(thread),
                joining: None,
                joined: Arc::new((Mutex::new(None), Condvar::new())),
            },
            state,
        ))
    }
    pub(crate) fn start(&self, start: StartedTake) -> Result<()> {
        let mut c = self.commands.lock().unwrap();
        if c.aborted
            || c.ended
            || c.started
            || !c.prepared
            || start.prepared().token() != self.plan.token()
        {
            return Err(Error::Input);
        }
        c.started = true;
        c.started_at = Some(start.local_start_ms());
        c.start = Some(start);
        c.wake();
        Ok(())
    }
    pub(crate) fn finish(&self, stop: StoppedTake) -> Result<()> {
        let mut c = self.commands.lock().unwrap();
        if c.aborted
            || !c.started
            || stop.started().prepared().token() != self.plan.token()
            || c.started_at != Some(stop.started().local_start_ms())
        {
            return Err(Error::Input);
        }
        if let Some(old) = &c.stop {
            return if old.local_stop_ms() == stop.local_stop_ms() {
                Ok(())
            } else {
                Err(Error::Input)
            };
        }
        if c.ended {
            return Err(Error::Input);
        }
        c.stop = Some(stop);
        c.wake();
        Ok(())
    }
    pub(crate) fn request_close(&self) {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .abort();
    }
    pub(crate) async fn close(&mut self) -> Result<Completion> {
        {
            let mut c = self.commands.lock().unwrap_or_else(|e| e.into_inner());
            if !c.ended && c.stop.is_none() {
                c.abort();
            }
        }
        if self.joining.is_none() && self.thread.is_some() {
            let thread = self.thread.take().unwrap();
            let joined = self.joined.clone();
            self.joining = Some(tokio::task::spawn_blocking(move || {
                let mut out = thread
                    .join()
                    .unwrap_or_else(|_| Completion::empty(Err(Error::Thread)));
                out.actual_source_thread_joined = true;
                *joined.0.lock().unwrap() = Some(out);
                joined.1.notify_all();
            }));
        }
        if let Some(join) = &mut self.joining {
            join.await.map_err(|_| Error::Thread)?;
            self.joining.take();
        }
        self.joined.0.lock().unwrap().ok_or(Error::Thread)
    }
    #[cfg(test)]
    pub(crate) fn join_proof(&self) -> Arc<(Mutex<Option<Completion>>, Condvar)> {
        self.joined.clone()
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            let mut out = thread
                .join()
                .unwrap_or_else(|_| Completion::empty(Err(Error::Thread)));
            out.actual_source_thread_joined = true;
            *self.joined.0.lock().unwrap() = Some(out);
            self.joined.1.notify_all();
        } else {
            let mut result = self.joined.0.lock().unwrap();
            while result.is_none() {
                result = self.joined.1.wait(result).unwrap();
            }
        }
    }
}
fn admit(
    raw: capture::Frame,
    bridge: &mut frame::Bridge,
    color: frame::Color,
    latest: &mut Option<frame::Frame>,
    cadence: &mut Option<Cadence>,
    commands: &Mutex<Commands>,
    updates: &watch::Sender<State>,
    out: &mut Completion,
    live: Option<&super::live_camera::Input>,
    settings: super::video_encoder::Settings,
) -> Result<()> {
    let f = bridge
        .frame(&raw, Instant::now(), color)
        .map_err(Error::Frame)?;
    if let Some(live) = live {
        live.frame(settings, f.local_us, &f.nv12);
    }
    out.source_frames += 1;
    let stamp = (f.qpc_100ns, f.local_us);
    out.first_source.get_or_insert(stamp);
    out.last_source = Some(stamp);
    if let Some(c) = cadence {
        c.push(f).map_err(Error::Cadence)?;
    } else {
        *latest = Some(f);
        let mut c = commands.lock().unwrap();
        if !c.prepared {
            c.prepared = true;
            updates.send_replace(State::Prepared);
        }
    }
    Ok(())
}
fn capture_error(error: capture::Error, commands: &Mutex<Commands>) -> Error {
    let c = commands.lock().unwrap();
    if error == capture::Error::Stopped && c.aborted {
        Error::Interrupted
    } else {
        Error::Capture(error)
    }
}
fn run(
    screen: Screen,
    profile: frame::Profile,
    plan: PreparedTake,
    input: video_worker::Input,
    live: Option<super::live_camera::Input>,
    commands: Arc<Mutex<Commands>>,
    updates: watch::Sender<State>,
) -> Completion {
    struct LiveEnd(Option<super::live_camera::Input>);
    impl Drop for LiveEnd {
        fn drop(&mut self) {
            if let Some(input) = &self.0 {
                input.close();
            }
        }
    }
    let live = LiveEnd(live);
    let mut out = Completion::empty(Ok(()));
    if commands.lock().unwrap().aborted {
        return out;
    }
    let mut capture = match capture::Capture::start_format(&screen.selected, screen.format) {
        Ok(c) => c,
        Err(e) => {
            out.end = Err(Error::Capture(e));
            return out;
        }
    };
    let wake = capture.wake_control();
    {
        let mut c = commands.lock().unwrap();
        c.native_stop = Some(capture.stop_control());
        c.wake = Some(wake.clone());
    }
    let attempt = (|| -> Result<()> {
        let before = Instant::now();
        let qpc = unsafe { windows::Win32::Media::MediaFoundation::MFGetSystemTime() };
        let after = Instant::now();
        let mut bridge =
            frame::Bridge::new(profile, plan.origin(), before, qpc, after).map_err(Error::Frame)?;
        let preparing_deadline = Instant::now() + Duration::from_secs(3);
        let mut latest: Option<frame::Frame> = None;
        let mut cadence: Option<Cadence> = None;
        let mut stop_applied = false;
        loop {
            // Snapshot before commands. A command between this read and wait
            // changes the capture generation, so no source timer is needed.
            let generation = wake.generation();
            {
                let mut c = commands.lock().unwrap();
                if c.aborted {
                    return if c.started {
                        Err(Error::Interrupted)
                    } else {
                        Ok(())
                    };
                }
                if let Some(start) = c.start.take() {
                    let at = (start.local_start_ms() * 1000.).round() as u64;
                    let seed = latest.take().ok_or(Error::Input)?;
                    if seed.local_us > at {
                        return Err(Error::Input);
                    }
                    let mut next = Cadence::new(at, profile.settings()).map_err(Error::Cadence)?;
                    next.push(seed).map_err(Error::Cadence)?;
                    cadence = Some(next);
                    updates.send_replace(State::Running);
                }
                if !stop_applied {
                    if let Some(stop) = &c.stop {
                        cadence
                            .as_mut()
                            .ok_or(Error::Input)?
                            .stop((stop.local_stop_ms() * 1000.).round() as u64)
                            .map_err(Error::Cadence)?;
                        stop_applied = true;
                    }
                }
            }
            // Drain a raw frame already pending before committing a hold/Stop.
            // Otherwise a delayed command wake could hide a measured change.
            if cadence.is_some() {
                match capture.next_event(generation, Some(Instant::now())) {
                    Ok(Some(raw)) => {
                        admit(
                            raw,
                            &mut bridge,
                            screen.color,
                            &mut latest,
                            &mut cadence,
                            &commands,
                            &updates,
                            &mut out,
                            live.0.as_ref(),
                            profile.settings(),
                        )?;
                        continue;
                    }
                    Ok(None) => continue,
                    Err(capture::Error::Timeout) => {}
                    Err(e) => return Err(capture_error(e, &commands)),
                }
            }
            if capture.overwritten() > 0 {
                return Err(Error::LostFrames);
            }
            let now =
                u64::try_from(plan.origin().elapsed().as_micros()).map_err(|_| Error::Input)?;
            if let (Some(live), Some(f)) = (&live.0, &latest) {
                live.frame(profile.settings(), f.local_us, &f.nv12);
            }
            if let Some(c) = &mut cadence {
                while let Some(p) = c.next(now).map_err(Error::Cadence)? {
                    let held = p.origin.kind == super::video_worker::screen::Kind::Held;
                    if let Some(live) = &live.0 {
                        live.frame(profile.settings(), p.at_us, &p.bytes);
                    }
                    input
                        .screen_frame(
                            plan.origin() + Duration::from_micros(p.at_us),
                            p.duration_us,
                            p.bytes.to_vec(),
                            p.origin,
                        )
                        .map_err(Error::Writer)?;
                    out.presentation_pictures += 1;
                    if held {
                        out.held_pictures += 1;
                    }
                }
                if c.finished() {
                    return Ok(());
                }
            }
            let deadline = if let Some(c) = &cadence {
                c.next_deadline_us()
                    .and_then(|at| plan.origin().checked_add(Duration::from_micros(at)))
            } else if latest.is_none() {
                Some(preparing_deadline)
            } else {
                live.0
                    .as_ref()
                    .map(|_| Instant::now() + Duration::from_millis(500))
            };
            match capture.next_event(generation, deadline) {
                Ok(Some(raw)) => {
                    admit(
                        raw,
                        &mut bridge,
                        screen.color,
                        &mut latest,
                        &mut cadence,
                        &commands,
                        &updates,
                        &mut out,
                        live.0.as_ref(),
                        profile.settings(),
                    )?;
                }
                Ok(None) => {}
                Err(capture::Error::Timeout) => {
                    if cadence.is_none() && latest.is_none() {
                        return Err(Error::Capture(capture::Error::Timeout));
                    }
                }
                Err(e) => {
                    let c = commands.lock().unwrap();
                    if e == capture::Error::Stopped && c.aborted && !c.started {
                        return Ok(());
                    }
                    drop(c);
                    return Err(capture_error(e, &commands));
                }
            }
        }
    })();
    let joined = capture.join();
    out.end = attempt;
    match joined {
        Ok(c) => {
            if out.end.is_ok() {
                out.end = c.end.map_err(Error::Capture);
                if c.overwritten > 0 {
                    out.end = Err(Error::LostFrames);
                }
            }
            out.capture = Some(c);
        }
        Err(e) => {
            out.end = Err(Error::Capture(e));
        }
    }
    out
}
#[cfg(test)]
#[path = "../../../tests/windows-screen-source/fixture.rs"]
pub(crate) mod fixture;
#[cfg(test)]
#[path = "../../../tests/windows-screen-source/source_tests.rs"]
mod tests;
