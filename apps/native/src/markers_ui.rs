//! Take markers A/B/C (Paul 04.12.): buttons and shortcuts that mark the
//! running take for everyone. Defaults: A "Schnitt" on S, B "Interessant" on
//! I, C optional and off. Names and shortcuts are per device (profile file
//! `markers.json`); the coordinator stamps the room-clock time and every
//! recording participant stores the marker with its originals.
use super::{Command, MarkerButton, StudioWindow};
use localtake_native_core::marker_settings::{
    KINDS, MarkerSetting, MarkerSettings, load, match_key, save,
};
use localtake_native_core::{Snapshot, TakeMarker};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::path::PathBuf;
use tokio::sync::mpsc;

fn show(app: &StudioWindow, settings: &MarkerSettings) {
    let strings = |f: &dyn Fn(&MarkerSetting) -> String| -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(
            settings.markers.iter().map(|m| SharedString::from(f(m))).collect::<Vec<_>>(),
        ))
    };
    app.set_marker_names(strings(&|m| m.name.clone()));
    app.set_marker_keys(strings(&|m| m.key.clone()));
    app.set_marker_c_enabled(settings.c_enabled);
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
/// "0:12 Schnitt · 1:05 Interessant", names as set by each marker's author.
pub(crate) fn summary(markers: &[TakeMarker]) -> String {
    let mut sorted: Vec<&TakeMarker> = markers.iter().collect();
    sorted.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    sorted
        .iter()
        .map(|m| {
            let name = if m.name.is_empty() { format!("Marker {}", m.kind) } else { m.name.clone() };
            format!("{} {name}", clock(m.seconds))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Live take: the count per kind and the list so far.
pub(crate) fn render(app: &StudioWindow, state: &Snapshot) {
    let take = state
        .room_take
        .as_ref()
        .filter(|t| matches!(t.phase.as_str(), "recording" | "stopping"));
    let markers = take.map_or(&[][..], |t| t.markers.as_slice());
    let counts: Vec<i32> = KINDS
        .iter()
        .map(|k| markers.iter().filter(|m| m.kind.starts_with(*k)).count() as i32)
        .collect();
    if app.get_marker_counts().iter().ne(counts.iter().copied()) {
        app.set_marker_counts(ModelRc::new(VecModel::from(counts.clone())));
    }
    let (names, keys) = (app.get_marker_names(), app.get_marker_keys());
    let buttons: Vec<MarkerButton> = (0..3)
        .filter(|&i| i < 2 || app.get_marker_c_enabled())
        .map(|i| MarkerButton {
            index: i as i32,
            label: names.row_data(i).unwrap_or_default(),
            key: keys.row_data(i).unwrap_or_default(),
            count: counts[i],
        })
        .collect();
    if app.get_marker_buttons().iter().ne(buttons.iter().cloned()) {
        app.set_marker_buttons(ModelRc::new(VecModel::from(buttons)));
    }
    let text = summary(markers);
    if app.get_take_markers() != text.as_str() {
        app.set_take_markers(text.into());
    }
}

pub(crate) fn bind(app: &StudioWindow, sender: mpsc::Sender<Command>, profile: PathBuf) {
    let settings = std::rc::Rc::new(std::cell::RefCell::new(load(&profile)));
    show(app, &settings.borrow());
    let mark = {
        let (weak, tx, settings) = (app.as_weak(), sender, settings.clone());
        move |index: usize| -> bool {
            let Some(app) = weak.upgrade() else { return false };
            let settings = settings.borrow();
            if index > 2 || !settings.enabled(index) || app.get_recording_phase() != 2 {
                return false;
            }
            super::submit(
                &weak,
                &tx,
                Command::Marker {
                    kind: KINDS[index],
                    name: settings.markers[index].name.clone(),
                },
                false,
            );
            drop(app);
            true
        }
    };
    let mark = std::rc::Rc::new(mark);
    {
        let mark = mark.clone();
        app.on_mark(move |index| {
            if let Ok(index) = usize::try_from(index) {
                mark(index);
            }
        });
    }
    {
        let (mark, settings) = (mark.clone(), settings.clone());
        app.on_marker_key(move |text, ctrl, alt, shift| {
            let index = match_key(&settings.borrow(), text.as_str(), ctrl, alt, shift);
            index.is_some_and(|i| mark(i))
        });
    }
    let weak = app.as_weak();
    app.on_save_markers(move |an, ak, bn, bk, cn, ck, c_enabled| {
        let Some(app) = weak.upgrade() else { return };
        let m = |name: SharedString, key: SharedString| MarkerSetting {
            name: name.to_string(),
            key: key.to_string(),
        };
        let candidate = MarkerSettings {
            markers: [m(an, ak), m(bn, bk), m(cn, ck)],
            c_enabled,
        };
        match candidate.validated().and_then(|valid| save(&profile, &valid).map(|_| valid)) {
            Ok(valid) => {
                show(&app, &valid);
                *settings.borrow_mut() = valid;
                app.set_marker_error("".into());
            }
            Err(error) => app.set_marker_error(error.into()),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_sorts_and_formats_times() {
        let m = |kind: &str, name: &str, seconds: f64| TakeMarker {
            id: uuid::Uuid::new_v4(),
            kind: kind.into(),
            name: name.into(),
            seconds,
            by: uuid::Uuid::new_v4(),
        };
        assert_eq!(
            summary(&[m("B", "Interessant", 65.4), m("A", "Schnitt", 12.0), m("C", "", 3725.0)]),
            "0:12 Schnitt · 1:05 Interessant · 1:02:05 Marker C"
        );
    }
}
