use super::{StudioWindow, playback::Controls};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
pub(crate) fn bind(app: &StudioWindow, controls: Controls) {
    #[cfg(target_os = "android")]
    app.set_playback_device_hint(controls.output_hint().into());
    #[cfg(any(windows, target_os = "macos"))]
    app.set_playback_device_hint(controls.desktop_output_hint().into());
    #[cfg(not(any(target_os = "android", windows, target_os = "macos")))]
    app.set_playback_device_hint(
        if cfg!(windows) {
            "Windows-Standardausgabe"
        } else if cfg!(target_os = "macos") {
            "Ausgabe über den Mac-Systemausgang. Ein erkannter Gerätewechsel schaltet stumm."
        } else if cfg!(target_os = "android") {
            "Ausgabe über die Android-Standardausgabe für Medien."
        } else {
            "Audioausgabe auf dieser Plattform noch nicht verfügbar."
        }
        .into(),
    );
    app.on_toggle_playback(move || controls.toggle());
}
pub(crate) fn render(app: &StudioWindow, controls: &Controls) {
    if app.get_ios_audio_candidate() {
        app.invoke_ios_audio_selection_changed();
        app.set_playback_device_hint("iOS-Systemausgabe beim Einschalten. Routenwechsel schaltet stumm; danach erneut einschalten.".into());
    }
    #[cfg(target_os = "android")]
    app.set_playback_device_hint(controls.output_hint().into());
    #[cfg(any(windows, target_os = "macos"))]
    if !app.get_ios_audio_candidate() {
        app.set_playback_device_hint(controls.desktop_output_hint().into());
    }
    let state = controls.state();
    #[cfg(any(windows, target_os = "macos", target_os = "android"))]
    {
        let explicit = state.as_ref().filter(|s| s.ready).and_then(|s| {
            controls
                .preferred_output()
                .map(|(_, label)| s.output_name.clone().unwrap_or(label))
        });
        localtake_native_core::diagnostics::set_output(explicit.as_deref());
    }
    let available = if app.get_ios_audio_candidate() {
        #[cfg(any(target_os = "ios", test))]
        let granted = controls.ios_granted();
        #[cfg(not(any(target_os = "ios", test)))]
        let granted = false;
        granted && app.get_source_choice_locked()
    } else {
        cfg!(any(windows, target_os = "android", target_os = "macos"))
    };
    app.set_playback_available(available && state.as_ref().is_some_and(|s| !s.closed));
    app.set_playback_enabled(state.as_ref().is_some_and(|s| s.enabled));
    app.set_playback_status(match state {
        None => "Raum öffnen, um Audioempfang zu nutzen.".into(),
        Some(s) if !s.error.is_empty() => s.error.into(),
        Some(s) if s.ready => {
            let name = s
                .output_name
                .as_deref()
                .filter(|name| !name.trim().is_empty());
            let route = match name {
                Some(name) => format!(
                    "Audioausgabe aktiv über {name} · {} Audioquellen im Raum.",
                    s.peers
                ),
                None => format!("Audioausgabe aktiv · {} Audioquellen im Raum.", s.peers),
            };
            let clock = if s.head.as_ref().and_then(|h| h.device.as_ref())
                .is_some_and(|d| d.continuous && !d.sources.is_empty()) {
                "Bild und Ton haben einen gemeinsamen Zeitbezug."
            } else {
                "Gerätezeit für Bild-Ton-Abgleich fehlt."
            };
            let buffers = s.buffers.iter().enumerate().map(|(index, b)| {
                format!("Quelle {} · {:.0}/{:.0} ms im Puffer · {} Unterläufe · {:.0} ms verdeckt{}",
                    index + 1, b.queued_frames as f64 / 48., b.target_frames as f64 / 48.,
                    b.underruns, b.concealed_frames as f64 / 48.,
                    b.last_recovery.map(|elapsed| format!(" · Erholung {} ms", elapsed.as_millis())).unwrap_or_default())
            }).collect::<Vec<_>>().join("\n");
            format!("{route}\n{clock}\n{buffers}").trim().into()
        }
        Some(s) if s.enabled => "Audioausgabe wird geöffnet …".into(),
        _ => "Raumaudio stumm. Ausgabe wird erst nach deinem Einschalten geöffnet.".into(),
    });
}
pub(crate) async fn forward(app: slint::Weak<StudioWindow>, controls: Controls) {
    let queued = Arc::new(AtomicBool::new(false));
    loop {
        if !queued.swap(true, Ordering::AcqRel) {
            let latest = controls.clone();
            let pending = queued.clone();
            if app
                .upgrade_in_event_loop(move |app| {
                    pending.store(false, Ordering::Release);
                    render(&app, &latest);
                })
                .is_err()
            {
                return;
            }
        }
        controls.changed().await;
    }
}
