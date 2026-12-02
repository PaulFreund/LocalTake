//! Latest-only UI bridge; images are created on the Slint event loop.
use super::{
    RemoteVideoRow, StudioWindow, VideoPeerRow,
    video_display::{Controls, ScreenControls},
};
use localtake_native_core::{Snapshot, incoming_video::Frame};
use slint::{ComponentHandle, Model};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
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
            model.set_row_data(index, row);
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
thread_local! {
    /// The Slint image last made from each source's picture. An unchanged
    /// (also a frozen) picture is not copied again on every UI update.
    static IMAGES: std::cell::RefCell<HashMap<(bool, Uuid), (Arc<Frame>, slint::Image)>> =
        Default::default();
}
fn image(screen: bool, peer: Uuid, frame: Option<&Arc<Frame>>) -> slint::Image {
    IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        let Some(frame) = frame else {
            images.remove(&(screen, peer));
            return slint::Image::default();
        };
        if let Some((cached, image)) = images.get(&(screen, peer))
            && Arc::ptr_eq(cached, frame)
        {
            return image.clone();
        }
        let image = rgb_image(&frame.rgb, frame.width, frame.height);
        images.insert((screen, peer), (frame.clone(), image.clone()));
        image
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
    Some(format!("Verzögerung {total} ms, davon lokal {local} ms (Lippensynchron-Halt {held} ms)").into())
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
                        image: image(screen, row.peer, frame),
                        detail: frame.and_then(|f| delay(f)).unwrap_or_default(),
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
pub(crate) async fn forward(app: slint::Weak<StudioWindow>, controls: Controls) {
    forward_role(app, controls, false).await;
}
pub(crate) async fn forward_screen(app: slint::Weak<StudioWindow>, controls: ScreenControls) {
    forward_role(app, controls.inner().clone(), true).await;
}
async fn forward_role(app: slint::Weak<StudioWindow>, controls: Controls, screen: bool) {
    let queued = Arc::new(AtomicBool::new(false));
    loop {
        if !queued.swap(true, Ordering::AcqRel) {
            let latest = controls.clone();
            let pending = queued.clone();
            if app
                .upgrade_in_event_loop(move |app| {
                    pending.store(false, Ordering::Release);
                    render_role(&app, &latest, screen);
                })
                .is_err()
            {
                return;
            }
        }
        controls.changed().await;
        frame_tick().await;
    }
}
/// Picture updates of all sources (remote cameras, screens, own preview) are
/// handed to the UI on one shared 30 Hz grid, so they coalesce into a single
/// window render instead of one per source frame. Two 30 fps cameras out of
/// phase caused up to 60 full scene renders per second; on the MacBook Air
/// that kept the UI thread at ~50 % (Paul 02.12., sampled in a room).
/// The first update after a quiet slot goes out at once (no added latency);
/// updates inside the following 33 ms join the next shared slot.
pub(crate) async fn frame_tick() {
    use std::sync::atomic::AtomicU64;
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static NEXT_US: AtomicU64 = AtomicU64::new(0);
    const PERIOD_US: u64 = 33_333;
    let origin = *ORIGIN.get_or_init(std::time::Instant::now);
    loop {
        let now = origin.elapsed().as_micros() as u64;
        let slot = NEXT_US.load(Ordering::Acquire);
        if now < slot {
            tokio::time::sleep_until((origin + std::time::Duration::from_micros(slot)).into())
                .await;
            // This slot is now taken; later arrivals wait for the next one.
            let _ = NEXT_US.compare_exchange(
                slot,
                slot + PERIOD_US,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            return;
        }
        if NEXT_US
            .compare_exchange(slot, now + PERIOD_US, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return;
        }
    }
}
