//! Latest-only UI bridge; images are created on the Slint event loop.
use super::{
    RemoteVideoRow, StudioWindow, VideoPeerRow, preview, preview_ui,
    video_display::{Controls, ScreenControls},
};
use localtake_native_core::{Snapshot, incoming_video::Frame};
use slint::{ComponentHandle, Model};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};
use tokio::time::Instant;
use uuid::Uuid;
pub(crate) fn bind(app: &StudioWindow, controls: Controls) {
    app.on_toggle_remote_video(move || controls.toggle());
}
pub(crate) fn bind_screen(app: &StudioWindow, controls: ScreenControls) {
    app.on_toggle_remote_screen(move || controls.toggle());
}
fn label(peers: &slint::ModelRc<VideoPeerRow>, key: &str, screen: bool) -> slint::SharedString {
    let kind = if screen { "Bildschirm" } else { "Kamera" };
    match peers.iter().find(|p| p.key == key) {
        Some(peer) => {
            let name = peer.name.trim();
            let name = if name.is_empty() { "Teilnehmer" } else { name };
            format!(
                "{name} · {kind}{}",
                if peer.connected { "" } else { " (getrennt)" }
            )
            .into()
        }
        None => format!("Teilnehmer · {kind}").into(),
    }
}
/// Frames arrive at display rate. Updating rows of an unchanged peer set in
/// place keeps the repeated tiles and their layout; only the images repaint.
fn update_rows(
    current: &slint::ModelRc<RemoteVideoRow>,
    rows: Vec<RemoteVideoRow>,
) -> Option<slint::ModelRc<RemoteVideoRow>> {
    if let Some(model) = current
        .as_any()
        .downcast_ref::<slint::VecModel<RemoteVideoRow>>()
        && model.row_count() == rows.len()
        && model
            .iter()
            .zip(&rows)
            .all(|(a, b)| a.peer_key == b.peer_key)
    {
        for (index, row) in rows.into_iter().enumerate() {
            let old = model.row_data(index).unwrap();
            if old.label != row.label
                || old.note != row.note
                || old.has_frame != row.has_frame
                || old.detail != row.detail
                || (row.has_frame && old.image != row.image)
            {
                model.set_row_data(index, row);
            }
        }
        return None;
    }
    Some(slint::ModelRc::new(slint::VecModel::from(rows)))
}
/// Signaling names can arrive before or after a frame, or change while paused.
/// Relabel by peer identity while retaining the existing Slint image handles.
pub(crate) fn participants(app: &StudioWindow, state: &Snapshot) {
    let peers: Vec<_> = state
        .participants
        .iter()
        .filter(|_| state.session_open)
        .map(|p| VideoPeerRow {
            key: p.id.to_string().into(),
            name: p.name.clone().into(),
            connected: p.connected,
        })
        .collect();
    let peers = slint::ModelRc::new(slint::VecModel::from(peers));
    let mut changed = false;
    let rows: Vec<_> = app
        .get_remote_videos()
        .iter()
        .map(|mut row| {
            let next = label(&peers, &row.peer_key, false);
            changed |= next != row.label;
            row.label = next;
            row
        })
        .collect();
    let mut screen_changed = false;
    let screens: Vec<_> = app
        .get_remote_screens()
        .iter()
        .map(|mut row| {
            let next = label(&peers, &row.peer_key, true);
            screen_changed |= next != row.label;
            row.label = next;
            row
        })
        .collect();
    app.set_video_peers(peers);
    if changed && let Some(rows) = update_rows(&app.get_remote_videos(), rows) {
        app.set_remote_videos(rows);
    }
    if screen_changed && let Some(rows) = update_rows(&app.get_remote_screens(), screens) {
        app.set_remote_screens(rows);
    }
}
pub(crate) fn render(app: &StudioWindow, controls: &Controls) {
    render_role(app, controls, false);
}
pub(crate) fn render_screen(app: &StudioWindow, controls: &ScreenControls) {
    render_role(app, controls.inner(), true);
}
struct TileImage {
    frame: Arc<Frame>,
    image: slint::Image,
    detail: slint::SharedString,
}
thread_local! {
    /// The Slint image last made from each source's picture. An unchanged
    /// (also a frozen) picture is not copied again on every UI update.
    static IMAGES: std::cell::RefCell<HashMap<(bool, Uuid), TileImage>> =
        Default::default();
}
fn image(
    screen: bool,
    peer: Uuid,
    frame: Option<&Arc<Frame>>,
) -> (slint::Image, slint::SharedString) {
    IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        let Some(frame) = frame else {
            images.remove(&(screen, peer));
            return Default::default();
        };
        if let Some(cached) = images.get(&(screen, peer))
            && Arc::ptr_eq(&cached.frame, frame)
        {
            return (cached.image.clone(), cached.detail.clone());
        }
        let image = rgb_image(&frame.rgb, frame.width, frame.height);
        let detail = delay(frame).unwrap_or_default();
        if !screen && let Some(ms) = delay_ms(frame) {
            localtake_native_core::diagnostics::received_picture(peer, ms);
        }
        images.insert(
            (screen, peer),
            TileImage {
                frame: frame.clone(),
                image: image.clone(),
                detail: detail.clone(),
            },
        );
        (image, detail)
    })
}
/// A Slint image from tightly packed RGB pixels. Skia (macOS/iOS) has no
/// 24-bit format: Slint expanded every RGB picture to RGBA with a per-byte
/// iterator on the UI thread at upload, 63 % of the MacBook Air's UI-thread
/// samples in a room (m30, symbolized sample 02.12.). There this hands over
/// RGBA filled by a tight loop; the software renderer keeps RGB.
pub(crate) fn rgb_image(rgb: &[u8], width: u32, height: u32) -> slint::Image {
    #[cfg(target_os = "macos")]
    {
        let pixels = rgb.as_chunks::<3>().0;
        if pixels.len() == width as usize * height as usize {
            // Collect the opaque pixels directly so Slint need only copy
            // them. Creating a zero-initialized Slint buffer was hot in
            // both the room and lobby profiles on PRIDE.
            let rgba: Vec<_> = pixels.iter().map(|&[r, g, b]| [r, g, b, 255]).collect();
            let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                rgba.as_flattened(),
                width,
                height,
            );
            return slint::Image::from_rgba8(buffer);
        }
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
        for (dst, src) in buffer
            .make_mut_bytes()
            .chunks_exact_mut(4)
            .zip(rgb.chunks_exact(3))
        {
            dst[..3].copy_from_slice(src);
            dst[3] = 255;
        }
        slint::Image::from_rgba8(buffer)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    slint::Image::from_rgb8(slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
        rgb, width, height,
    ))
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn macos_rgb_image_keeps_opaque_pixels_and_the_partial_buffer_fallback() {
    let full = rgb_image(&[1, 2, 3, 5, 6, 7], 2, 1).to_rgba8().unwrap();
    assert_eq!(full.as_bytes(), [1, 2, 3, 255, 5, 6, 7, 255]);

    let partial = rgb_image(&[1, 2, 3, 5], 2, 1).to_rgba8().unwrap();
    assert_eq!(partial.as_bytes(), [1, 2, 3, 255, 0, 0, 0, 0]);
}

/// Measured delay of the shown picture, for automation readers: sender
/// wall clock (RTCP) to now, and how much of it was spent locally (receive to
/// now, of which the lip-sync hold). Paul 02.12.: native felt slower than the
/// browser; this names where the time goes. Needs NTP-synced system clocks.
fn delay(frame: &Frame) -> Option<slint::SharedString> {
    let timing = frame.timing?;
    let sender = timing.sender_time?.unix_micros()?;
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_micros(),
    )
    .ok()?;
    let total = (now - sender) / 1000;
    let local = timing.received.elapsed().as_millis();
    let held = frame.presentation.map_or(0, |p| p.held.as_millis());
    // The same peer's audio: sender clock to the output read head (03.12.).
    let audio = frame
        .presentation
        .and_then(|p| p.audio_delay_us)
        .map_or(String::new(), |us| format!("; Ton {} ms", us / 1000));
    Some(format!("Verzögerung {total} ms, davon lokal {local} ms (Lippensynchron-Halt {held} ms){audio}").into())
}
/// Sender capture to now in ms against the sender's wall clock, for the host
/// diagnostics (signed: clocks differ; None without sender timing).
fn delay_ms(frame: &Frame) -> Option<i64> {
    let sender = frame.timing?.sender_time?.unix_micros()?;
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_micros(),
    )
    .ok()?;
    Some((now - sender) / 1000).filter(|ms| ms.abs() < 600_000)
}
/// Physical size of the tile each source is shown in, as conversion bound.
fn targets(app: &StudioWindow, peers: impl Iterator<Item = Uuid>, screen: bool) -> HashMap<Uuid, (u32, u32)> {
    let scale = app.window().scale_factor();
    let (big, small) = (app.get_stage_big_tile_w(), app.get_stage_small_tile_w());
    let focused = app.get_stage_focused_key();
    // Cover mode crops: a square bound keeps portrait sources sharp enough.
    let fill = app.get_stage_tile_fill() && !screen;
    peers
        .filter_map(|peer| {
            let key = format!("{}:{peer}", if screen { "s" } else { "c" });
            let width = if focused.as_str() == key { big } else { small };
            let px = (width * scale).ceil();
            (px >= 1.).then(|| {
                let w = px as u32;
                (w, if fill { w } else { (px * 9. / 16.).ceil() as u32 })
            })
            .map(|t| (peer, t))
        })
        .collect()
}
fn render_role(app: &StudioWindow, controls: &Controls, screen: bool) {
    let state = controls.state();
    if let Some(s) = &state {
        controls.set_targets(targets(app, s.rows.iter().map(|r| r.peer), screen));
    }
    let peers = app.get_video_peers();
    let available = cfg!(any(windows, target_os = "macos", target_os = "android"))
        && state.as_ref().is_some_and(|s| !s.closed);
    let enabled = state.as_ref().is_some_and(|s| s.enabled);
    let status = match (&state, screen) {
        (None, false) => "Raum öffnen, um Kamerabilder zu empfangen.",
        (None, true) => "Raum öffnen, um Bildschirmbilder zu empfangen.",
        (Some(s), false) if !s.enabled => "Kamerabilder pausiert.",
        (Some(s), true) if !s.enabled => "Bildschirmbilder pausiert.",
        _ => "H.264 Baseline bis 3840×2160 · Anzeige bis 1920×1080 und 10 Bilder/s.",
    };
    if screen {
        app.set_remote_screen_available(available);
        app.set_remote_screen_enabled(enabled);
        app.set_remote_screen_status(status.into());
    } else {
        app.set_remote_video_available(available);
        app.set_remote_video_enabled(enabled);
        app.set_remote_video_status(status.into());
    }
    let rows: Vec<_> = state
        .map(|s| {
            s.rows
                .into_iter()
                .map(|row| {
                    let frame = row.frame.as_ref();
                    let key = row.peer.to_string();
                    let (image, detail) = image(screen, row.peer, frame);
                    RemoteVideoRow {
                        label: label(&peers, &key, screen),
                        peer_key: key.into(),
                        note: if !row.error.is_empty() {
                            row.error.into()
                        } else if frame.is_some_and(|f| f.monochrome) {
                            "Farbangaben fehlen oder werden nicht unterstützt: Schwarzweißanzeige."
                                .into()
                        } else if frame.is_none() {
                            "Warte auf ein vollständiges Schlüsselbild …".into()
                        } else {
                            if screen {
                                "Letztes empfangenes Bildschirmbild"
                            } else {
                                "Letztes empfangenes Kamerabild"
                            }
                            .into()
                        },
                        has_frame: frame.is_some(),
                        image,
                        detail,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    IMAGES.with(|images| {
        images.borrow_mut().retain(|(role, peer), _| {
            *role != screen || rows.iter().any(|r| r.peer_key.as_str() == peer.to_string())
        })
    });
    if screen {
        if let Some(rows) = update_rows(&app.get_remote_screens(), rows) {
            app.set_remote_screens(rows);
        }
    } else if let Some(rows) = update_rows(&app.get_remote_videos(), rows) {
        app.set_remote_videos(rows);
    }
}
const CAMERA: u8 = 1;
const SCREEN: u8 = 2;
const PREVIEW: u8 = 4;

/// Keep a common 30 Hz phase while pictures are arriving. A late timer wake
/// does not move the next slot, so a 15 fps source remains on every other slot
/// even with other sources active. After a quiet interval, publish immediately
/// and start a fresh phase.
#[derive(Default)]
struct Cadence(Option<Instant>);

impl Cadence {
    const PERIOD: Duration = Duration::from_nanos(33_333_333);
    const TIMER_SLOP: Duration = Duration::from_millis(8);

    fn ready_at(&self, now: Instant) -> Instant {
        self.0.unwrap_or(now)
    }

    fn sent(&mut self, now: Instant) {
        let slot = self
            .0
            .filter(|&at| now.saturating_duration_since(at) <= Self::TIMER_SLOP)
            .unwrap_or(now);
        self.0 = Some(slot + Self::PERIOD);
    }
}

pub(crate) async fn forward(
    app: slint::Weak<StudioWindow>,
    camera: Controls,
    screen: ScreenControls,
    preview: preview::Hub,
) {
    let queued = Arc::new(AtomicU8::new(0));
    let mut dirty = CAMERA | SCREEN | PREVIEW;
    let mut cadence = Cadence::default();
    let timer = tokio::time::sleep(Duration::ZERO);
    tokio::pin!(timer);
    loop {
        if dirty != 0 {
            let now = Instant::now();
            let at = cadence.ready_at(now);
            if at <= now {
                // A slow event loop gets one queued callback. It reads the
                // current sources, including changes made while it was queued.
                if queued.fetch_or(dirty, Ordering::AcqRel) == 0 {
                    let pending = queued.clone();
                    let camera = camera.clone();
                    let screen = screen.clone();
                    let preview = preview.clone();
                    if app
                        .upgrade_in_event_loop(move |app| {
                            let updates = pending.swap(0, Ordering::AcqRel);
                            if updates & CAMERA != 0 {
                                render(&app, &camera);
                            }
                            if updates & SCREEN != 0 {
                                render_screen(&app, &screen);
                            }
                            if updates & PREVIEW != 0 {
                                preview_ui::render_latest(&app, &preview);
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                cadence.sent(now);
                dirty = 0;
            } else {
                timer.as_mut().reset(at);
            }
        }
        tokio::select! {
            biased;
            _ = &mut timer, if dirty != 0 => {},
            _ = camera.changed() => dirty |= CAMERA,
            _ = screen.inner().changed() => dirty |= SCREEN,
            _ = preview.changed() => dirty |= PREVIEW,
        }
    }
}

#[cfg(test)]
#[test]
fn late_wakes_keep_the_phase_and_a_missed_slot_restarts_without_a_burst() {
    let start = Instant::now();
    let mut cadence = Cadence::default();
    assert_eq!(cadence.ready_at(start), start);
    cadence.sent(start);
    let first = cadence.ready_at(start);
    assert_eq!(first - start, Cadence::PERIOD);
    cadence.sent(first + Duration::from_millis(6));
    let second = cadence.ready_at(first);
    assert_eq!(second - first, Cadence::PERIOD);
    cadence.sent(second + Duration::from_millis(2));
    assert_eq!(cadence.ready_at(second) - second, Cadence::PERIOD);

    let later = start + Duration::from_secs(5);
    assert!(cadence.ready_at(later) <= later);
    cadence.sent(later);
    assert_eq!(cadence.ready_at(later) - later, Cadence::PERIOD);
}
