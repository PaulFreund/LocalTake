//! Latest-only UI bridge; images are created on the Slint event loop.
use super::{
    RemoteVideoRow, StudioWindow, VideoPeerRow,
    video_display::{Controls, ScreenControls},
};
use localtake_native_core::Snapshot;
use slint::Model;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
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
fn render_role(app: &StudioWindow, controls: &Controls, screen: bool) {
    let state = controls.state();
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
                        image: frame
                            .map(|f| {
                                slint::Image::from_rgb8(
                                    slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
                                        &f.rgb, f.width, f.height,
                                    ),
                                )
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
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
    }
}
