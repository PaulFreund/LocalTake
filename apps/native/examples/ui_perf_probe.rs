// Actual Winit/software window, compiled studio UI and production render
// bindings. Measures repaint, scroll and remote-frame update cost in a
// synthetic four-person room. No network, capture, decode or audio output.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use frontend::StudioWindow;
// Windows display modules resolve this through the crate root.
#[allow(unused_imports)]
use frontend::video_source;
use localtake_native_core::{ChatLine, Peer, Quality, RoomEntry, Snapshot};
use slint::{ComponentHandle, Model};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn publish_video(
    video: &localtake_native_core::incoming_video::Video,
    sources: &[localtake_native_core::incoming_video::Source],
    shade: u8,
) {
    let revision = video.state().revision;
    for s in sources {
        assert!(s.submit(
            revision,
            localtake_native_core::incoming_video::Unit {
                timestamp: 0,
                sender_time: None,
                key: true,
                received: Instant::now(),
                bytes: vec![1]
            }
        ));
    }
    for (i, b) in video.take(revision).unwrap().into_iter().enumerate() {
        let mut color = [40, 40, 40];
        color[i % 3] = shade;
        video.publish(
            b.peer,
            b.stream,
            revision,
            b.epoch,
            localtake_native_core::incoming_video::Frame {
                width: 320,
                height: 180,
                rgb: color.repeat(320 * 180),
                monochrome: false,
                timing: None,
                presentation: None,
            },
        );
    }
}

fn stats(mut samples: Vec<Duration>) -> serde_json::Value {
    samples.sort();
    let ms = |d: Duration| (d.as_secs_f64() * 1e5).round() / 100.;
    serde_json::json!({
        "samples": samples.len(),
        "medianMs": ms(samples[samples.len() / 2]),
        "p90Ms": ms(samples[samples.len() * 9 / 10]),
        "maxMs": ms(*samples.last().unwrap()),
    })
}

// The only view-specific step; the legacy single page has nothing to select.
fn setup_page(app: &StudioWindow) {
    app.set_page(1);
}

fn save(window: &slint::Window, path: &std::path::Path) {
    let pixels = window.take_snapshot().expect("native window snapshot");
    image::save_buffer(
        path,
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )
    .expect("save probe image");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let output = PathBuf::from(args.next().ok_or("provide output directory")?);
    let label = args
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "probe".into());
    std::fs::create_dir_all(&output)?;
    let app = StudioWindow::new()?;
    app.window().set_size(slint::LogicalSize::new(1100., 820.));
    let me = uuid::Uuid::new_v4();
    let video = frontend::video_display::Controls::default();
    let playback = frontend::playback::Controls::default();
    frontend::video_display_ui::bind(&app, video.clone());
    frontend::playback_ui::bind(&app, playback.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let port = {
        let _entered = runtime.enter();
        frontend::video_display::attach_with(
            frontend::playback::factory_with(
                playback.clone(),
                std::sync::Arc::new(|_| panic!("probe must never open an output")),
            ),
            video.clone(),
            std::sync::Arc::new(|| panic!("probe must never decode")),
        )()
    };
    let ids: Vec<_> = (0..3).map(|_| uuid::Uuid::new_v4()).collect();
    let port = std::rc::Rc::new(port);
    let sources: std::rc::Rc<Vec<_>> = std::rc::Rc::new(
        ids.iter()
            .map(|id| port.video.source(*id).unwrap())
            .collect(),
    );
    let peer = |id, name: &str, role: &str| Peer {
        id,
        name: name.into(),
        role: role.into(),
        connected: true,
        connection_id: None,
        ready: true,
        archive_ready: true,
        recording: None,
    };
    let server = "https://studio.example";
    let room = uuid::Uuid::new_v4();
    let snapshot = Snapshot {
        session_open: true,
        connected: true,
        status: "Verbunden.".into(),
        active: Some(RoomEntry {
            key: "probe".into(),
            name: "Probe".into(),
            server: server.into(),
            room_id: room,
        }),
        saved_rooms: (0..4)
            .map(|i| RoomEntry {
                key: format!("room-{i}"),
                name: format!("Gespeicherter Raum {i}"),
                server: server.into(),
                room_id: uuid::Uuid::new_v4(),
            })
            .collect(),
        participant_id: Some(me),
        participants: [peer(me, "Host", "host")]
            .into_iter()
            .chain(
                ["Alex", "Robin", "Sam"]
                    .iter()
                    .zip(&ids)
                    .map(|(name, id)| peer(*id, name, "guest")),
            )
            .collect(),
        room_name: "Probe".into(),
        quality: Some(Quality::P1080),
        invite_link: format!("{server}/#room={room}&invite=probe"),
        chat: (0..40)
            .map(|i| ChatLine {
                id: uuid::Uuid::new_v4(),
                from: me,
                name: "Host".into(),
                text: format!("Nachricht {i} für die Messung der Chatdarstellung"),
            })
            .collect(),
        ..Default::default()
    };
    frontend::render(&app, snapshot);
    frontend::video_display_ui::render(&app, &video);
    app.show()?;
    publish_video(&port.video, &sources, 200);
    frontend::video_display_ui::render(&app, &video);
    let window = app.window();
    save(window, &output.join(format!("{label}-initial.png")));

    let mut repaint = Vec::new();
    for _ in 0..25 {
        window.request_redraw();
        let at = Instant::now();
        window.take_snapshot()?;
        repaint.push(at.elapsed());
    }
    // One decoded frame per remote camera: model update, layout and repaint.
    let mut frame = Vec::new();
    for i in 0..40u8 {
        publish_video(&port.video, &sources, 120 + i * 3);
        let at = Instant::now();
        frontend::video_display_ui::render(&app, &video);
        window.take_snapshot()?;
        frame.push(at.elapsed());
    }
    let size = window.size().to_logical(window.scale_factor());
    let position = slint::LogicalPosition::new(size.width / 2., size.height / 2.);
    let mut scroll = Vec::new();
    for step in 0..60 {
        let delta = if step < 30 { -60. } else { 60. };
        let at = Instant::now();
        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position,
            delta_x: 0.,
            delta_y: delta,
        });
        window.take_snapshot()?;
        scroll.push(at.elapsed());
        if step == 29 {
            save(window, &output.join(format!("{label}-scrolled.png")));
        }
    }
    // Scroll while remote cameras keep delivering, as in a live room.
    let mut busy_scroll = Vec::new();
    for step in 0..40u8 {
        publish_video(&port.video, &sources, 120 + step * 3);
        frontend::video_display_ui::render(&app, &video);
        let at = Instant::now();
        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position,
            delta_x: 0.,
            delta_y: if step < 20 { -60. } else { 60. },
        });
        window.take_snapshot()?;
        busy_scroll.push(at.elapsed());
    }
    save(window, &output.join(format!("{label}-studio-end.png")));
    // The long setup form is its own page now; scroll it as the old page was.
    setup_page(&app);
    let mut setup_scroll = Vec::new();
    for step in 0..60 {
        let at = Instant::now();
        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position,
            delta_x: 0.,
            delta_y: if step < 30 { -60. } else { 60. },
        });
        window.take_snapshot()?;
        setup_scroll.push(at.elapsed());
        if step == 29 {
            save(window, &output.join(format!("{label}-setup-scrolled.png")));
        }
    }
    let result = serde_json::json!({
        "label": label,
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
        "renderer": "software (Winit)",
        "logicalSize": [size.width, size.height],
        "scaleFactor": window.scale_factor(),
        "remoteCameras": ids.len(),
        "fullRepaint": stats(repaint),
        "remoteFrameUpdate": stats(frame),
        "scrollStep": stats(scroll),
        "scrollStepWithFrames": stats(busy_scroll),
        "setupScrollStep": stats(setup_scroll),
    });
    let text = serde_json::to_string_pretty(&result)?;
    std::fs::write(output.join(format!("{label}.json")), &text)?;
    println!("{text}");
    // View proofs: layouts, a portrait phone width and the entry before a room.
    let shot = |name: &str| save(window, &output.join(format!("{label}-{name}.png")));
    // Display rows only: two sessions with their participants for the cards.
    let session = |key: &str, label: &str| frontend::SessionRow { recording_key: key.into(), label: label.into(), markers: Default::default() };
    let original = |key: &str, who: &str, label: &str| frontend::OriginalRow {
        recording_key: key.into(),
        participant_key: who.into(),
        label: label.into(),
        web_path: "".into(),
    };
    app.set_export_sessions(slint::ModelRc::new(slint::VecModel::from(vec![
        session("a", "Folge 12 · 22.11.2026 18:04 · 3 Teilnehmer"),
        session("b", "Probe · 21.11.2026 20:15 · 2 Teilnehmer"),
    ])));
    app.set_export_originals(slint::ModelRc::new(slint::VecModel::from(vec![
        original("a", "1", "Host · 2 Spuren · 412 MB · Vollständig"),
        original("a", "2", "Alex · 2 Spuren · 380 MB · Vollständig"),
        original("a", "3", "Sam · 1 Spur · 120 MB · Teilbestand"),
        original("b", "1", "Host · 2 Spuren · 210 MB · Vollständig"),
        original("b", "2", "Robin · 2 Spuren · 198 MB · Vollständig"),
    ])));
    app.set_archive_available(true);
    app.set_export_destination("D:\\Export\\LocalTake".into());
    app.set_page(2);
    shot("library");
    app.set_page(0);
    app.set_stage_mode(1);
    shot("studio-fokus");
    app.set_stage_focus_index(1);
    app.set_stage_focus_key(
        format!(
            "c:{}",
            app.get_remote_videos().row_data(1).unwrap().peer_key
        )
        .into(),
    );
    shot("studio-fokus-second");
    // Display states only: a running take, then the transfer after stopping.
    app.set_stage_mode(0);
    app.set_camera_source(0);
    app.set_camera_choice(0);
    app.set_microphone_source(1);
    app.set_microphone_choice(0);
    app.set_live_allowed(true);
    app.set_live_enabled(true);
    app.set_audio_allowed(true);
    app.set_audio_enabled(false);
    app.set_recording_phase(2);
    app.set_recording_time("12:34".into());
    app.set_saved_time("12:31".into());
    app.set_status_short("Aufnahme läuft".into());
    app.set_status_tone(0);
    app.set_can_stop(true);
    shot("studio-recording");
    app.set_recording_phase(0);
    app.set_can_stop(false);
    app.set_status_short("Bereit zur Aufnahme".into());
    app.set_status_tone(1);
    let people: Vec<_> = app
        .get_participant_rows()
        .iter()
        .enumerate()
        .map(|(i, mut row)| {
            if i > 0 {
                row.transfer = if i == 1 { "Sendet an den Host · 37 %" } else { "Vollständig" }.into();
            }
            row
        })
        .collect();
    app.set_participant_rows(slint::ModelRc::new(slint::VecModel::from(people)));
    app.set_transfer_count(3);
    shot("studio-transfer");
    // Own sources beside the stage (display rows only, flat synthetic colours).
    app.set_transfer_count(0);
    let pic = |r: u8, g: u8, b: u8| {
        let mut buf = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(320, 180);
        for p in buf.make_mut_slice() {
            *p = slint::Rgb8Pixel { r, g, b };
        }
        slint::Image::from_rgb8(buf)
    };
    let own = |title: &str, kind: i32, live: bool, image: Option<slint::Image>, note: &str| {
        frontend::OwnSourceRow {
            title: title.into(),
            kind,
            live,
            has_frame: image.is_some(),
            image: image.unwrap_or_default(),
            note: note.into(),
        }
    };
    app.set_own_sources(slint::ModelRc::new(slint::VecModel::from(vec![
        own("Kamera · Synthetisch A", 0, true, Some(pic(60, 90, 140)), ""),
        own("Kamera · Synthetisch B", 0, false, Some(pic(120, 80, 60)), ""),
        own("Mikrofon · Synthetisch", 1, true, None, "Wird live gesendet"),
        own("Kamera · Synthetisch C", 0, false, None, "Bild während der Aufnahme"),
        own("Bildschirm · Freigegebene Auswahl", 2, true, Some(pic(30, 30, 30)), ""),
    ])));
    app.set_show_own_sources(true);
    shot("studio-own-sources");
    app.set_show_own_sources(false);
    window.set_size(slint::LogicalSize::new(390., 780.));
    app.set_stage_mode(1);
    shot("phone-studio-fokus");
    app.set_stage_mode(0);
    shot("phone-studio-raster");
    app.set_page(1);
    shot("phone-setup");
    app.set_page(2);
    shot("phone-library");
    frontend::render(&app, Snapshot::default());
    // Display values only, as after a device listing; nothing is opened.
    let strings = |v: &[&str]| {
        slint::ModelRc::new(slint::VecModel::from(
            v.iter().map(|s| slint::SharedString::from(*s)).collect::<Vec<_>>(),
        ))
    };
    app.set_devices_supported(true);
    app.set_camera_selection_supported(true);
    app.set_microphone_selection_supported(true);
    app.set_camera_labels(strings(&["Integrierte Kamera", "USB-Kamera"]));
    app.set_microphone_labels(strings(&["Mikrofon (USB)", "Headset-Mikrofon"]));
    app.set_selected_sources(strings(&["Kamera 1 · USB-Kamera"]));
    app.set_source_is_camera(slint::ModelRc::new(slint::VecModel::from(vec![true])));
    app.set_source_count(1);
    app.set_camera_source(0);
    app.set_camera_choice(1);
    app.set_microphone_source(-1);
    app.set_microphone_choice(-1);
    app.set_live_can_request(true);
    app.set_audio_can_request(true);
    app.set_playback_device_hint("Windows-Standardausgabe für Kommunikation.".into());
    app.set_page(0);
    shot("phone-entry");
    window.set_size(slint::LogicalSize::new(1100., 820.));
    shot("entry");
    // Lobby device check with synthetic values: a generated gradient instead
    // of a camera picture and a fixed microphone level. No device is opened.
    let mut picture = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(320, 180);
    for (i, p) in picture.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i % 320) as u32, (i / 320) as u32);
        *p = slint::Rgb8Pixel { r: (40 + x / 4) as u8, g: (50 + y / 3) as u8, b: 90 };
    }
    app.set_preview_image(slint::Image::from_rgb8(picture));
    app.set_preview_has_frame(true);
    app.set_microphone_source(1);
    app.set_microphone_choice(0);
    app.set_lobby_meter(true);
    app.set_lobby_level(0.62);
    shot("entry-check");
    app.set_lobby_level(0.0);
    app.set_lobby_silent(true);
    window.set_size(slint::LogicalSize::new(390., 844.));
    shot("phone-entry-check-silent");
    // Settings in five sections (S3), wide window.
    window.set_size(slint::LogicalSize::new(1100., 820.));
    app.set_page(1);
    for (section, name) in [(1, "settings-devices"), (4, "settings-audio"), (2, "settings-video"), (0, "settings-recording")] {
        app.set_setup_section(section);
        shot(name);
    }
    app.set_page(0);
    app.hide()?;
    drop(sources);
    drop(port);
    Ok(())
}
