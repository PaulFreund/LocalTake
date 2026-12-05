//! "Deine Quellen" in the room (Paul, 25.11.): every own source stacked, with
//! whether it is sent live or recorded only. Display only: the live camera
//! shows the own preview, the shared screen its own view, other cameras the
//! small pictures a running take taps (`preview::side`). Opens no device.
use super::{OwnSourceRow, StudioWindow, devices::Kind, preview, source_choices::Selection};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::time::Duration;

fn image(frame: &preview::Frame) -> Image {
    super::video_display_ui::rgb_image(&frame.rgb, frame.width, frame.height)
}

fn rows(app: &StudioWindow, selection: &Selection) -> Vec<OwnSourceRow> {
    let (titles, ids, live, tracks) = {
        let choices = selection.lock().unwrap();
        (
            choices.rows(),
            choices.device_ids(),
            choices.live_rows(),
            choices.track_labels(),
        )
    };
    titles
        .into_iter()
        .enumerate()
        .map(|(i, title)| {
            let kind = ids.get(i).map(|(k, _)| *k);
            let is_live = live.get(i).copied().unwrap_or(false);
            let mut row = OwnSourceRow {
                title: title.into(),
                kind: match kind {
                    Some(Kind::Camera) => 0,
                    Some(_) => 1,
                    None => 2,
                },
                live: is_live
                    && match kind {
                        Some(Kind::Camera) => app.get_live_enabled(),
                        Some(Kind::Input) => app.get_audio_enabled(),
                        _ => false,
                    },
                has_frame: false,
                image: Image::default(),
                note: Default::default(),
            };
            match kind {
                Some(Kind::Camera) if is_live => {
                    row.has_frame = app.get_preview_has_frame();
                    row.image = app.get_preview_image();
                    if !row.has_frame {
                        row.note = "Eigene Vorschau pausiert".into();
                    }
                }
                Some(Kind::Camera) => {
                    match tracks.get(i).and_then(|t| preview::side::picture(t)) {
                        Some(frame) => {
                            row.has_frame = true;
                            row.image = image(&frame);
                        }
                        None => row.note = "Bild während der Aufnahme".into(),
                    }
                }
                Some(_) => {
                    row.note = if row.live {
                        "Wird live gesendet".into()
                    } else if is_live {
                        "Live-Audio pausiert".into()
                    } else {
                        "Wird nur aufgenommen".into()
                    };
                }
                None => {
                    row.live = is_live && app.get_screen_live_enabled();
                    row.has_frame = app.get_screen_has_frame();
                    row.image = app.get_screen_image();
                    if !row.has_frame {
                        row.note = "Kein geteiltes Bild".into();
                    }
                }
            }
            row
        })
        .collect()
}

/// Refreshes the list four times a second while it is shown in a room.
pub(crate) fn bind(app: &StudioWindow, selection: Selection) -> slint::Timer {
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_show_own_sources() || !app.get_connected() {
                if app.get_own_sources().row_count() > 0 {
                    app.set_own_sources(ModelRc::new(VecModel::from(Vec::<OwnSourceRow>::new())));
                }
                return;
            }
            app.set_own_sources(ModelRc::new(VecModel::from(rows(&app, &selection))));
        },
    );
    timer
}
