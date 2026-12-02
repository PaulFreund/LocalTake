//! Lobby device check before a room exists: the chosen camera as a local
//! thumbnail and the chosen microphone as a level meter. Nothing is written,
//! sent or kept. Both devices are fully closed before a room command is
//! submitted, so the room's own sources never compete with this check.
use super::{
    StudioWindow, audio_source, devices, media_recorder::Spec, preview, source_choices::Selection,
    video_source,
};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch};

/// Platforms whose camera/microphone sources may be opened without a room.
/// Android and iOS keep their lifecycle-bound permission flows unchanged.
const SUPPORTED: bool = cfg!(any(windows, target_os = "macos"));
/// Level meter cadence in the lobby; outside it only the reopen check runs.
const METER_TICK: Duration = Duration::from_millis(50);
const IDLE_TICK: Duration = Duration::from_millis(250);

struct Desired {
    generation: u64,
    /// Tried in order: full-HD preview first, then the live stream.
    camera: Vec<(video_source::LiveFactory, String)>,
    microphone: Option<audio_source::LiveFactory>,
}
enum Message {
    Want(Option<Desired>),
    Stop(Box<dyn FnOnce() + Send>),
    Shutdown,
}
#[derive(Default)]
struct Notes {
    camera: String,
    microphone: String,
    meter: bool,
}

/// Peak since the last UI tick, as f32 bits. Interleaved samples, any layout.
struct Meter {
    peak: Arc<AtomicU32>,
    live: Arc<AtomicBool>,
}
impl audio_source::Observer for Meter {
    fn samples(&self, _: super::audio_worker::Settings, _: u64, values: &[f32]) {
        let peak = values
            .iter()
            .fold(0f32, |m, v| if v.is_finite() { m.max(v.abs()) } else { m });
        self.live.store(true, Ordering::Release);
        // Non-negative finite f32 bit patterns order like their values.
        self.peak.fetch_max(peak.to_bits(), Ordering::AcqRel);
    }
    fn close(&self) {
        self.live.store(false, Ordering::Release);
    }
}

/// 50 ms ticks; about 5 s at the floor counts as no signal.
const SILENT_TICKS: u32 = 100;

/// One meter tick: instant attack, gentle release, -60..0 dBFS mapped to 0..1.
/// Returns the shown level and the count of consecutive ticks below -80 dBFS,
/// which means a muted or dead input rather than a quiet room.
fn meter_step(peak: f32, shown: f32, silent_ticks: u32, live: bool) -> (f32, u32) {
    let level = if peak > 0.0 {
        ((20.0 * peak.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let shown = level.max(shown * 0.82);
    let shown = if shown < 0.01 { 0.0 } else { shown };
    let silent = if live && peak < 1e-4 {
        silent_ticks.saturating_add(1)
    } else {
        0
    };
    (shown, silent)
}
pub(crate) struct Lobby {
    sender: mpsc::UnboundedSender<Message>,
    thread: RefCell<Option<std::thread::JoinHandle<()>>>,
    selection: Selection,
    key: RefCell<Option<Vec<(devices::Kind, String)>>>,
    generation: Cell<u64>,
    entering: Cell<bool>,
    peak: Arc<AtomicU32>,
    live: Arc<AtomicBool>,
    shown: Cell<f32>,
    silent_ticks: Cell<u32>,
    ticks: Cell<u32>,
    settled: Cell<u32>,
    timer: slint::Timer,
}

impl Lobby {
    pub(crate) fn bind(app: &StudioWindow, selection: Selection, hub: preview::Hub) -> Rc<Self> {
        app.set_lobby_preview_supported(SUPPORTED);
        let (sender, receiver) = mpsc::unbounded_channel();
        let peak = Arc::new(AtomicU32::new(0));
        let live = Arc::new(AtomicBool::new(false));
        let thread = SUPPORTED
            .then(|| {
                let (weak, peak, live) = (app.as_weak(), peak.clone(), live.clone());
                std::thread::Builder::new()
                    .name("localtake-lobby-check".into())
                    .spawn(move || {
                        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        else {
                            return;
                        };
                        runtime.block_on(run(receiver, hub, weak, peak, live));
                    })
                    .ok()
            })
            .flatten();
        let lobby = Rc::new(Self {
            sender,
            thread: RefCell::new(thread),
            selection,
            key: RefCell::new(None),
            generation: Cell::new(0),
            entering: Cell::new(false),
            peak,
            live,
            shown: Cell::new(0.0),
            silent_ticks: Cell::new(0),
            ticks: Cell::new(0),
            settled: Cell::new(0),
            timer: slint::Timer::default(),
        });
        if SUPPORTED {
            let (weak_lobby, weak_app) = (Rc::downgrade(&lobby), app.as_weak());
            lobby
                .timer
                .start(slint::TimerMode::Repeated, METER_TICK, move || {
                    if let (Some(lobby), Some(app)) = (weak_lobby.upgrade(), weak_app.upgrade()) {
                        lobby.tick(&app);
                    }
                });
        }
        lobby
    }

    fn active(&self, app: &StudioWindow) -> bool {
        SUPPORTED
            && !self.entering.get()
            && app.get_showing_lobby()
            && !app.get_busy()
            && !app.get_connected()
            && !app.get_application_closing()
            && !app.get_source_choice_locked()
            && app.get_page() != 2
    }

    fn tick(&self, app: &StudioWindow) {
        let ticks = self.ticks.get().wrapping_add(1);
        self.ticks.set(ticks);
        let slow = self.timer.interval() >= IDLE_TICK;
        if slow || ticks % 5 == 0 {
            self.sync(app);
        }
        // Outside the lobby (in a room) only the reopen check runs, four
        // times a second; the 50 ms level meter woke the app for nothing
        // (Astra 02.12., Mac energy).
        let quiet = !self.active(app) && self.key.borrow().is_none() && self.shown.get() == 0.0;
        let wanted = if quiet { IDLE_TICK } else { METER_TICK };
        if self.timer.interval() != wanted {
            self.timer.set_interval(wanted);
        }
        if quiet {
            return;
        }
        let peak = f32::from_bits(self.peak.swap(0, Ordering::AcqRel));
        let live = self.live.load(Ordering::Acquire);
        let previous = self.shown.get();
        let (shown, silent) = meter_step(peak, previous, self.silent_ticks.get(), live);
        if (shown - previous).abs() > 0.005 || (shown == 0.0 && previous != 0.0) {
            self.shown.set(shown);
            app.set_lobby_level(shown);
        }
        self.silent_ticks.set(silent);
        app.set_lobby_silent(silent > SILENT_TICKS);
    }

    /// Opens or closes the lobby check to match the current choice and page.
    pub(crate) fn sync(&self, app: &StudioWindow) {
        if !SUPPORTED {
            return;
        }
        // Close at once; open only after the lobby state held for about 0.75 s,
        // so a room that just closed has released its own devices first.
        let active = self.active(app);
        self.settled
            .set(if active { self.settled.get().saturating_add(1) } else { 0 });
        if active && self.settled.get() < 3 && self.key.borrow().is_none() {
            return;
        }
        let key = active
            .then(|| self.selection.lock().unwrap().device_ids())
            .filter(|ids| !ids.is_empty());
        if *self.key.borrow() == key {
            return;
        }
        let desired = key.as_ref().map(|_| {
            let choices = self.selection.lock().unwrap();
            let specs = choices.specs();
            #[cfg(windows)]
            let full_hd = choices.preview_camera();
            // Mac choices stay unbound until a room; the lobby uses a local
            // preview route that does not consume that binding.
            #[cfg(target_os = "macos")]
            let full_hd = choices.preview_mac_camera();
            #[cfg(not(any(windows, target_os = "macos")))]
            let full_hd: Option<video_source::LiveFactory> = None;
            #[cfg(target_os = "macos")]
            let mac_microphone = choices.preview_mac_input();
            #[cfg(not(target_os = "macos"))]
            let mac_microphone: Option<audio_source::LiveFactory> = None;
            drop(choices);
            self.generation.set(self.generation.get() + 1);
            let live = specs.iter().find_map(|s| match s {
                    Spec::Video {
                        live_source: Some(f),
                        label,
                        ..
                    } => Some((f.clone(), label.clone())),
                    #[cfg(any(target_os = "macos", test))]
                    Spec::MacCamera {
                        live_source: Some(f),
                        label,
                        ..
                    } => Some((f.clone(), label.clone())),
                    _ => None,
                });
            #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
            let mut camera: Vec<_> = match live {
                Some((f, label)) => full_hd
                    .map(|hd| (hd, label.clone()))
                    .into_iter()
                    .chain([(f, label)])
                    .collect(),
                None => Vec::new(),
            };
            // The unbound Mac room route is never usable before a room; only
            // the local preview route is tried.
            #[cfg(target_os = "macos")]
            camera.truncate(1);
            Desired {
                generation: self.generation.get(),
                camera,
                microphone: mac_microphone.or_else(|| {
                    specs.iter().find_map(|s| match s {
                        Spec::Audio {
                            live_source: Some(f),
                            ..
                        } => Some(f.clone()),
                        _ => None,
                    })
                }),
            }
        });
        *self.key.borrow_mut() = key;
        if desired.is_none() {
            self.clear(app);
        }
        let _ = self.sender.send(Message::Want(desired));
    }

    fn clear(&self, app: &StudioWindow) {
        self.shown.set(0.0);
        self.silent_ticks.set(0);
        app.set_lobby_level(0.0);
        app.set_lobby_silent(false);
    }

    /// Closes both lobby devices, then runs `then` on the UI thread. Used for
    /// every room entry so the room opens the devices only after release.
    pub(crate) fn enter(self: &Rc<Self>, app: &StudioWindow, then: impl FnOnce() + 'static) {
        if !SUPPORTED || self.thread.borrow().is_none() || self.key.borrow().is_none() {
            then();
            return;
        }
        self.entering.set(true);
        *self.key.borrow_mut() = None;
        self.clear(app);
        app.set_busy(true);
        let weak_app = app.as_weak();
        let (lobby, then) = (Rc::downgrade(self), Box::new(then) as Box<dyn FnOnce()>);
        ENTRY.with(|entry| *entry.borrow_mut() = Some((lobby, weak_app.clone(), then)));
        // Only Send data crosses threads; the UI closure stays thread-local.
        let done: Box<dyn FnOnce() + Send> = Box::new(|| {
            let _ = slint::invoke_from_event_loop(|| {
                let Some((lobby, app, then)) = ENTRY.with(|e| e.borrow_mut().take()) else {
                    return;
                };
                if let Some(app) = app.upgrade() {
                    app.set_busy(false);
                    then();
                }
                if let Some(lobby) = Weak::upgrade(&lobby) {
                    lobby.entering.set(false);
                    if let Some(app) = app.upgrade() {
                        lobby.sync(&app);
                    }
                }
            });
        });
        if self.sender.send(Message::Stop(done)).is_err() {
            ENTRY.with(|e| e.borrow_mut().take());
            self.entering.set(false);
            app.set_busy(false);
        }
    }
    pub(crate) fn shutdown(&self) {
        self.timer.stop();
        let _ = self.sender.send(Message::Shutdown);
    }

    pub(crate) fn join(&self) {
        self.shutdown();
        if let Some(thread) = self.thread.borrow_mut().take() {
            let _ = thread.join();
        }
    }
}

type Entry = (Weak<Lobby>, slint::Weak<StudioWindow>, Box<dyn FnOnce()>);
thread_local! {
    static ENTRY: RefCell<Option<Entry>> = const { RefCell::new(None) };
}

/// Plain words for what the user can fix; the code stays for support.
fn camera_reason(error: video_source::Error) -> String {
    match error {
        // MF_E_INVALIDMEDIATYPE while Windows creates the device: typical for
        // capture cards without an input signal or with one the driver cannot
        // describe (HDR, high refresh rate, protected content).
        video_source::Error::Platform(_, code) if code as u32 == 0xC00D_36B4 => {
            "Windows kann die Kamera nicht öffnen. Bei einer Capture-Karte: Eingangssignal prüfen: angeschlossen, SDR statt HDR, kein Kopierschutz. (0xC00D36B4)".into()
        }
        #[cfg(target_os = "macos")]
        video_source::Error::Timestamp if !video_source::macos::last_time_fault().is_empty() => format!(
            "Kamera lässt sich nicht öffnen: {} ({})",
            video_source::Error::Timestamp,
            video_source::macos::last_time_fault()
        ),
        error => format!("Kamera lässt sich nicht öffnen: {error}"),
    }
}

struct Camera {
    source: video_source::Source,
    state: watch::Receiver<video_source::State>,
    label: String,
    started: bool,
}
struct Microphone {
    source: audio_source::Source,
    state: watch::Receiver<audio_source::State>,
    started: bool,
}

/// Opens the next candidate (stack, last = next); earlier failures fall
/// through. The first failure is reported: it names the actual device problem,
/// a later fallback only repeats a less specific one.
fn open_camera(
    candidates: &mut Vec<(video_source::LiveFactory, String)>,
    origin: Instant,
    camera: &mut Option<Camera>,
    first: &mut Option<video_source::Error>,
) -> std::result::Result<(), video_source::Error> {
    while let Some((factory, label)) = candidates.pop() {
        match factory(origin) {
            Ok((source, state)) => {
                *camera = Some(Camera { source, state, label, started: false });
                return Ok(());
            }
            Err(error) => {
                first.get_or_insert(error);
            }
        }
    }
    first.map_or(Ok(()), Err)
}

async fn camera_changed(camera: &mut Option<Camera>) -> bool {
    match camera {
        Some(c) => c.state.changed().await.is_ok(),
        None => std::future::pending().await,
    }
}
async fn microphone_changed(microphone: &mut Option<Microphone>) -> bool {
    match microphone {
        Some(m) => m.state.changed().await.is_ok(),
        None => std::future::pending().await,
    }
}

async fn close(camera: &mut Option<Camera>, microphone: &mut Option<Microphone>) {
    if let Some(c) = camera {
        c.source.request_close();
    }
    if let Some(m) = microphone {
        m.source.request_close();
    }
    if let Some(mut c) = camera.take() {
        let _ = c.source.close().await;
    }
    if let Some(mut m) = microphone.take() {
        let _ = m.source.close().await;
    }
}

fn publish(app: &slint::Weak<StudioWindow>, notes: &Notes) {
    let (camera, microphone, meter) = (
        notes.camera.clone(),
        notes.microphone.clone(),
        notes.meter,
    );
    let _ = app.upgrade_in_event_loop(move |app| {
        app.set_lobby_camera_note(camera.into());
        app.set_lobby_microphone_note(microphone.into());
        app.set_lobby_meter(meter);
    });
}

async fn run(
    mut receiver: mpsc::UnboundedReceiver<Message>,
    hub: preview::Hub,
    app: slint::Weak<StudioWindow>,
    peak: Arc<AtomicU32>,
    live: Arc<AtomicBool>,
) {
    let (mut camera, mut microphone) = (None::<Camera>, None::<Microphone>);
    let mut fallbacks: Vec<(video_source::LiveFactory, String)> = Vec::new();
    let mut first_error = None;
    let mut origin = Instant::now();
    let mut notes = Notes::default();
    let mut generation = 0;
    loop {
        tokio::select! {
            message = receiver.recv() => match message {
                None | Some(Message::Shutdown) => {
                    close(&mut camera, &mut microphone).await;
                    return;
                }
                Some(Message::Stop(done)) => {
                    close(&mut camera, &mut microphone).await;
                    generation = 0;
                    notes = Notes::default();
                    publish(&app, &notes);
                    done();
                }
                Some(Message::Want(desired)) => {
                    if desired.as_ref().map(|d| d.generation) == Some(generation) {
                        continue;
                    }
                    close(&mut camera, &mut microphone).await;
                    notes = Notes::default();
                    generation = desired.as_ref().map_or(0, |d| d.generation);
                    if let Some(desired) = desired {
                        origin = Instant::now();
                        fallbacks = desired.camera;
                        fallbacks.reverse();
                        first_error = None;
                        if let Err(error) = open_camera(&mut fallbacks, origin, &mut camera, &mut first_error) {
                            notes.camera = camera_reason(error);
                        } else if camera.is_some() {
                            notes.camera = "Kamera wird geöffnet …".into();
                        }
                        if let Some(factory) = desired.microphone {
                            match factory(origin) {
                                Ok((source, state)) => {
                                    notes.microphone = "Mikrofon wird geöffnet …".into();
                                    microphone = Some(Microphone { source, state, started: false });
                                }
                                Err(error) => notes.microphone = format!("Mikrofon lässt sich nicht öffnen: {error}"),
                            }
                        }
                    }
                    publish(&app, &notes);
                }
            },
            open = camera_changed(&mut camera) => {
                let c = camera.as_mut().unwrap();
                let state = *c.state.borrow_and_update();
                let result = match state {
                    _ if !open => Err(video_source::Error::Thread),
                    video_source::State::Prepared if !c.started => {
                        c.started = true;
                        c.source.start_live(hub.lobby_source(c.label.clone()))
                    }
                    video_source::State::Running => {
                        notes.camera.clear();
                        Ok(())
                    }
                    // Ended without an error before any picture: the device stopped.
                    video_source::State::Ended(result) => result.and(Err(video_source::Error::Timeout)),
                    _ => Ok(()),
                };
                if let Err(error) = result {
                    let mut none = None;
                    close(&mut camera, &mut none).await;
                    first_error.get_or_insert(error);
                    // The full-HD attempt failed: continue with the live stream.
                    if fallbacks.is_empty() {
                        notes.camera = camera_reason(first_error.unwrap_or(error));
                    } else if let Err(error) = open_camera(&mut fallbacks, origin, &mut camera, &mut first_error) {
                        notes.camera = camera_reason(error);
                    }
                }
                publish(&app, &notes);
            },
            open = microphone_changed(&mut microphone) => {
                let m = microphone.as_mut().unwrap();
                let state = *m.state.borrow_and_update();
                let result = match state {
                    _ if !open => Err(audio_source::Error::Thread),
                    audio_source::State::Prepared(_) if !m.started => {
                        m.started = true;
                        peak.store(0, Ordering::Release);
                        m.source.start_live(Arc::new(Meter { peak: peak.clone(), live: live.clone() }))
                    }
                    audio_source::State::Running => {
                        notes.microphone.clear();
                        notes.meter = true;
                        Ok(())
                    }
                    audio_source::State::Ended(result) => result.and(Err(audio_source::Error::Unavailable)),
                    _ => Ok(()),
                };
                if let Err(error) = result {
                    notes.microphone = format!("Mikrofonpegel beendet: {error}");
                    notes.meter = false;
                    let mut none = None;
                    close(&mut none, &mut microphone).await;
                }
                publish(&app, &notes);
            },
        }
    }
}

#[cfg(test)]
#[path = "lobby_preview_tests.rs"]
mod tests;
