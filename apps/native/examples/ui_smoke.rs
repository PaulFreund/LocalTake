// Actual Winit/software window, compiled UI and application callback bindings.
// No network/capture. A test-only example, absent from the application binary.
#[path = "support/export_ui.rs"]
mod export_checks;
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
#[path = "support/web_archive_check_ui.rs"]
mod web_check_checks;
use frontend::video_source::Observer;
// Windows display modules resolve this through the crate root.
#[allow(unused_imports)]
use frontend::video_source;
use frontend::{AboutWindow, StudioWindow};
use localtake_native_core::{ChatLine, Command, Peer, Quality, RoomEntry, Snapshot};
use slint::ComponentHandle;
use std::{path::PathBuf, time::Duration};

fn snapshot(window: &slint::Window, path: &std::path::Path) {
    let pixels = window.take_snapshot().expect("native window snapshot");
    assert!(pixels.width() >= 360 && pixels.height() >= 180);
    image::save_buffer(
        path,
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )
    .expect("save local UI proof");
}

fn publish_video(
    video: &localtake_native_core::incoming_video::Video,
    sources: &[localtake_native_core::incoming_video::Source],
) {
    let revision = video.state().revision;
    for s in sources {
        assert!(s.submit(
            revision,
            localtake_native_core::incoming_video::Unit {
                timestamp: 0,
                sender_time: None,
                key: true,
                received: std::time::Instant::now(),
                bytes: vec![1]
            }
        ));
    }
    for (i, b) in video.take(revision).unwrap().into_iter().enumerate() {
        let color = match i {
            0 => [220, 30, 30],
            1 => [30, 220, 30],
            _ => [30, 30, 220],
        };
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

// The production tap deliberately drops a frame when its consumer is busy.
// A fixture must confirm model admission before testing asynchronous UI delivery.
fn publish_preview(
    hub: &frontend::preview::Hub,
    source: &frontend::preview::Sink,
    settings: frontend::video_encoder::Settings,
    at: &mut u64,
    bytes: &[u8],
) {
    for _ in 0..100 {
        let timestamp = *at;
        *at = at.checked_add(200_000).unwrap();
        source.frame(
            settings,
            frontend::video_source::Color::Bt601Limited(frontend::video_source::Transfer::Bt709),
            timestamp,
            bytes,
        );
        if hub.snapshot().frame.is_some() {
            return;
        }
        std::thread::yield_now();
    }
    panic!(
        "preview fixture was not admitted: enabled={}, local={}",
        hub.snapshot().enabled,
        hub.snapshot().idle_allowed
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("provide local output directory")?,
    );
    std::fs::create_dir_all(&output)?;
    let app = StudioWindow::new()?;
    let preview = frontend::preview::Hub::new();
    let selection: frontend::source_choices::Selection = Default::default();
    frontend::preview_ui::bind(&app, preview.clone(), selection.clone());
    frontend::preview_ui::render(&app, &preview.snapshot());
    assert!(!app.get_preview_has_frame());
    app.show()?;
    let settings = frontend::video_encoder::Settings {
        width: 640,
        height: 360,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let mut preview_bytes = vec![128; settings.frame_bytes().unwrap()];
    preview_bytes[..640 * 360].fill(81);
    for p in preview_bytes[640 * 360..].chunks_exact_mut(2) {
        p.copy_from_slice(&[90, 240]);
    }
    let preview_source = preview.source("Kamera 1 · synthetisch".into());
    let mut preview_at = 0u64;
    publish_preview(
        &preview,
        &preview_source,
        settings,
        &mut preview_at,
        &preview_bytes,
    );
    assert!(preview.snapshot().frame.is_some());
    let video = frontend::video_display::Controls::default();
    let (preview_stop, preview_stopped) = tokio::sync::oneshot::channel::<()>();
    let preview_app = app.as_weak();
    let forwarding_video = video.clone();
    let forwarding = preview.clone();
    let preview_thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            tokio::select! {
                _ = frontend::video_display_ui::forward(preview_app, forwarding_video, Default::default(), forwarding) => {},
                _ = preview_stopped => {},
            }
        });
    });
    let about = AboutWindow::new()?;
    let playback = frontend::playback::Controls::default();
    frontend::video_display_ui::bind(&app, video.clone());
    frontend::video_display_ui::render(&app, &video);
    assert!(!app.get_remote_video_available());
    app.invoke_toggle_remote_video();
    assert!(video.state().is_none());
    frontend::playback_ui::bind(&app, playback.clone());
    frontend::playback_ui::render(&app, &playback);
    assert!(!app.get_playback_available());
    app.invoke_toggle_playback();
    assert!(playback.state().is_none());
    let playback_runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut playback_port = {
        let _entered = playback_runtime.enter();
        frontend::video_display::attach_with(
            frontend::playback::factory_with(
                playback.clone(),
                std::sync::Arc::new(|_| panic!("UI fixture must never open an output")),
            ),
            video.clone(),
            std::sync::Arc::new(|| panic!("UI fixture must never decode")),
        )()
    };
    frontend::playback_ui::render(&app, &playback);
    assert!(app.get_playback_available());
    app.invoke_toggle_playback();
    frontend::playback_ui::render(&app, &playback);
    assert!(app.get_playback_enabled());
    app.set_busy(true);
    app.invoke_toggle_playback();
    frontend::playback_ui::render(&app, &playback);
    assert!(!app.get_playback_enabled());
    app.set_busy(false);
    frontend::video_display_ui::render(&app, &video);
    assert!(app.get_remote_video_available() && app.get_remote_video_enabled());
    let video_ids: Vec<_> = (0..3).map(|_| uuid::Uuid::new_v4()).collect();
    let video_sources: std::sync::Arc<Vec<_>> = std::sync::Arc::new(
        video_ids
            .iter()
            .map(|id| playback_port.video.source(*id).unwrap())
            .collect(),
    );
    publish_video(&playback_port.video, &video_sources);
    frontend::video_display_ui::render(&app, &video);
    assert_eq!(app.get_remote_videos().row_count(), 3);
    for row in app.get_remote_videos().iter() {
        assert!(row.has_frame);
        assert_eq!(row.image.size().width, 320);
        assert_eq!(row.label, "Teilnehmer · Kamera");
    }
    let images: Vec<_> = app
        .get_remote_videos()
        .iter()
        .map(|r| (r.peer_key, r.image))
        .collect();
    let mut video_names = Snapshot {
        session_open: true,
        participants: video_ids
            .iter()
            .enumerate()
            .map(|(i, id)| Peer {
                id: *id,
                name: if i == 0 { "ÄΩ 😀" } else { "Robin" }.into(),
                role: "guest".into(),
                connected: true,
                connection_id: None,
                ready: false,
                archive_ready: false,
                recording: None,
            })
            .collect(),
        ..Default::default()
    };
    frontend::render(&app, video_names.clone());
    video_names.participants.reverse();
    video_names.participants[0].name = "Neue Kamera ÄΩ 😀".into();
    video_names.participants[1].connected = false;
    video_names.participants[2].name = "  ".into();
    frontend::render(&app, video_names.clone());
    for row in app.get_remote_videos().iter() {
        let peer = video_names
            .participants
            .iter()
            .find(|p| row.peer_key == p.id.to_string())
            .unwrap();
        assert!(row.label.starts_with(if peer.name.trim().is_empty() {
            "Teilnehmer"
        } else {
            peer.name.trim()
        }));
        assert_eq!(row.label.contains("getrennt"), !peer.connected);
        let before = &images.iter().find(|(id, _)| *id == row.peer_key).unwrap().1;
        assert_eq!(
            before.to_rgb8().unwrap().as_bytes().as_ptr(),
            row.image.to_rgb8().unwrap().as_bytes().as_ptr(),
            "metadata must retain the image buffer"
        );
    }
    app.set_busy(true);
    app.invoke_toggle_remote_video();
    frontend::video_display_ui::render(&app, &video);
    assert!(
        !app.get_remote_video_enabled() && app.get_remote_videos().iter().all(|r| !r.has_frame)
    );
    video_names.participants[0].name = "Umbenannt während Pause".into();
    frontend::video_display_ui::participants(&app, &video_names);
    assert!(
        app.get_remote_videos()
            .iter()
            .any(|r| r.label.starts_with("Umbenannt während Pause"))
    );
    video_names.session_open = false;
    frontend::video_display_ui::participants(&app, &video_names);
    assert_eq!(app.get_video_peers().row_count(), 0);
    assert!(
        app.get_remote_videos()
            .iter()
            .all(|r| r.label == "Teilnehmer · Kamera")
    );
    video_names.session_open = true;
    frontend::video_display_ui::participants(&app, &video_names);
    app.invoke_toggle_remote_video();
    publish_video(&playback_port.video, &video_sources);
    frontend::video_display_ui::render(&app, &video);
    app.set_busy(false);
    // The name checks rendered an open room. Close that synthetic room state
    // before exercising the pre-room source-consent callbacks below.
    frontend::render(&app, Snapshot::default());
    let (commands, mut receiver) = tokio::sync::mpsc::channel(16);
    let picker = frontend::bind(&app, commands);
    export_checks::callbacks(&app, &mut receiver);
    web_check_checks::callbacks(&app, &mut receiver);
    let devices = frontend::device_ui::bind(&app);
    assert_eq!(app.get_devices_supported(), cfg!(windows));
    assert!(!app.get_devices_busy());
    // The example never queries physical hardware. Exercise the closed callback
    // guard and render a synthetic list including partial/unknown capabilities.
    devices.shutdown();
    app.invoke_query_devices();
    assert!(!app.get_devices_busy());
    let mut inventory = frontend::devices::Inventory::default();
    inventory.push(frontend::devices::Device {
        id: "private-synthetic-id".into(),
        label: "Synthetic microphone ÄΩ 😀".into(),
        kind: frontend::devices::Kind::Input,
        is_default: true,
        audio_format: Some(frontend::devices::AudioFormat {
            channels: 2,
            sample_rate: 48000,
            container_bits: 32,
            valid_bits: 24,
            sample: frontend::devices::Sample::Pcm,
        }),
        issue: None,
    })?;
    inventory.push(frontend::devices::Device {
        id: "private-camera-id".into(),
        label: "Synthetic camera".into(),
        kind: frontend::devices::Kind::Camera,
        is_default: false,
        audio_format: None,
        issue: None,
    })?;
    frontend::device_ui::render(&app, inventory);
    assert!(app.get_device_status().contains("1 Audioeingang"));
    assert!(app.get_device_status().contains("1 Kamera"));
    use slint::Model;
    let rows = app.get_device_rows();
    assert_eq!(rows.row_count(), 2);
    assert!(rows.row_data(0).unwrap().contains("48000 Hz"));
    assert!(rows.row_data(1).unwrap().contains("noch nicht geprüft"));
    assert!(!rows.row_data(0).unwrap().contains("private-synthetic-id"));
    // Synthetic inventory and permission callbacks, without a capture factory.
    let source_ui = frontend::device_ui::bind_with_selection(&app, selection.clone());
    let mut list = frontend::devices::Inventory::default();
    list.push(frontend::devices::Device {
        id: "private-synthetic-camera".into(),
        label: "Synthetic camera permission".into(),
        kind: frontend::devices::Kind::Camera,
        is_default: false,
        audio_format: None,
        issue: None,
    })?;
    list.push(frontend::devices::Device {
        id: "private-synthetic-mic".into(),
        label: "Synthetic microphone permission ÄΩ 😀".into(),
        kind: frontend::devices::Kind::Input,
        is_default: true,
        audio_format: None,
        issue: None,
    })?;
    list.push(frontend::devices::Device {
        id: "private-synthetic-cam2".into(),
        label: "Synthetic second camera".into(),
        kind: frontend::devices::Kind::Camera,
        is_default: false,
        audio_format: None,
        issue: None,
    })?;
    list.push(frontend::devices::Device {
        id: "private-synthetic-mic2".into(),
        label: "Synthetic second microphone".into(),
        kind: frontend::devices::Kind::Input,
        is_default: false,
        audio_format: None,
        issue: None,
    })?;
    source_ui.present(&app, list);
    assert_eq!(app.get_source_count(), 0);
    assert_eq!(selection.lock().unwrap().len(), 0);
    app.invoke_toggle_original_audio();
    app.invoke_toggle_original_video();
    assert!(!app.get_original_audio_muted() && !app.get_original_video_muted());
    assert!(!preview.snapshot().idle_allowed);
    app.invoke_choose_idle_preview(true);
    assert!(
        preview.capture_revision().is_none(),
        "stale UI cannot authorize an unselected camera"
    );
    app.invoke_authorize_camera(-1);
    app.invoke_authorize_microphone(-1);
    assert_eq!(selection.lock().unwrap().len(), 0);
    assert!(!app.get_live_requested());
    app.invoke_choose_live(true);
    assert!(!app.get_live_requested());
    assert!(!app.get_audio_requested());
    app.invoke_choose_audio(true);
    assert!(!app.get_audio_requested());
    app.invoke_authorize_camera(0);
    app.invoke_authorize_microphone(0);
    assert_eq!(app.get_source_count(), 2);
    app.invoke_replace_camera(-1, 1);
    app.invoke_replace_camera(0, -1);
    app.invoke_replace_microphone(0, 1);
    assert!(app.get_source_error().contains("Kamera"));
    app.invoke_replace_camera(0, 1);
    assert!(
        app.get_selected_sources()
            .iter()
            .any(|s| s.contains("second camera"))
    );
    app.invoke_replace_camera(0, 0);
    app.invoke_replace_microphone(1, 1);
    app.invoke_replace_microphone(1, 0);
    assert!(app.get_live_can_request());
    // The chosen camera is live by itself (25.11.); switch it to record-only
    // so the next check proves the local preview grants nothing on its own.
    assert!(app.get_live_requested());
    app.invoke_choose_live(false);
    app.invoke_choose_idle_preview(true);
    assert!(preview.capture_revision().is_some());
    assert!(
        !selection.lock().unwrap().live_requested(),
        "local preview never grants live consent"
    );
    app.set_preview_idle_allowed(false);
    app.invoke_choose_idle_preview(true);
    assert!(
        preview.snapshot().idle_allowed,
        "actual owner beats stale UI"
    );
    app.invoke_choose_idle_preview(false);
    assert!(preview.capture_revision().is_none());
    app.invoke_choose_live(true);
    assert!(app.get_live_requested());
    assert!(app.get_audio_can_request());
    app.invoke_choose_audio(true);
    assert!(app.get_audio_requested());
    app.invoke_authorize_microphone(0);
    assert_eq!(selection.lock().unwrap().len(), 2);
    assert!(
        app.get_selected_sources()
            .iter()
            .all(|s| !s.contains("private-"))
    );
    app.set_source_choice_locked(true);
    app.invoke_choose_live(false);
    assert!(app.get_live_requested());
    app.invoke_choose_audio(false);
    assert!(app.get_audio_requested());
    app.invoke_revoke_sources();
    app.invoke_remove_source(0);
    app.invoke_authorize_camera(1);
    app.invoke_authorize_microphone(1);
    assert_eq!(app.get_source_count(), 2);
    app.set_source_choice_locked(false);
    app.set_devices_busy(true);
    app.invoke_revoke_sources();
    app.invoke_authorize_microphone(1);
    assert_eq!(app.get_source_count(), 2);
    app.set_devices_busy(false);
    app.set_busy(true);
    app.invoke_remove_source(0);
    app.invoke_authorize_camera(1);
    assert_eq!(app.get_source_count(), 2);
    app.set_busy(false);
    app.invoke_remove_source(0);
    assert_eq!(app.get_source_count(), 1);
    assert!(!app.get_live_requested());
    app.invoke_remove_source(-1);
    assert_eq!(app.get_source_count(), 1);
    app.invoke_revoke_sources();
    assert_eq!(app.get_source_count(), 0);
    assert!(!app.get_audio_requested());
    app.invoke_authorize_camera(0);
    app.invoke_authorize_microphone(0);
    app.invoke_authorize_camera(1);
    app.invoke_authorize_microphone(1);
    assert_eq!(app.get_source_count(), 4);
    app.invoke_choose_live(true);
    assert!(app.get_live_requested());
    // Record-only audio before the room, so the stale-UI check below is real.
    app.invoke_choose_audio(false);
    assert!(!app.get_audio_requested());
    let (_, mut consent) = frontend::source_choices::freeze(selection.clone()).unwrap();
    let camera = localtake_native_core::live::Camera::default();
    consent.bind_live(camera.clone());
    app.invoke_choose_audio(true);
    // The actual consent owner is already locked; stale UI cannot opt in.
    assert!(!app.get_audio_requested());
    drop(consent);
    app.invoke_choose_audio(true);
    assert!(app.get_audio_requested());
    let (_, mut consent) = frontend::source_choices::freeze(selection.clone()).unwrap();
    consent.bind_live(camera.clone());
    let audio = localtake_native_core::live_audio::Audio::default();
    consent.bind_audio(audio.clone());
    // Actual frozen owner still accepts an explicit same-kind replacement.
    // Use a fresh synthetic inventory entry, without OS enumeration/capture.
    let mut replacement_list = frontend::devices::Inventory::default();
    for (kind, id, label) in [
        (
            frontend::devices::Kind::Camera,
            "private-new-camera",
            "Replacement camera",
        ),
        (
            frontend::devices::Kind::Input,
            "private-new-microphone",
            "Replacement microphone",
        ),
    ] {
        replacement_list.push(frontend::devices::Device {
            id: id.into(),
            label: label.into(),
            kind,
            audio_format: None,
            is_default: false,
            issue: None,
        })?;
    }
    source_ui.present(&app, replacement_list);
    let source_updates = consent.source_updates();
    let old_sources = source_updates.borrow().clone();
    app.set_source_choice_locked(true);
    app.set_busy(true);
    app.invoke_replace_camera(0, 0);
    app.invoke_replace_microphone(1, 0);
    assert!(!std::sync::Arc::ptr_eq(
        &old_sources,
        &source_updates.borrow()
    ));
    assert_eq!(old_sources.len(), 4);
    assert_eq!(selection.lock().unwrap().len(), 4);
    assert!(camera.state().enabled && audio.state().enabled);
    assert!(
        app.get_selected_sources()
            .iter()
            .any(|s| s.contains("Replacement camera"))
    );
    app.set_live_allowed(true);
    app.set_live_enabled(true);
    app.set_busy(true);
    app.set_connected(false);
    app.invoke_toggle_original_audio();
    app.invoke_toggle_original_video();
    assert!(
        selection
            .lock()
            .unwrap()
            .original_muted(frontend::devices::Kind::Input)
    );
    assert!(
        selection
            .lock()
            .unwrap()
            .original_muted(frontend::devices::Kind::Camera)
    );
    assert!(audio.state().enabled && camera.state().enabled);
    // A stale model cannot reverse the actual mask, even while busy/offline.
    app.set_original_audio_muted(false);
    app.set_original_video_muted(false);
    app.invoke_toggle_original_audio();
    app.invoke_toggle_original_video();
    assert!(
        !selection
            .lock()
            .unwrap()
            .original_muted(frontend::devices::Kind::Input)
    );
    assert!(
        !selection
            .lock()
            .unwrap()
            .original_muted(frontend::devices::Kind::Camera)
    );
    app.invoke_toggle_live();
    assert!(
        !camera.state().enabled,
        "offline/busy pause uses the actual room owner"
    );
    app.invoke_toggle_live();
    assert!(camera.state().enabled);
    app.invoke_toggle_audio();
    assert!(
        !audio.state().enabled,
        "offline/busy audio pause uses actual room owner"
    );
    app.invoke_toggle_audio();
    assert!(audio.state().enabled);
    app.set_busy(false);
    // Model a stale UI snapshot: the actual room consent lock still rejects
    // revoke/removal even before sessionOpen reaches the UI.
    app.set_source_choice_locked(false);
    app.invoke_revoke_sources();
    app.invoke_remove_source(0);
    app.invoke_authorize_camera(0);
    assert_eq!(app.get_source_count(), 4);
    app.invoke_choose_live(false);
    assert!(
        app.get_live_requested(),
        "stale unlocked UI cannot change frozen live consent"
    );
    assert!(app.get_source_error().contains("Raum trennen"));
    app.set_source_error("".into());
    source_ui.shutdown();
    let before_close = source_updates.borrow().clone();
    app.invoke_replace_camera(0, 0);
    app.invoke_replace_microphone(1, 0);
    assert!(std::sync::Arc::ptr_eq(
        &before_close,
        &source_updates.borrow()
    ));
    app.invoke_toggle_original_audio();
    app.invoke_toggle_original_video();
    assert!(
        !selection
            .lock()
            .unwrap()
            .original_muted(frontend::devices::Kind::Input)
    );
    assert!(
        !selection
            .lock()
            .unwrap()
            .original_muted(frontend::devices::Kind::Camera)
    );
    assert!(!audio.state().enabled);
    assert!(!camera.state().enabled);
    app.invoke_toggle_live();
    assert!(!camera.state().enabled);
    drop(consent);
    app.invoke_authorize_camera(0);
    app.invoke_revoke_sources();
    app.invoke_remove_source(0);
    assert_eq!(selection.lock().unwrap().len(), 4);
    app.invoke_prepare_recording();
    app.invoke_stop_recording();
    assert!(receiver.try_recv().is_err());
    frontend::bind_about(&app, &about);
    app.invoke_create_room(
        "http://127.0.0.1:3000".into(),
        "Synthetic host".into(),
        "UI test".into(),
    );
    assert!(
        matches!(receiver.try_recv()?, Command::Create { server, name, room_name } if server == "http://127.0.0.1:3000" && name == "Synthetic host" && room_name == "UI test")
    );
    app.invoke_join_room("synthetic-invite".into(), "Synthetic guest".into());
    assert!(
        matches!(receiver.try_recv()?, Command::Join { link, name } if link == "synthetic-invite" && name == "Synthetic guest")
    );
    app.invoke_resume_room("synthetic-key".into());
    assert!(matches!(receiver.try_recv()?, Command::Resume { key } if key == "synthetic-key"));
    assert!(app.invoke_send_chat("Synthetic UI message".into()));
    assert!(
        matches!(receiver.try_recv()?, Command::Chat(message) if message == "Synthetic UI message")
    );
    assert!(!app.invoke_send_chat("  ".into()));
    assert!(!app.invoke_send_chat("😀".repeat(1001).into()));
    assert!(receiver.try_recv().is_err());
    app.invoke_choose_quality(0);
    assert!(matches!(
        receiver.try_recv()?,
        Command::Quality(Quality::P720)
    ));
    app.invoke_disconnect_room();
    assert!(matches!(receiver.try_recv()?, Command::Disconnect));
    app.invoke_reconnect_room();
    assert!(matches!(receiver.try_recv()?, Command::Reconnect));
    app.set_lifecycle_reopen_required(true);
    app.set_lifecycle_generation("9007199254740993".into());
    app.invoke_resume_room("synthetic-after-interruption".into());
    assert!(
        matches!(receiver.try_recv()?,Command::ConfirmLifecycle{generation:9007199254740993,command} if matches!(command.as_ref(),Command::Resume{key} if key=="synthetic-after-interruption"))
    );
    app.invoke_reconnect_room();
    assert!(
        matches!(receiver.try_recv()?,Command::ConfirmLifecycle{generation:9007199254740993,command} if matches!(*command,Command::Reconnect))
    );
    app.invoke_create_room(
        "http://127.0.0.1:3000".into(),
        "Synthetic".into(),
        "Interrupted".into(),
    );
    assert!(
        matches!(receiver.try_recv()?,Command::ConfirmLifecycle{generation:9007199254740993,command} if matches!(*command,Command::Create{..}))
    );
    app.invoke_join_room("synthetic-only".into(), "Synthetic".into());
    assert!(
        matches!(receiver.try_recv()?,Command::ConfirmLifecycle{generation:9007199254740993,command} if matches!(*command,Command::Join{..}))
    );
    app.set_lifecycle_generation("invalid".into());
    app.invoke_resume_room("invalid".into());
    assert!(receiver.try_recv().is_err());
    app.set_lifecycle_reopen_required(false);
    app.invoke_choose_archive("C:\\Synthetic\\Originals".into());
    assert!(
        matches!(receiver.try_recv()?,Command::Archive { directory:Some(path) } if path == PathBuf::from("C:\\Synthetic\\Originals"))
    );
    app.invoke_choose_archive("".into());
    assert!(matches!(
        receiver.try_recv()?,
        Command::Archive { directory: None }
    ));
    app.invoke_sync_archive();
    assert!(matches!(receiver.try_recv()?, Command::SyncArchive));

    let self_id = "11111111-1111-4111-8111-111111111111".parse()?;
    let guest_id = "22222222-2222-4222-8222-222222222222".parse()?;
    let room = RoomEntry {
        key: "synthetic-key".into(),
        name: "Synthetic host".into(),
        server: "http://127.0.0.1:3000".into(),
        room_id: "33333333-3333-4333-8333-333333333333".parse()?,
    };
    let mut state = Snapshot {
        connected: true,
        clock: localtake_native_core::ClockState {
            epoch: Some("synthetic-clock".into()),
            samples: 5,
            uncertainty_ms: Some(2.),
            rtt_ms: Some(4.),
            age_ms: Some(10.),
            synchronized: true,
        },
        status: "Verbunden · Chat und Raumsteuerung bereit.".into(),
        room_name: "Synthetische Vorschau".into(),
        active: Some(room.clone()),
        saved_rooms: vec![
            room.clone(),
            RoomEntry {
                key: "synthetic-long-room".into(),
                name: "Synthetischer Raum mit mehrzeiliger Bezeichnung".into(),
                room_id: "55555555-5555-4555-8555-555555555555".parse()?,
                ..room.clone()
            },
            RoomEntry {
                key: "synthetic-third-room".into(),
                name: "Dritter gespeicherter Raum".into(),
                room_id: "66666666-6666-4666-8666-666666666666".parse()?,
                ..room
            },
        ],
        participant_id: Some(self_id),
        quality: Some(Quality::P720),
        participants: vec![
            Peer {
                id: self_id,
                name: "Synthetic host".into(),
                role: "host".into(),
                connected: true,
                connection_id: None,
                ready: false,
                archive_ready: false,
                recording: None,
            },
            Peer {
                id: guest_id,
                name: "Webpartner".into(),
                role: "guest".into(),
                connected: true,
                connection_id: None,
                ready: false,
                archive_ready: false,
                recording: None,
            },
        ],
        ..Snapshot::default()
    };
    state.chat.push_back(ChatLine {
        id: "44444444-4444-4444-8444-444444444444".parse()?,
        from: guest_id,
        name: "Webpartner".into(),
        text: "Der gemeinsame Raum und Chat sind erreichbar.".into(),
    });
    state.archive.directory = "C:\\Synthetic\\Originals".into();
    state.archive.available = true;
    state.session_open = true;
    state.live_camera = camera.state();
    state.live_audio = audio.state();
    state.links.push(localtake_native_core::LinkState {
        peer_id: guest_id,
        audio_error: "Synthetic peer audio error".into(),
        ..Default::default()
    });
    frontend::render(&app, state.clone());
    assert!(
        app.get_participants()
            .contains("Synthetic peer audio error")
    );
    state.links.clear();
    state.recorder.phase = localtake_native_core::recording::Phase::Idle;
    state.recorder.source_ready = true;
    frontend::render(&app, state.clone());
    assert!(app.get_live_allowed() && !app.get_live_enabled());
    assert!(app.get_live_status().contains("pausiert"));
    assert!(app.get_audio_allowed() && !app.get_audio_enabled());
    assert!(app.get_audio_status().contains("pausiert"));
    state.live_audio.enabled = true;
    frontend::render(&app, state.clone());
    assert!(app.get_audio_status().contains("wird vorbereitet"));
    state.live_audio.active = true;
    state.live_audio.error = "Synthetic live audio error".into();
    frontend::render(&app, state.clone());
    assert!(app.get_audio_status().contains("Raumteilnehmer"));
    assert!(app.get_audio_error().contains("Synthetic live audio error"));
    state.live_audio = audio.state();
    state.live_camera.enabled = true;
    frontend::render(&app, state.clone());
    assert!(app.get_live_status().contains("wird vorbereitet"));
    state.live_camera.active = true;
    frontend::render(&app, state.clone());
    assert!(
        app.get_live_status()
            .contains("sendet an die Raumteilnehmer")
    );
    state.live_camera.error = "Synthetic live error".into();
    frontend::render(&app, state.clone());
    assert!(app.get_live_error().contains("Synthetic live error"));
    state.live_camera = camera.state();
    frontend::render(&app, state.clone());
    assert!(app.get_live_error().is_empty());
    assert!(app.get_source_choice_locked() && app.get_can_prepare());
    app.invoke_prepare_recording();
    assert!(
        matches!(receiver.try_recv()?,Command::RecordPrepare {command_id} if !command_id.is_nil())
    );
    let recording_id = uuid::Uuid::new_v4();
    state.recorder.phase = localtake_native_core::recording::Phase::Recording;
    state.recorder.recording_id = Some(recording_id);
    state.recorder.status = Some(localtake_native_core::recording::TakeStatus {
        recording_id,
        state: localtake_native_core::originals::SourceState::Recording,
        sources: vec![localtake_native_core::originals::SourceStatus {
            track_id: uuid::Uuid::new_v4(),
            label: "Mikrofon 1".into(),
            kind: localtake_native_core::originals::Kind::Audio,
            state: localtake_native_core::originals::SourceState::Partial,
            saved_seconds: 1.,
            captured_seconds: 1.,
            bytes: 100,
            segments: 1,
            error: Some("Synthetic microphone clock error".into()),
            warning: None,
        }],
    });
    // Stop follows the shared room take, not the local recorder alone.
    state.room_take = Some(localtake_native_core::RecorderTake {
        id: recording_id,
        created_at: "synthetic current take".into(),
        command_id: uuid::Uuid::new_v4(),
        phase: "recording".into(),
        participants: state.participant_id.into_iter().collect(),
        ready: state.participant_id.into_iter().collect(),
        excluded: Default::default(),
        start_at: Some(1000.),
        stop_at: None,
        markers: Vec::new(),
    });
    frontend::render(&app, state.clone());
    assert!(!app.get_can_prepare() && app.get_can_stop());
    assert!(
        app.get_recording_status()
            .contains("Mikrofon 1: Teilbestand")
            && app
                .get_recording_status()
                .contains("Synthetic microphone clock error")
    );
    app.invoke_stop_recording();
    assert!(
        matches!(receiver.try_recv()?,Command::RecordStop {command_id,recording_id:id} if !command_id.is_nil() && id==recording_id)
    );
    // Disconnect/retry cannot unlock an owner that still has to close sources.
    state.connected = false;
    frontend::render(&app, state.clone());
    assert!(
        app.get_live_allowed(),
        "local pause remains available offline"
    );
    assert!(app.get_source_choice_locked());
    assert!(!app.get_can_stop());
    state.session_open = false;
    state.busy = false;
    frontend::render(&app, state.clone());
    assert!(!app.get_source_choice_locked());
    assert!(!app.get_live_allowed());
    state.connected = true;
    state.session_open = true;
    state.recorder = Default::default();
    state.room_take = None;
    frontend::render(&app, state);
    assert!(!app.get_can_prepare() && !app.get_can_stop());
    assert!(app.get_connected() && app.get_is_host());
    assert!(app.get_clock_status().contains("5 Messungen"));
    assert!(
        app.get_clock_status()
            .contains("Geräteverzögerung nicht gemessen")
    );
    assert_eq!(app.get_folder_picker_supported(), cfg!(windows));
    app.invoke_browse_archive("C:\\Synthetic\\MustNotOpen".into());
    assert!(!app.get_folder_picker_open());
    assert!(
        receiver.try_recv().is_err(),
        "connected guard must not submit an archive change"
    );
    assert!(app.get_error().contains("Raum trennen"));
    app.set_error("".into());
    app.set_connected(false);
    app.set_busy(true);
    app.invoke_browse_archive("C:\\Synthetic\\MustNotOpen".into());
    assert!(!app.get_folder_picker_open());
    assert!(
        receiver.try_recv().is_err(),
        "busy I/O guard must not submit an archive change"
    );
    app.set_busy(false);
    picker.shutdown();
    app.invoke_browse_archive("C:\\Synthetic\\MustNotOpen".into());
    assert!(!app.get_folder_picker_open());
    assert!(
        receiver.try_recv().is_err(),
        "closing guard must not submit an archive change"
    );
    app.set_connected(true);
    app.set_error("".into());
    assert_eq!(app.get_quality_index(), 0);
    assert_eq!(
        app.get_archive_directory().as_str(),
        "C:\\Synthetic\\Originals"
    );
    app.show()?;
    let weak = app.as_weak();
    let weak_about = about.as_weak();
    frontend::video_display_ui::participants(&app, &video_names);
    let video_hub = playback_port.video.clone();
    let forwarding_sources = video_sources.clone();
    let video_control = video.clone();
    // The UI queue has not run yet. Its pending callback must read this final
    // state after a pause/resume burst, rather than replay a stale frame.
    video.toggle();
    video.toggle();
    publish_video(&video_hub, &forwarding_sources);
    publish_preview(
        &preview,
        &preview_source,
        settings,
        &mut preview_at,
        &preview_bytes,
    );
    slint::Timer::single_shot(Duration::from_millis(600), move || {
        let app = weak.upgrade().expect("studio alive");
        assert!(app.get_preview_has_frame());
        assert!(app.get_remote_video_enabled());
        assert_eq!(app.get_remote_videos().row_count(), 3);
        assert!(app.get_remote_videos().iter().all(|r| r.has_frame));
        assert!(
            app.get_remote_videos()
                .iter()
                .any(|r| r.label.starts_with("Umbenannt während Pause"))
        );
        let image = app.get_preview_image().to_rgb8().unwrap();
        // Since B23 the own preview is enlarged to the preview size (here the
        // 640x360 synthetic source to 1920x1080), no longer a 320x180 thumbnail.
        assert_eq!(
            (image.width(), image.height()),
            (
                frontend::preview::PREVIEW_WIDTH,
                frontend::preview::PREVIEW_HEIGHT
            )
        );
        assert!(
            image
                .as_bytes()
                .chunks_exact(3)
                .all(|p| p[0] >= 253 && p[1] <= 2 && p[2] <= 2)
        );
        snapshot(app.window(), &output.join("windows-wide.png"));
        app.invoke_toggle_preview();
        app.invoke_toggle_remote_video();
        assert!(!preview.enabled());
        app.window().set_size(slint::LogicalSize::new(390., 915.));
        let weak = app.as_weak();
        slint::Timer::single_shot(Duration::from_millis(400), move || {
            let app = weak.upgrade().expect("studio alive");
            assert!(!app.get_preview_has_frame());
            assert!(!app.get_remote_video_enabled());
            assert!(
                app.get_remote_videos()
                    .iter()
                    .all(|r| !r.has_frame && r.image.size().width == 0)
            );
            app.invoke_toggle_remote_video();
            publish_video(&video_hub, &forwarding_sources);
            assert_eq!(app.get_preview_image().size().width, 0);
            assert!(app.get_preview_note().contains("pausiert"));
            app.invoke_toggle_preview();
            publish_preview(
                &preview,
                &preview_source,
                settings,
                &mut preview_at,
                &preview_bytes,
            );
            let weak_again = app.as_weak();
            slint::Timer::single_shot(Duration::from_millis(200), move || {
                let app = weak_again.upgrade().unwrap();
                assert!(app.get_preview_has_frame());
                assert!(
                    app.get_remote_video_enabled()
                        && app.get_remote_videos().iter().all(|r| r.has_frame)
                );
                snapshot(app.window(), &output.join("windows-narrow.png"));
                // Reach the actual saved-room list in the compiled window. The
                // long labels must reserve their wrapped height above Chat.
                app.set_identity("".into());
                app.window()
                    .dispatch_event_with_result(slint::platform::WindowEvent::PointerScrolled {
                        position: slint::LogicalPosition::new(5., 400.),
                        delta_x: 0.,
                        delta_y: -100_000.,
                    })
                    .expect("scroll actual narrow window to saved rooms");
                app.invoke_open_about();
                let weak_final = app.as_weak();
                slint::Timer::single_shot(Duration::from_millis(400), move || {
                    let about = weak_about.upgrade().expect("about alive");
                    snapshot(
                        weak_final.upgrade().unwrap().window(),
                        &output.join("saved-rooms-narrow.png"),
                    );
                    snapshot(about.window(), &output.join("about.png"));
                    about.hide().expect("hide desktop about");
                    let app = weak_final.upgrade().unwrap();
                    frontend::bind_inline_about(&app);
                    assert!(!app.get_about_visible());
                    app.invoke_open_about();
                    assert!(app.get_inline_about() && app.get_about_visible());
                    preview.shutdown();
                    video_control.shutdown();
                    preview_source.frame(
                        settings,
                        frontend::video_source::Color::Bt601Limited(
                            frontend::video_source::Transfer::Bt709,
                        ),
                        preview_at,
                        &preview_bytes,
                    );
                    slint::Timer::single_shot(Duration::from_millis(100), move || {
                        let app = weak_final.upgrade().unwrap();
                        snapshot(app.window(), &output.join("about-inline-narrow.png"));
                        use slint::platform::{Key, WindowEvent, WindowEventDispatchResult};
                        let back: slint::SharedString = Key::Back.into();
                        assert!(matches!(
                            app.window()
                                .dispatch_event_with_result(WindowEvent::KeyPressed {
                                    text: back.clone(),
                                })
                                .expect("dispatch Android-style Back"),
                            WindowEventDispatchResult::Accepted
                        ));
                        assert!(matches!(
                            app.window()
                                .dispatch_event_with_result(WindowEvent::KeyReleased { text: back })
                                .expect("dispatch Android-style Back release"),
                            WindowEventDispatchResult::Accepted
                        ));
                        assert!(!app.get_about_visible());
                        assert!(!app.get_remote_video_enabled());
                        assert!(app.get_remote_videos().iter().all(|r| !r.has_frame));
                        assert!(!app.get_preview_has_frame());
                        assert_eq!(app.get_preview_image().size().width, 0);
                        println!(
                            "Native Windows Winit/software UI: room/archive/source callbacks; explicit frozen live consent, offline/busy pause/resume, stale-UI rejection, state/error rendering and synchronous shutdown; real queued preview/video bridges, peer-ID names/reorder/duplicates/rename/offline/clear with retained image buffers, RGB pixels/dimensions, pause/resume/clear/shutdown, wide/narrow snapshots, desktop and single-window inline AboutSlint with accepted Android-style Back passed. Synthetic UI state and NV12; no physical device query, native picker, sensor or network opened."
                        );
                        slint::quit_event_loop().expect("stop owned UI loop");
                    });
                });
            });
        });
    });
    slint::run_event_loop()?;
    let _ = preview_stop.send(());
    preview_thread.join().expect("preview/video bridges joined");
    playback.shutdown();
    video.shutdown();
    video.toggle();
    playback_runtime
        .block_on(playback_port.close())
        .expect("actual playback adapter join");
    frontend::playback_ui::render(&app, &playback);
    assert!(!app.get_playback_available());
    frontend::video_display_ui::render(&app, &video);
    assert!(!app.get_remote_video_available());
    assert_eq!(app.get_remote_videos().row_count(), 0);
    Ok(())
}
