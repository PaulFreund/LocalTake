//! Room-owned live decoding/mixing/output. No capture or original-file work.
use localtake_native_core::playback::{self as port, Audio, Batch, Packet};
use opusic_c::{Channels, Decoder, SampleRate};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tokio::sync::Notify;
use uuid::Uuid;
#[cfg(any(target_os = "ios", test))]
#[path = "playback_ios_session.rs"]
pub(crate) mod ios_session;
#[path = "playout.rs"]
mod playout;
#[path = "playback_position.rs"]
mod position;
pub(crate) use port::DevicePosition;
pub(crate) use position::Position;
#[cfg(target_os = "android")]
#[path = "playback_android.rs"]
mod android;
#[cfg(any(target_os = "android", test))]
#[path = "playback_android_contract.rs"]
mod android_contract;
#[cfg(any(target_os = "android", test))]
#[path = "playback_focus.rs"]
pub(crate) mod focus;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[path = "playback_macos.rs"]
mod macos;
#[cfg(any(target_os = "android", test))]
#[path = "playback_route.rs"]
mod route;
#[cfg(windows)]
#[path = "playback_windows.rs"]
mod windows;
pub(crate) const RATE: u32 = 48_000;
const MAX_SAMPLES: usize = 5760; // largest permitted Opus packet, 120 ms
const MIN_SAMPLES: usize = 120;
const MAX_CONCEALMENT_SAMPLES: usize = 960; // one 20 ms RTP interval
const REORDER_WINDOW: Duration = Duration::from_millis(20);
const MAX_AGE: Duration = Duration::from_millis(200);
const PCM: usize = 9600; // at most 200 ms decoded mono per peer
pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) trait Output {
    /// Size of the next bounded quantum; None means owner cancellation.
    /// The backend may wait for endpoint capacity here or in write().
    fn capacity(&mut self) -> Result<Option<usize>>;
    fn write(&mut self, mono: &[f32]) -> Result<()>;
    fn name(&self) -> Option<&str> {
        None
    }
    /// Only system-selected outputs follow a different default device.
    fn default_route_changed(&mut self, _after_error: bool) -> Result<bool> {
        Ok(false)
    }
    /// Captured by capacity() in client frames, including initial priming.
    fn position(&self) -> Option<Position> {
        None
    }
}
pub(crate) type Backend = Arc<dyn Fn(Arc<Signal>) -> Result<Box<dyn Output>> + Send + Sync>;
pub(crate) type Admission = Arc<dyn Fn() -> bool + Send + Sync>;
pub(crate) struct Signal {
    #[cfg(any(target_os = "ios", test))]
    ios_session: std::sync::OnceLock<ios_session::Reservation>,
    stopped: std::sync::atomic::AtomicBool,
    #[cfg(windows)]
    event: windows::Event,
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    wake: std::sync::Condvar,
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    gate: Mutex<()>,
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    owner: Option<(Audio, u64)>,
}
impl Signal {
    fn new() -> Result<Self> {
        Ok(Self {
            #[cfg(any(target_os = "ios", test))]
            ios_session: std::sync::OnceLock::new(),
            stopped: false.into(),
            #[cfg(windows)]
            event: windows::Event::new(true)?,
            #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
            wake: std::sync::Condvar::new(),
            #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
            gate: Mutex::new(()),
            #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
            owner: None,
        })
    }
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    fn with_owner(mut self, audio: Audio, revision: u64) -> Self {
        self.owner = Some((audio, revision));
        self
    }
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    fn failed(&self, message: &'static str) {
        if let Some((audio, revision)) = &self.owner {
            audio.failed(*revision, message);
        }
        self.stop();
    }
    pub(crate) fn stopped(&self) -> bool {
        #[cfg(any(target_os = "ios", test))]
        if !self.ios_current() {
            return true;
        }
        self.stopped.load(std::sync::atomic::Ordering::Acquire)
    }
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn active(&self) -> bool {
        !self.stopped()
            && self
                .owner
                .as_ref()
                .is_none_or(|(audio, revision)| audio.current(*revision))
    }
    fn stop(&self) {
        #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
        let _guard = self.gate.lock().unwrap();
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release);
        #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
        self.wake.notify_all();
        #[cfg(windows)]
        self.event.signal();
    }
    /// Wakes a waiting output worker (macOS/iOS buffer returned). Lock-free
    /// on the caller's side: the audio callback never takes the gate.
    #[cfg(any(target_os = "macos", target_os = "ios", test))]
    pub(crate) fn notify(&self) {
        self.wake.notify_all();
    }
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
    fn wait(&self, duration: Duration) {
        let guard = self.gate.lock().unwrap();
        let _ = self
            .wake
            .wait_timeout_while(guard, duration, |_| !self.stopped())
            .unwrap();
    }
}

struct Peer {
    stream: Uuid,
    decoder: Decoder,
    buffer: playout::Buffer,
    next: Option<ExpectedPacket>,
    pending: Option<Packet>,
}
#[derive(Clone, Copy)]
struct ExpectedPacket {
    sequence: u16,
    timestamp: u32,
}
impl ExpectedPacket {
    fn distance(self, packet: &Packet) -> u16 {
        packet.sequence.wrapping_sub(self.sequence)
    }
    fn missing_frames(self, packet: &Packet) -> Option<usize> {
        let frames = packet.timestamp.wrapping_sub(self.timestamp) as usize;
        (self.distance(packet) == 1
            && (MIN_SAMPLES..=MAX_SAMPLES).contains(&frames)
            && frames.is_multiple_of(MIN_SAMPLES))
        .then_some(frames)
    }
}
impl Peer {
    fn new(stream: Uuid) -> Result<Self> {
        Ok(Self {
            stream,
            decoder: Decoder::new(Channels::Stereo, SampleRate::Hz48000)
                .map_err(|_| "Opus-Dekoder nicht verfügbar.")?,
            buffer: playout::Buffer::default(),
            next: None,
            pending: None,
        })
    }
    fn update(
        &mut self,
        packets: Vec<Packet>,
        now: Instant,
        quantum: usize,
        mut observe: impl FnMut(u32, &[f32]),
    ) -> Result<()> {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| now.saturating_duration_since(p.received) > MAX_AGE)
        {
            self.pending = None;
        }
        for packet in packets {
            if now.saturating_duration_since(packet.received) <= MAX_AGE {
                self.queue_packet(packet, &mut observe)?;
            }
        }
        // A missing packet gets time from the existing reserve only. Commit
        // the gap before it would prevent the current output quantum.
        if self.pending.as_ref().is_some_and(|packet| {
            now.saturating_duration_since(packet.received) >= REORDER_WINDOW
                || self.buffer.needs_frames(now, quantum)
        }) {
            let packet = self.pending.take().unwrap();
            self.decode_packet(packet, &mut observe)?;
        }
        Ok(())
    }
    fn queue_packet(
        &mut self,
        packet: Packet,
        observe: &mut impl FnMut(u32, &[f32]),
    ) -> Result<()> {
        if let Some(next) = self.next {
            let distance = next.distance(&packet);
            if distance >= 0x8000
                || self
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.sequence == packet.sequence)
            {
                return Ok(());
            }
            if let Some(pending) = self.pending.take() {
                if distance == 0 {
                    self.decode_packet(packet, &mut *observe)?;
                    return self.decode_packet(pending, observe);
                }
                self.decode_packet(pending, &mut *observe)?;
            }
            if self
                .next
                .is_some_and(|next| next.missing_frames(&packet).is_some())
            {
                self.pending = Some(packet);
                return Ok(());
            }
        }
        self.decode_packet(packet, observe)
    }
    fn decode_packet(
        &mut self,
        packet: Packet,
        mut observe: impl FnMut(u32, &[f32]),
    ) -> Result<()> {
        if self
            .next
            .is_some_and(|next| next.distance(&packet) >= 0x8000)
        {
            return Ok(());
        }
        let count = opusic_c::utils::get_nb_samples(&packet.bytes, SampleRate::Hz48000)
            .map_err(|_| "Opus-Paket ungültig.")?;
        if !(MIN_SAMPLES..=MAX_SAMPLES).contains(&count) {
            return Err("Opus-Paketdauer ungültig.");
        }
        let mut concealed = None;
        if let Some(next) = self.next {
            if next.distance(&packet) != 0 || packet.timestamp != next.timestamp {
                if let Some(frames) = next.missing_frames(&packet)
                    && frames <= MAX_CONCEALMENT_SAMPLES
                {
                    concealed = self
                        .decode_mono(&[], frames)
                        .ok()
                        .map(|mono| (next.timestamp, mono));
                }
                if concealed.is_none() {
                    *self = Self::new(self.stream)?;
                }
            }
        }
        let mono = self.decode_mono(&packet.bytes, count)?;
        if let Some((timestamp, concealed)) = concealed {
            self.buffer
                .push_concealed(&concealed, timestamp, packet.received);
        }
        observe(packet.timestamp, &mono);
        self.buffer
            .push_timed(&mono, packet.timestamp, packet.received, packet.sender_time);
        self.next = Some(ExpectedPacket {
            sequence: packet.sequence.wrapping_add(1),
            timestamp: packet.timestamp.wrapping_add(count as u32),
        });
        Ok(())
    }
    fn decode_mono(&mut self, data: &[u8], count: usize) -> Result<Vec<f32>> {
        let mut decoded = [0f32; MAX_SAMPLES * 2];
        let got = self
            .decoder
            .decode_float_to_slice(data, &mut decoded[..count * 2], false)
            .map_err(|_| "Opus-Paket konnte nicht dekodiert werden.")?;
        if got != count || decoded[..got * 2].iter().any(|v| !v.is_finite()) {
            return Err("Opus-Dekoderausgabe ungültig.");
        }
        // Decode always to stereo, then mean only this remote stream's channels.
        Ok(decoded[..got * 2]
            .chunks_exact(2)
            .map(|v| ((f64::from(v[0]) + f64::from(v[1])) * 0.5).clamp(-1., 1.) as f32)
            .collect())
    }
}
pub(crate) struct Mixer {
    peers: HashMap<Uuid, Peer>,
}
struct Rendered {
    samples: Vec<f32>,
    spans: Vec<port::OutputSpan>,
}
impl Mixer {
    fn new() -> Self {
        Self {
            peers: HashMap::new(),
        }
    }
    fn update(
        &mut self,
        audio: &Audio,
        batches: Vec<Batch>,
        now: Instant,
        quantum: usize,
        mut observe: impl FnMut(Uuid, u32, &[f32]),
    ) {
        self.peers.retain(|peer, current| {
            batches
                .iter()
                .any(|b| b.peer == *peer && b.stream == current.stream)
        });
        for batch in batches {
            if !self.peers.contains_key(&batch.peer) {
                match Peer::new(batch.stream) {
                    Ok(peer) => {
                        self.peers.insert(batch.peer, peer);
                    }
                    Err(_) => {
                        audio.stream_failed(batch.peer, batch.stream);
                        continue;
                    }
                }
            }
            let current = self.peers.get_mut(&batch.peer).unwrap();
            if current
                .update(batch.packets, now, quantum, |at, values| {
                    observe(batch.peer, at, values)
                })
                .is_err()
            {
                self.peers.remove(&batch.peer);
                audio.stream_failed(batch.peer, batch.stream);
            }
        }
    }
    #[cfg(test)]
    fn render(&mut self, count: usize) -> Vec<f32> {
        self.render_timed(Instant::now(), count).samples
    }
    fn render_timed(&mut self, now: Instant, count: usize) -> Rendered {
        let mut output = vec![0.; count];
        let mut voices = vec![0u8; count];
        let mut spans = Vec::with_capacity(port::PEERS);
        for (id, peer) in &mut self.peers {
            if let Some(window) = peer.buffer.mix_timed(now, &mut output, &mut voices) {
                spans.push(port::OutputSpan {
                    peer: *id,
                    stream: peer.stream,
                    frames: count,
                    first: window.first,
                    last: window.last,
                    received: window.received,
                });
            }
        }
        output
            .iter_mut()
            .zip(voices)
            .for_each(|(v, n)| *v = (*v / f32::from(n.max(1))).clamp(-1., 1.));
        Rendered {
            samples: output,
            spans,
        }
    }
}

struct Worker {
    revision: u64,
    signal: Arc<Signal>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    fn spawn(audio: Audio, revision: u64, backend: Backend) -> Result<Self> {
        let signal = Signal::new()?;
        #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios", test))]
        let signal = signal.with_owner(audio.clone(), revision);
        let signal = Arc::new(signal);
        let stopped = signal.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-playback".into())
            .spawn(move || {
                // Audio before video (Paul, 04.12.): small output buffers
                // need this worker on time. Windows uses MMCSS in its backend.
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                crate::audio_qos::interactive();
                struct Panic(Audio, u64);
                impl Drop for Panic {
                    fn drop(&mut self) {
                        if std::thread::panicking() {
                            self.0.failed(self.1, "Audioausgabethread beendet.");
                        }
                    }
                }
                let _panic = Panic(audio.clone(), revision);
                let result = (|| {
                    if !audio.current(revision) || stopped.stopped() {
                        return Ok(());
                    }
                    let mut output = backend(stopped.clone())?;
                    if !audio.current(revision) || stopped.stopped() {
                        #[cfg(any(target_os = "ios", test))]
                        if !stopped.ios_current() && audio.current(revision) {
                            return Err("iOS-Audiosession unterbrochen. Ausgabe bewusst erneut einschalten.");
                        }
                        return Ok(());
                    }
                    let mut mixer = Mixer::new();
                    let mut position = position::Timeline::default();
                    let mut last_metrics = Instant::now();
                    audio.ready_on(revision, output.name().map(clean_output_label));
                    while !stopped.stopped() && audio.current(revision) {
                        let capacity = output.capacity();
                        if output.default_route_changed(capacity.is_err())? {
                            audio.restart_output(revision);
                            break;
                        }
                        let Some(count) = capacity? else {
                            if !stopped.stopped() && audio.current(revision) {
                                return Err("Audioausgabe vorzeitig beendet.");
                            }
                            break;
                        };
                        audio.head(
                            revision,
                            position.observe(output.position(), std::time::Instant::now()),
                        );
                        if count == 0 {
                            continue;
                        }
                        if count > PCM {
                            return Err("Audioausgabepuffer zu groß.");
                        }
                        let Some(batches) = audio.take(revision) else {
                            break;
                        };
                        let now = Instant::now();
                        mixer.update(&audio, batches, now, count, |_, _, _| {});
                        let values = mixer.render_timed(now, count);
                        if last_metrics.elapsed() >= Duration::from_secs(2) {
                            last_metrics = now;
                            audio.update_buffers(revision, mixer.peers.iter().map(|(id, peer)| peer.buffer.metrics(*id)).collect());
                        }
                        if !audio.current(revision) || stopped.stopped() {
                            break;
                        }
                        if let Err(message) = output.write(&values.samples) {
                            if output.default_route_changed(true)? {
                                audio.restart_output(revision);
                                break;
                            }
                            return Err(message);
                        }
                        let completed = std::time::Instant::now();
                        position.written_at(count, values.spans.clone(), completed);
                        audio.written(revision, count, values.spans);
                    }
                    #[cfg(any(target_os = "ios", test))]
                    if !stopped.ios_current() && audio.current(revision) {
                        return Err(
                            "iOS-Audiosession unterbrochen. Ausgabe bewusst erneut einschalten.",
                        );
                    }
                    Ok(())
                })();
                if let Err(message) = result {
                    audio.failed(revision, message);
                }
            })
            .map_err(|_| "Audioausgabethread konnte nicht gestartet werden.")?;
        Ok(Self {
            revision,
            signal,
            thread: Some(thread),
        })
    }
    fn request_close(&self) {
        self.signal.stop();
    }
    fn join(&mut self) -> bool {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            let joined = thread.join().is_ok();
            #[cfg(any(target_os = "ios", test))]
            return self.signal.ios_joined(joined);
            #[cfg(not(any(target_os = "ios", test)))]
            return joined;
        }
        true
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.join();
    }
}

struct ControlState {
    closed: bool,
    /// Room sound starts on, like other call apps (desktop only; set by launch).
    start_on: bool,
    current: Option<(Uuid, Audio, Option<Admission>)>,
    #[cfg(any(target_os = "android", test))]
    output: route::Choice,
    #[cfg(any(target_os = "android", test))]
    output_label: String,
    /// Chosen Windows endpoint ID / Mac device UID and its label; None is
    /// the system default (Paul, 04.12.: the sound output must be choosable).
    #[cfg(any(windows, target_os = "macos", test))]
    desktop_output: Option<(String, String)>,
}
fn clean_output_label(text: &str) -> String {
    text.chars()
        .take(256)
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}
#[derive(Clone)]
pub(crate) struct Controls {
    state: Arc<Mutex<ControlState>>,
    changed: Arc<Notify>,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(ControlState {
                closed: false,
                start_on: false,
                current: None,
                #[cfg(any(target_os = "android", test))]
                output: route::Choice::System,
                #[cfg(any(target_os = "android", test))]
                output_label: String::new(),
                #[cfg(any(windows, target_os = "macos", test))]
                desktop_output: None,
            })),
            changed: Arc::new(Notify::new()),
        }
    }
}
impl Controls {
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn change_signal(&self) -> Arc<Notify> {
        self.changed.clone()
    }
    pub(crate) fn start_on(self) -> Self {
        self.state.lock().unwrap().start_on = true;
        self
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn select_output(&self, id: Option<&str>, label: &str) -> Result<()> {
        let choice = route::Choice::selected(id)?;
        let mut state = self.state.lock().unwrap();
        // The binding survives until the old stream's actual close/join. Even a
        // muted room must close before changing its next opening's route.
        if state.closed || state.current.is_some() {
            return Err(
                "Zum Wechseln des Audioausgangs zuerst den Raum trennen und das Beenden abwarten.",
            );
        }
        state.output = choice;
        state.output_label = if id.is_some() {
            clean_output_label(label)
        } else {
            String::new()
        };
        drop(state);
        self.changed.notify_one();
        Ok(())
    }
    #[cfg(any(target_os = "android", test))]
    fn output_choice(&self) -> route::Choice {
        self.state.lock().unwrap().output
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn output_hint(&self) -> String {
        let state = self.state.lock().unwrap();
        let choice = if state.output == route::Choice::System {
            "Android-Systemausgabe beim Einschalten".to_string()
        } else if state.output_label.trim().is_empty() {
            "Gewählter Android-Audioausgang".to_string()
        } else {
            state.output_label.clone()
        };
        format!(
            "Ausgang: {choice}. Route wird beim Einschalten geprüft. Ein erkannter Routenwechsel schaltet stumm."
        )
    }
    /// Keep a desktop choice while muted, and replace only the output when active.
    #[cfg(any(windows, target_os = "macos", test))]
    pub(crate) fn select_desktop_output(&self, chosen: Option<(&str, &str)>) -> Result<()> {
        let choice = match chosen {
            None => None,
            Some((id, _)) if id.is_empty() || id.len() > 1024 || id.chars().any(char::is_control) => {
                return Err("Audioausgang ungültig. Geräteliste neu laden.");
            }
            Some((id, label)) => Some((id.to_owned(), clean_output_label(label))),
        };
        let mut state = self.state.lock().unwrap();
        if state.closed {
            return Err("Audioausgabe ist beendet.");
        }
        let changed =
            state.desktop_output.as_ref().map(|(id, _)| id) != choice.as_ref().map(|(id, _)| id);
        state.desktop_output = choice;
        if changed && let Some((_, audio, _)) = &state.current {
            audio.restart_output(audio.state().revision);
        }
        drop(state);
        self.changed.notify_one();
        Ok(())
    }
    #[cfg(any(windows, target_os = "macos", test))]
    fn desktop_output(&self) -> Option<(String, String)> {
        self.state.lock().unwrap().desktop_output.clone()
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android"))]
    pub(crate) fn preferred_output(&self) -> Option<(String, String)> {
        #[cfg(target_os = "android")]
        {
            let state = self.state.lock().unwrap();
            state
                .output
                .requested()
                .map(|id| (format!("android-output:{id}"), state.output_label.clone()))
        }
        #[cfg(any(windows, target_os = "macos"))]
        self.desktop_output()
    }
    #[cfg(any(windows, target_os = "macos", test))]
    pub(crate) fn desktop_output_hint(&self) -> String {
        let state = self.state.lock().unwrap();
        let system = if cfg!(target_os = "macos") {
            "Mac-Systemausgang"
        } else {
            "Windows-Standardausgabe"
        };
        let chosen = match &state.desktop_output {
            None => system.to_owned(),
            Some((_, label)) if label.trim().is_empty() => "Gewählter Audioausgang".to_owned(),
            Some((_, label)) => label.clone(),
        };
        format!("Ausgang: {chosen}.")
    }
    pub(crate) fn state(&self) -> Option<port::State> {
        self.state
            .lock()
            .unwrap()
            .current
            .as_ref()
            .map(|(_, a, _)| a.state())
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn ios_granted(&self) -> bool {
        let current = {
            let state = self.state.lock().unwrap();
            (!state.closed).then(|| state.current.clone()).flatten()
        };
        current.is_some_and(|(_, audio, allowed)| {
            !audio.state().closed && allowed.as_ref().is_some_and(|allowed| allowed())
        })
    }
    pub(crate) fn toggle(&self) {
        let current = {
            let state = self.state.lock().unwrap();
            (!state.closed).then(|| state.current.clone()).flatten()
        };
        // Room admission is Rust-only and runs outside the controls mutex.
        let permitted = current
            .as_ref()
            .is_some_and(|(_, _, allowed)| allowed.as_ref().is_none_or(|allowed| allowed()));
        let state = self.state.lock().unwrap();
        if !state.closed {
            if let Some((id, audio, _)) = &state.current {
                if current.as_ref().is_some_and(|(before, _, _)| before == id) {
                    let enabled = audio.state().enabled;
                    if enabled || permitted {
                        audio.set_enabled(!enabled);
                    }
                }
            }
        }
        self.changed.notify_one();
    }
    pub(crate) fn shutdown(&self) {
        let mut state = self.state.lock().unwrap();
        state.closed = true;
        if let Some((_, audio, _)) = &state.current {
            audio.set_enabled(false);
        }
        self.changed.notify_one();
    }
    pub(crate) async fn changed(&self) {
        self.changed.notified().await;
    }
}
#[cfg(target_os = "ios")]
pub(crate) fn ios_backend() -> Backend {
    Arc::new(macos::open_ios)
}
pub(crate) fn factory(controls: Controls) -> port::Factory {
    #[cfg(any(target_os = "android", windows, target_os = "macos"))]
    let route = controls.clone();
    factory_with(
        controls,
        Arc::new(move |signal| {
            #[cfg(windows)]
            {
                windows::open(signal, route.desktop_output().map(|(id, _)| id))
            }
            #[cfg(target_os = "android")]
            {
                android::open(signal, route.output_choice())
            }
            #[cfg(target_os = "macos")]
            {
                macos::open(signal, route.desktop_output())
            }
            #[cfg(not(any(windows, target_os = "android", target_os = "macos")))]
            {
                let _ = signal;
                Err("Audioausgabe auf dieser Plattform noch nicht verfügbar.")
            }
        }),
    )
}
pub(crate) fn factory_with(controls: Controls, backend: Backend) -> port::Factory {
    factory_with_end(controls, backend, None)
}
pub(crate) struct End {
    pub(crate) allowed: Admission,
    pub(crate) report: Arc<dyn Fn(bool) + Send + Sync>,
}
/// The callback is last, after all actual output-thread joins. A panic or an
/// unconfirmed iOS queue release cannot report successful retirement.
pub(crate) fn factory_with_end(
    controls: Controls,
    backend: Backend,
    ended: Option<Arc<End>>,
) -> port::Factory {
    Arc::new(move || {
        let audio = Audio::available();
        let id = Uuid::new_v4();
        {
            let mut state = controls.state.lock().unwrap();
            if state.closed {
                audio.close();
            } else {
                // Without a separate admission (iOS/Android), sound starts on.
                if state.start_on && ended.is_none() {
                    audio.set_enabled(true);
                }
                state.current = Some((
                    id,
                    audio.clone(),
                    ended.as_ref().map(|end| end.allowed.clone()),
                ));
            }
        }
        controls.changed.notify_one();
        let controls = controls.clone();
        let backend = backend.clone();
        let ended = ended.clone();
        port::Port::spawn(audio, move |audio, mut stop| async move {
            struct Binding(Controls, Uuid);
            impl Drop for Binding {
                fn drop(&mut self) {
                    let mut s = self.0.state.lock().unwrap();
                    if s.current.as_ref().is_some_and(|(id, _, _)| *id == self.1) {
                        s.current = None;
                    }
                    self.0.changed.notify_one();
                }
            }
            let _binding = Binding(controls.clone(), id);
            let mut worker: Option<Worker> = None;
            let mut joined = true;
            loop {
                let state = audio.state();
                if *stop.borrow() || state.closed {
                    break;
                }
                if worker.as_ref().is_some_and(|w| !audio.current(w.revision)) {
                    if let Some(mut w) = worker.take() {
                        w.request_close();
                        joined &= tokio::task::spawn_blocking(move || w.join())
                            .await
                            .unwrap_or(false);
                    }
                    // Closing a driver may wait while a newer choice arrives.
                    // Read consent and revision again before any new open.
                    continue;
                }
                if state.enabled && worker.is_none() {
                    match Worker::spawn(audio.clone(), state.revision, backend.clone()) {
                        Ok(w) => worker = Some(w),
                        Err(message) => audio.failed(state.revision, message),
                    }
                }
                controls.changed.notify_one();
                tokio::select! { _ = stop.wait_for(|v| *v) => break, _ = audio.changed() => {} }
            }
            audio.close();
            if let Some(mut worker) = worker {
                worker.request_close();
                joined &= tokio::task::spawn_blocking(move || worker.join())
                    .await
                    .unwrap_or(false);
            }
            drop(_binding);
            if let Some(ended) = ended {
                (ended.report)(joined);
            }
        })
    })
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
