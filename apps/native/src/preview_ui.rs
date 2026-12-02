//! Only the event-loop closure creates a Slint Image. One queued callback reads
//! the newest state, so stopped/replaced sources cannot revive a cached frame.
use super::{StudioWindow, preview};
use slint::ComponentHandle;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) fn bind(
    app: &StudioWindow,
    hub: preview::Hub,
    selection: super::source_choices::Selection,
) {
    let local = hub.clone();
    let weak = app.as_weak();
    app.on_choose_idle_preview(move |allowed| {
        let choices = selection.lock().unwrap();
        if allowed && !choices.has_camera() {
            if let Some(app) = weak.upgrade() {
                app.set_source_error("Zuerst eine Kamera freigeben.".into());
            }
            return;
        }
        local.set_idle_allowed(allowed);
    });
    app.on_toggle_preview(move || {
        // The latest enabled flag belongs to the preview owner, not to a stale
        // UI snapshot. The callback itself only selects the desired state.
        hub.set_enabled(!hub.enabled());
    });
}
pub(crate) fn render(app: &StudioWindow, state: &preview::State) {
    app.set_preview_enabled(state.enabled);
    app.set_preview_idle_allowed(state.idle_allowed);
    app.set_preview_label(state.label.clone().into());
    app.set_preview_has_frame(state.frame.is_some());
    app.set_preview_failed(!state.error.is_empty());
    app.set_preview_note(
        if !state.enabled {
            "Vorschau pausiert."
        } else if !state.error.is_empty() {
            &state.error
        } else if state.frame.as_ref().is_some_and(|f| f.monochrome) {
            "Farbangaben fehlen oder werden nicht unterstützt: Schwarzweißvorschau."
        } else if state.frame.is_none() {
            if state.idle_allowed {"Lokale Kamera wird vorbereitet. Bei einem Fehler Vorschau pausieren und erneut fortsetzen."}
            else {"Vorschau bei eigener lokaler Freigabe, aktiver Livekamerafreigabe oder während einer Aufnahme."}
        } else {
            ""
        }
        .into(),
    );
    app.set_preview_image(match &state.frame {
        Some(f) => slint::Image::from_rgb8(
            slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
                &f.rgb, f.width, f.height,
            ),
        ),
        None => slint::Image::default(),
    });
}
pub(crate) async fn forward(app: slint::Weak<StudioWindow>, hub: preview::Hub) {
    let queued = Arc::new(AtomicBool::new(false));
    loop {
        if !queued.swap(true, Ordering::AcqRel) {
            let latest = hub.clone();
            let pending = queued.clone();
            if let Err(error) = app.upgrade_in_event_loop(move |app| {
                pending.store(false, Ordering::Release);
                // Later frames are computed at the shown physical size.
                let scale = app.window().scale_factor();
                latest.set_target(
                    (app.get_preview_target_width() * scale).ceil() as u32,
                    (app.get_preview_target_height() * scale).ceil() as u32,
                );
                render(&app, &latest.snapshot());
            }) {
                eprintln!("Vorschau-UI nicht erreichbar: {error}");
                return;
            }
        }
        hub.changed().await;
        super::video_display_ui::frame_tick().await;
    }
}
