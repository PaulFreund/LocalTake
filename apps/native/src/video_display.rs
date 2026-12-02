//! Bounded remote Camera and Screen decoder owners, joined by the room media port.
//! Neither a capture source, original archive nor a render device is opened.
use localtake_native_core::{
    incoming_video::{self as port, Frame, Video},
    playback,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;
use uuid::Uuid;
#[cfg(any(target_os = "android", test))]
#[path = "video_display_android.rs"]
mod android;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
#[path = "video_display_h264.rs"]
mod h264;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[path = "video_display_macos.rs"]
mod macos;
#[path = "video_display_schedule.rs"]
mod schedule;
// Windows since 27.11.; Android since 02.12. (no Mac picture on Android);
// macOS/iOS since 02.12. evening (Windows pictures held ~417 ms on the Mac).
#[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
#[path = "video_display_sps.rs"]
mod sps;
#[path = "video_display_timing.rs"]
mod timing;
#[cfg(any(
    windows,
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    test
))]
#[path = "video_display_vui.rs"]
mod vui;
#[cfg(windows)]
#[path = "video_display_windows.rs"]
mod windows;
pub(crate) type Result<T> = std::result::Result<T, &'static str>;
/// Average spacing of RGB conversions per source (at most ~30/s). One interval
/// of credit lets a picture that arrives early through, so network jitter does
/// not halve a 30 fps camera; faster sources are thinned.
const DISPLAY_INTERVAL: Duration = Duration::from_millis(33);
/// Decoder failures of one source within this window before its stream is
/// shown as failed; fewer are recovered at the next keyframe.
const FAILURE_LIMIT: u32 = 3;
const FAILURE_WINDOW: Duration = Duration::from_secs(10);
pub(crate) trait Decoder {
    fn decode(&mut self, unit: &port::Unit, display: bool) -> Result<Option<Frame>>;
    fn needs_poll(&self) -> bool {
        false
    }
    fn poll(&mut self, _display: bool) -> Result<Option<Frame>> {
        Ok(None)
    }
}
pub(crate) type Backend = Arc<dyn Fn() -> Result<Box<dyn Decoder>> + Send + Sync>;
#[derive(Default)]
struct ControlState {
    closed: bool,
    current: Option<(Uuid, Video)>,
}
/// Largest RGB size per source, from the tile it is shown in (physical px).
/// Absent sources use the full display bound.
pub(crate) type Targets = Arc<Mutex<HashMap<Uuid, (u32, u32)>>>;
thread_local! {
    static TARGET: std::cell::Cell<(u32, u32)> =
        const { std::cell::Cell::new((port::DISPLAY_WIDTH, port::DISPLAY_HEIGHT)) };
}
/// The bound for the picture the decoder owner is converting right now. Set
/// by `run` before each decode/poll on the same thread.
pub(crate) fn display_target() -> (u32, u32) {
    TARGET.with(|t| t.get())
}
fn bounded_target(target: Option<(u32, u32)>) -> (u32, u32) {
    match target {
        Some((w, h)) if w > 0 && h > 0 => (
            w.clamp(160, port::DISPLAY_WIDTH),
            h.clamp(90, port::DISPLAY_HEIGHT),
        ),
        _ => (port::DISPLAY_WIDTH, port::DISPLAY_HEIGHT),
    }
}
#[derive(Clone, Default)]
pub(crate) struct Controls {
    state: Arc<Mutex<ControlState>>,
    changed: Arc<Notify>,
    targets: Targets,
}
impl Controls {
    /// Shown tile sizes per source; later conversions use them as bound.
    pub(crate) fn set_targets(&self, targets: HashMap<Uuid, (u32, u32)>) {
        *self.targets.lock().unwrap() = targets;
    }
    pub(crate) fn state(&self) -> Option<port::State> {
        self.state
            .lock()
            .unwrap()
            .current
            .as_ref()
            .map(|(_, v)| v.state())
    }
    pub(crate) fn toggle(&self) {
        let state = self.state.lock().unwrap();
        if !state.closed {
            if let Some((_, v)) = &state.current {
                v.set_enabled(!v.state().enabled);
            }
        }
        self.changed.notify_one();
    }
    pub(crate) fn shutdown(&self) {
        let mut state = self.state.lock().unwrap();
        state.closed = true;
        if let Some((_, v)) = &state.current {
            v.set_enabled(false);
        }
        self.changed.notify_one();
    }
    pub(crate) async fn changed(&self) {
        self.changed.notified().await;
    }
}
pub(crate) fn attach(audio: playback::Factory, controls: Controls) -> playback::Factory {
    attach_with(audio, controls, backend())
}
pub(crate) fn backend() -> Backend {
    Arc::new(|| {
        #[cfg(windows)]
        {
            Ok(Box::new(windows::Decoder::new()?))
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            Ok(Box::new(macos::native::Decoder::new()))
        }
        #[cfg(target_os = "android")]
        {
            Ok(Box::new(android::native::Decoder::new()))
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "ios", target_os = "android")))]
        {
            Err("Videoempfang auf dieser Plattform noch nicht verfügbar.")
        }
    })
}
pub(crate) fn attach_with(
    audio: playback::Factory,
    controls: Controls,
    backend: Backend,
) -> playback::Factory {
    Arc::new(move || {
        let video = if cfg!(any(
            windows,
            target_os = "macos",
            target_os = "ios",
            target_os = "android"
        )) {
            Video::available()
        } else {
            Video::default()
        };
        let id = Uuid::new_v4();
        {
            let mut state = controls.state.lock().unwrap();
            if state.closed {
                video.close();
            } else {
                state.current = Some((id, video.clone()));
            }
        }
        controls.changed.notify_one();
        let controls = controls.clone();
        let backend = backend.clone();
        let port = audio();
        let output = port.audio.clone();
        port.with_video(video, move |video, stop| {
            bind_decoder(video, controls, id, output, backend, stop)
        })
    })
}
#[derive(Clone, Default)]
pub(crate) struct ScreenControls(Controls);
impl ScreenControls {
    #[cfg(test)]
    pub(crate) fn state(&self) -> Option<port::State> {
        self.0.state()
    }
    pub(crate) fn toggle(&self) {
        self.0.toggle();
    }
    pub(crate) fn shutdown(&self) {
        self.0.shutdown();
    }
    pub(crate) fn inner(&self) -> &Controls {
        &self.0
    }
}
pub(crate) fn attach_screen(
    audio: playback::Factory,
    controls: ScreenControls,
) -> playback::Factory {
    attach_screen_with(audio, controls, backend())
}
pub(crate) fn attach_screen_with(
    audio: playback::Factory,
    controls: ScreenControls,
    backend: Backend,
) -> playback::Factory {
    Arc::new(move || {
        let screen = if cfg!(any(
            windows,
            target_os = "macos",
            target_os = "ios",
            target_os = "android"
        )) {
            localtake_native_core::incoming_screen::Screen::available()
        } else {
            Default::default()
        };
        let id = Uuid::new_v4();
        {
            let mut state = controls.0.state.lock().unwrap();
            if state.closed {
                screen.close();
            } else {
                state.current = Some((id, (*screen).clone()));
            }
        }
        controls.0.changed.notify_one();
        let controls = controls.0.clone();
        let backend = backend.clone();
        let port = audio();
        let output = port.audio.clone();
        port.with_screen(screen, move |screen, stop| {
            bind_decoder((*screen).clone(), controls, id, output, backend, stop)
        })
    })
}
async fn bind_decoder(
    video: Video,
    controls: Controls,
    id: Uuid,
    output: playback::Audio,
    backend: Backend,
    mut stop: tokio::sync::watch::Receiver<bool>,
) {
    struct Binding(Controls, Uuid);
    impl Drop for Binding {
        fn drop(&mut self) {
            let mut state = self.0.state.lock().unwrap();
            if state.current.as_ref().is_some_and(|(id, _)| *id == self.1) {
                state.current = None;
            }
            self.0.changed.notify_one();
        }
    }
    let _binding = Binding(controls.clone(), id);
    let worker_video = video.clone();
    let targets = controls.targets.clone();
    let mut worker =
        tokio::task::spawn_blocking(move || run(worker_video, output, backend, targets));
    tokio::select! {
        result = &mut worker => { result.expect("video decoder owner panicked"); return; }
        _ = stop.wait_for(|v| *v) => {},
        _ = async { loop { controls.changed.notify_one(); video.changed().await; if video.state().closed { break; } } } => {},
    }
    video.close();
    worker.await.expect("video decoder close unconfirmed");
}

struct Peer {
    stream: Uuid,
    epoch: u64,
    /// SPS and PPS NAL units of the keyframe this decoder was opened with.
    params: Vec<u8>,
    decoder: Box<dyn Decoder>,
}
/// The SPS (7) and PPS (8) NAL units of an Annex B access unit, each with a
/// length prefix, in order. Empty when the unit carries none.
fn parameter_sets(bytes: &[u8]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if bytes[i] == 0 && bytes[i + 1] == 0 && bytes[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (n, &(_, begin)) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(bytes.len(), |&(at, _)| at);
        // A four-byte start code leaves one zero before the next three-byte one.
        while end > begin && bytes[end - 1] == 0 && starts.get(n + 1).is_some() {
            end -= 1;
        }
        if let Some(&header) = bytes.get(begin)
            && matches!(header & 0x1f, 7 | 8)
        {
            out.extend_from_slice(&((end - begin) as u32).to_be_bytes());
            out.extend_from_slice(&bytes[begin..end]);
        }
    }
    out
}
fn run(video: Video, audio: playback::Audio, backend: Backend, targets: Targets) {
    let mut peers = HashMap::<Uuid, Peer>::new();
    // RGB conversion pacing belongs to the source, not a disposable decoder
    // or a pending presentation. Reference decoding continues while waiting.
    let mut displayed = HashMap::<Uuid, (Uuid, Instant)>::new();
    let mut pending = schedule::Pending::default();
    // Recent decoder failures per source: (stream, count, first in window).
    let mut failures = HashMap::<Uuid, (Uuid, u32, Instant)>::new();
    let mut revision = None;
    loop {
        let state = video.state();
        if state.closed {
            return;
        }
        if revision != Some(state.revision) {
            peers.clear();
            displayed.clear();
            failures.clear();
            pending = Default::default();
            revision = Some(state.revision);
        }
        let Some(batches) = video.take(state.revision) else {
            peers.clear();
            pending = Default::default();
            video.wait();
            continue;
        };
        peers.retain(|id, p| {
            batches
                .iter()
                .any(|b| b.peer == *id && b.stream == p.stream && b.epoch == p.epoch)
        });
        displayed
            .retain(|id, (stream, _)| batches.iter().any(|b| b.peer == *id && b.stream == *stream));
        pending.retain(&batches);
        pending.present(&video, &audio, state.revision);
        let mut work = false;
        for batch in batches {
            let unit = batch.unit;
            if unit.is_none()
                && !peers
                    .get(&batch.peer)
                    .is_some_and(|p| p.decoder.needs_poll())
            {
                continue;
            }
            work |= unit.is_some();
            let target = bounded_target(targets.lock().unwrap().get(&batch.peer).copied());
            TARGET.with(|t| t.set(target));
            if unit
                .as_ref()
                .is_some_and(|u| u.received.elapsed() > Duration::from_millis(250))
            {
                #[cfg(all(target_os = "android", debug_assertions))]
                super::android_platform::audio_diagnostic(&format!(
                    "display unit too old: {:?}",
                    unit.as_ref().map(|u| u.received.elapsed())
                ));
                peers.remove(&batch.peer);
                pending.remove(batch.peer);
                video.reset_stream(batch.peer, batch.stream, state.revision, batch.epoch, None);
                continue;
            }
            let result = (|| {
                // A periodic keyframe with the same parameter sets continues
                // the existing decoder (Astra 02.12.: every keyframe created a
                // new one; on Android each restart waited for a fresh codec).
                // New parameters still open a new decoder.
                let params = unit.as_ref().filter(|u| u.key).map(|u| parameter_sets(&u.bytes));
                if let Some(params) = &params
                    && peers
                        .get(&batch.peer)
                        .is_none_or(|p| params.is_empty() || p.params != *params)
                {
                    peers.remove(&batch.peer);
                }
                if !peers.contains_key(&batch.peer) {
                    if unit.as_ref().is_none_or(|u| !u.key) {
                        video.reset_stream(
                            batch.peer,
                            batch.stream,
                            state.revision,
                            batch.epoch,
                            None,
                        );
                        return Ok(false);
                    }
                    peers.insert(
                        batch.peer,
                        Peer {
                            stream: batch.stream,
                            epoch: batch.epoch,
                            params: params.clone().unwrap_or_default(),
                            decoder: backend()?,
                        },
                    );
                }
                let peer = peers.get_mut(&batch.peer).unwrap();
                // Up to ~30 pictures/s per source (B42; was 10/s from the
                // 320x180 thumbnail era), queued for their lip-sync release.
                let display = pending.has_room(batch.peer)
                    && displayed
                        .get(&batch.peer)
                        .is_none_or(|(_, next)| Instant::now() + DISPLAY_INTERVAL >= *next);
                let frame = match unit.as_ref() {
                    Some(unit) => peer.decoder.decode(unit, display)?,
                    None => peer.decoder.poll(display)?,
                };
                let produced = frame.is_some();
                if let Some(frame) = frame {
                    if display {
                        // The popped unit is no longer needed; only its source
                        // identity is used to fence this bounded picture slot.
                        pending.insert(
                            &port::Batch {
                                peer: batch.peer,
                                stream: batch.stream,
                                epoch: batch.epoch,
                                unit: None,
                            },
                            frame,
                        );
                        let now = Instant::now();
                        let next = displayed
                            .get(&batch.peer)
                            .map_or(now, |(_, next)| (*next).max(now));
                        displayed.insert(batch.peer, (batch.stream, next + DISPLAY_INTERVAL));
                    }
                }
                Ok(produced)
            })();
            match result {
                Ok(true) => {
                    failures.remove(&batch.peer);
                }
                Ok(false) => {}
                Err(message) => {
                    #[cfg(all(target_os = "android", debug_assertions))]
                    super::android_platform::audio_diagnostic(&format!("display decoder failed: {message}"));
                    peers.remove(&batch.peer);
                    pending.remove(batch.peer);
                    // A single decoder failure (late output, a refused input,
                    // a resolution ramp) reopens the decoder at the next
                    // keyframe and keeps the last picture frozen; only
                    // repeated failures without any picture end the stream
                    // with its message (Paul, 02.12.: Android stayed dead).
                    let now = Instant::now();
                    let entry = failures.entry(batch.peer).or_insert((batch.stream, 0, now));
                    if entry.0 != batch.stream || now.duration_since(entry.2) > FAILURE_WINDOW {
                        *entry = (batch.stream, 0, now);
                    }
                    entry.1 += 1;
                    let fatal = entry.1 >= FAILURE_LIMIT;
                    video.reset_stream(
                        batch.peer,
                        batch.stream,
                        state.revision,
                        batch.epoch,
                        fatal.then_some(message),
                    );
                }
            }
        }
        pending.present(&video, &audio, state.revision);
        if !work {
            if pending.is_empty() && !peers.values().any(|p| p.decoder.needs_poll()) {
                video.wait();
            } else {
                video.wait_for(Duration::from_millis(10));
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/windows-screen-live/receive_tests.rs"]
mod screen_tests;
#[cfg(test)]
#[path = "video_display_tests.rs"]
mod tests;
#[cfg(all(test, any(windows, target_os = "macos")))]
#[path = "../../../tests/native-video-room/worker_tests.rs"]
mod worker_tests;
