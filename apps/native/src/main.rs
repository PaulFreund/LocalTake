#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use localtake_native_core::{Command, Error, Quality, Snapshot, Store};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{mpsc, oneshot, watch};

#[cfg(any(target_os = "android", test))]
mod android_audio_contract;
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android_camera;
#[cfg(any(target_os = "android", test))]
mod android_camera_clock;
#[cfg(any(target_os = "android", test))]
mod android_camera_contract;
#[cfg(all(target_os = "android", feature = "android-camera-jni-probe"))]
#[path = "../../../tests/android-camera-jni/probe.rs"]
mod android_camera_probe;
#[cfg(any(target_os = "android", test))]
mod android_cameras;
#[cfg(target_os = "android")]
mod android_documents_ui;
#[cfg(all(target_os = "android", feature = "android-video-encoder-probe"))]
#[path = "../../../tests/android-video-encoder/probe.rs"]
mod android_encoder_probe;
#[cfg(any(target_os = "android", test))]
mod android_inputs;
#[cfg(any(target_os = "android", test))]
mod android_lifecycle;
#[cfg(target_os = "android")]
mod android_platform;
// Narrow Image admission only; MediaProjection/source ownership is not enabled.
#[cfg(any(target_os = "android", test))]
#[allow(dead_code)]
#[path = "screen_capture/android_frame.rs"]
mod android_screen_frame;
#[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
#[path = "../../../tests/android-video-source/probe.rs"]
mod android_source_probe;
mod audio_filter;
mod audio_source;
#[allow(dead_code)]
mod audio_worker;
pub(crate) mod device_ui;
pub(crate) mod devices;
mod diagnostics_ui;
mod markers_ui;
mod export_ui;
mod folder_picker;
pub(crate) mod idle_audio;
mod idle_screen;
pub(crate) mod idle_video;
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) mod ios_audio;
#[cfg(any(target_os = "ios", test))]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) mod ios_camera;
#[cfg(any(target_os = "ios", windows, test))]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) mod ios_close;
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) mod ios_documents;
// Private app-only ReplayKit boundary; normal room sending remains gated until
// actual Apple source/color/extent and explicit room controls are qualified.
#[cfg(any(target_os = "ios", test))]
#[allow(dead_code)]
mod ios_screen;
#[cfg(any(target_os = "ios", test))]
mod ios_storage;
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) mod ios_storage_ui;
pub(crate) mod live_audio;
mod lobby_preview;
pub(crate) mod live_camera;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(test, allow(dead_code))]
mod macos_camera;
#[cfg(any(target_os = "macos", test))]
mod macos_microphone;
#[cfg(any(target_os = "macos", test))]
#[allow(dead_code)] // Private adapters coexist with the explicit normal controls.
mod macos_screen;
#[cfg(any(target_os = "macos", test))]
mod macos_security;
#[cfg(target_os = "macos")]
mod macos_screen_permission;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod window_repaint;
pub(crate) mod media_recorder;
#[allow(dead_code)]
mod media_take;
pub(crate) mod opus_encoder;
pub(crate) mod playback;
pub(crate) mod playback_ui;
pub(crate) mod preview;
pub(crate) mod preview_ui;
pub(crate) mod own_sources_ui;
pub(crate) mod source_choices;
// Separate OS input/UI owner; recorder/live retain the explicitly selected lease.
#[cfg(all(test, not(target_os = "android")))]
#[path = "screen_ui/android.rs"]
mod android_screen_ui;
#[cfg(windows)]
pub(crate) mod mmcss;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) mod audio_qos;
#[cfg(windows)]
#[allow(dead_code)]
pub(crate) mod screen_cadence;
#[cfg(windows)]
#[allow(dead_code)]
mod screen_capture;
#[cfg(windows)]
#[allow(dead_code)]
pub(crate) mod screen_frame;
#[cfg(windows)]
#[allow(dead_code)]
pub(crate) mod screen_source;
#[cfg(any(windows, target_os = "android"))]
#[cfg_attr(target_os = "android", path = "screen_ui/android.rs")]
pub(crate) mod screen_ui;
#[cfg(any(
    windows,
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    test
))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) mod session_close;
mod system_lifecycle;
pub(crate) mod video_display;
pub(crate) mod video_display_ui;
pub(crate) mod video_source;
pub(crate) mod web_archive_check_ui;
// Owned OS codec/worker boundaries, invoked only after explicit source selection.
#[allow(dead_code)]
pub(crate) mod video_encoder;
#[allow(dead_code)]
mod video_worker;

slint::include_modules!();

/// The one LocalTake server; fixed for every new room (build-time override
/// via LOCALTAKE_SERVER). Invitations carry their own address.
pub(crate) const SERVER: &str = match option_env!("LOCALTAKE_SERVER") {
    Some(server) => server,
    None => "https://record.lvl3.org",
};

/// Profile room directory, only to read when a saved room was last used.
static ROOMS_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn room_last_used(key: &str) -> Option<std::time::SystemTime> {
    let dir = ROOMS_DIR.get()?;
    std::fs::metadata(dir.join(format!("{key}.json"))).ok()?.modified().ok()
}

/// Room names learned on entry from the server, one small file per saved
/// room beside (not inside) the saved room files, which stay unchanged.
static TITLES_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
static TITLES: std::sync::Mutex<Option<std::collections::HashMap<String, Option<String>>>> =
    std::sync::Mutex::new(None);

fn room_title(key: &str) -> Option<String> {
    let mut cache = TITLES.lock().unwrap();
    cache
        .get_or_insert_with(Default::default)
        .entry(key.to_owned())
        .or_insert_with(|| {
            let text = std::fs::read_to_string(TITLES_DIR.get()?.join(format!("{key}.txt"))).ok()?;
            let text = text.trim().chars().take(200).collect::<String>();
            (!text.is_empty()).then_some(text)
        })
        .clone()
}

fn remember_room_title(key: &str, title: &str) {
    let title = title.trim().chars().take(200).collect::<String>();
    if title.is_empty() || room_title(key).as_deref() == Some(title.as_str()) {
        return;
    }
    let Some(dir) = TITLES_DIR.get() else { return };
    if std::fs::create_dir_all(dir).is_ok()
        && std::fs::write(dir.join(format!("{key}.txt")), &title).is_ok()
    {
        TITLES.lock().unwrap().get_or_insert_with(Default::default).insert(key.to_owned(), Some(title));
    }
}

/// Rooms taken off "Zuletzt verwendet" (Paul, 25.11.): one empty marker per
/// room beside the titles. Only the list entry is hidden; the saved identity,
/// its transfers and its resume stay untouched, and entering the room again
/// (for example through a new invitation) lists it again.
static HIDDEN_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
static HIDDEN: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

fn valid_room_key(key: &str) -> bool {
    key.len() == 101 && key.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}

fn with_hidden<T>(f: impl FnOnce(&mut std::collections::HashSet<String>) -> T) -> T {
    let mut hidden = HIDDEN.lock().unwrap_or_else(|e| e.into_inner());
    let set = hidden.get_or_insert_with(|| {
        HIDDEN_DIR
            .get()
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let name = entry.ok()?.file_name().into_string().ok()?;
                let key = name.strip_suffix(".hidden")?;
                valid_room_key(key).then(|| key.to_owned())
            })
            .collect()
    });
    f(set)
}

fn room_hidden(key: &str) -> bool {
    with_hidden(|set| set.contains(key))
}

fn hide_room(key: &str) -> bool {
    let Some(dir) = HIDDEN_DIR.get() else { return false };
    if !valid_room_key(key)
        || std::fs::create_dir_all(dir).is_err()
        || std::fs::write(dir.join(format!("{key}.hidden")), b"").is_err()
    {
        return false;
    }
    with_hidden(|set| set.insert(key.to_owned()));
    true
}

fn unhide_room(key: &str) {
    if !valid_room_key(key) || !room_hidden(key) {
        return;
    }
    if let Some(dir) = HIDDEN_DIR.get() {
        let _ = std::fs::remove_file(dir.join(format!("{key}.hidden")));
    }
    with_hidden(|set| set.remove(key));
}

/// "Gerade eben", "Vor 5 Minuten", "Heute", "Gestern", "Vor 3 Tagen".
fn ago(when: Option<std::time::SystemTime>) -> String {
    let Some(seconds) = when
        .and_then(|w| std::time::SystemTime::now().duration_since(w).ok())
        .map(|d| d.as_secs())
    else {
        return "Früher verwendet".into();
    };
    match seconds {
        0..120 => "Gerade eben".into(),
        120..3600 => format!("Vor {} Minuten", seconds / 60),
        3600..7200 => "Vor einer Stunde".into(),
        7200..86_400 => format!("Vor {} Stunden", seconds / 3600),
        86_400..172_800 => "Gestern".into(),
        _ => format!("Vor {} Tagen", seconds / 86_400),
    }
}

#[cfg(test)]
mod room_controls_tests;

#[cfg(not(target_os = "android"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Err(error) = launch() {
        eprintln!("{error}");
        let window = ErrorWindow::new()?;
        window.set_message(error.to_string().into());
        window.run()?;
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn application_directory() -> Result<PathBuf, Error> {
    #[cfg(target_os = "ios")]
    return ios_storage::application_directory();
    #[cfg(not(target_os = "ios"))]
    {
        #[cfg(windows)]
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(target_os = "macos")]
        let base =
            std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
        #[cfg(not(any(windows, target_os = "macos")))]
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
        Ok(base.ok_or(Error::Storage)?.join("LocalTake/native"))
    }
}

#[cfg(not(target_os = "android"))]
fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let base = application_directory()?;
    let profile = base.join("profiles/default");
    #[cfg(not(target_os = "ios"))]
    let profile = {
        let mut profile = profile;
        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            if arg == "--data-dir" {
                profile = PathBuf::from(args.next().ok_or(Error::Input)?);
            } else {
                return Err(Error::Input.into());
            }
        }
        profile
    };
    let system_monitor = system_lifecycle::Monitor::start()?;
    launch_with(base, profile, system_monitor.signal())
}

#[cfg(all(target_os = "android", feature = "android-camera-jni-probe"))]
pub(crate) fn android_main(app: slint::android::AndroidApp) {
    android_camera_probe::run(app);
}

#[cfg(all(target_os = "android", feature = "android-video-encoder-probe"))]
pub(crate) fn android_main(app: slint::android::AndroidApp) {
    android_encoder_probe::run(app);
}

#[cfg(all(target_os = "android", feature = "android-video-source-probe"))]
pub(crate) fn android_main(app: slint::android::AndroidApp) {
    android_source_probe::run(app);
}

#[cfg(all(target_os = "android", feature = "android-camera2-source-probe"))]
pub(crate) fn android_main(app: slint::android::AndroidApp) {
    video_source::camera2_probe::run(app);
}

#[cfg(all(
    target_os = "android",
    not(any(
        feature = "android-camera-jni-probe",
        feature = "android-video-encoder-probe",
        feature = "android-video-source-probe",
        feature = "android-camera2-source-probe"
    ))
))]
pub(crate) fn android_main(app: slint::android::AndroidApp) {
    let _context = android_platform::Context::install(app.clone());
    let activity = std::cell::RefCell::new(android_lifecycle::Activity::new());
    let lifecycle = activity.borrow().signal();
    // Android owns this private directory. Never substitute HOME, external
    // storage, a SAF URI or a transient Activity saved-state payload.
    let base = app
        .internal_data_path()
        .filter(|p| p.is_absolute())
        .map(|p| p.join("LocalTake/native"));
    if slint::android::init_with_event_listener(app, move |event| {
        activity.borrow_mut().poll(event);
        if matches!(
            event,
            slint::android::android_activity::PollEvent::Main(
                slint::android::android_activity::MainEvent::Resume { .. }
            )
        ) {
            android_platform::refresh_permission_ui();
        }
    })
    .is_err()
    {
        eprintln!("LocalTake: Android-Oberfläche konnte nicht initialisiert werden.");
        return;
    }
    let result: Result<(), Box<dyn std::error::Error>> = base
        .ok_or(Error::Storage)
        .map_err(Into::into)
        .and_then(|base| {
            let profile = base.join("profiles/default");
            launch_with(base, profile, lifecycle)
        });
    if let Err(error) = result {
        eprintln!("LocalTake: {error}");
        if let Ok(window) = ErrorWindow::new() {
            window.set_message(error.to_string().into());
            let _ = window.run();
        }
    }
}

fn launch_with(
    base: PathBuf,
    profile: PathBuf,
    lifecycle: localtake_native_core::Lifecycle,
) -> Result<(), Box<dyn std::error::Error>> {
    // Saved room files carry their last use as modification time.
    let _ = ROOMS_DIR.set(profile.join("rooms"));
    let _ = TITLES_DIR.set(profile.join("room-titles"));
    let _ = HIDDEN_DIR.set(profile.join("room-hidden"));
    let marker_profile = profile.clone();
    let store = Store::open(profile, base.join("locks"))?;
    #[cfg(target_os = "ios")]
    let ios_folders = ios_storage_ui::Folders::new(&ios_storage::documents_directory()?)?;
    #[cfg(target_os = "ios")]
    let store = store.with_app_private_archive(ios_folders.originals())?;
    let store = Arc::new(store);
    let app = StudioWindow::new()?;
    app.set_server_text(SERVER.into());
    localtake_native_core::diagnostics::set_app(
        &format!("v{} {}", env!("CARGO_PKG_VERSION"), env!("LOCALTAKE_COMMIT")),
        if cfg!(windows) {
            "Windows"
        } else if cfg!(target_os = "macos") {
            "macOS"
        } else if cfg!(target_os = "android") {
            "Android"
        } else if cfg!(target_os = "ios") {
            "iOS"
        } else {
            "Linux"
        },
    );
    app.set_app_version(
        format!(
            "v{} · {}",
            env!("CARGO_PKG_VERSION"),
            env!("LOCALTAKE_COMMIT")
        )
        .into(),
    );
    #[cfg(target_os = "android")]
    let _permission_ui = android_platform::bind(&app);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let about = AboutWindow::new()?;
    let (commands, receiver) = mpsc::channel(16);
    let picker = bind(&app, commands.clone());
    #[cfg(target_os = "ios")]
    ios_storage_ui::bind(&app, commands.clone(), ios_folders, picker.clone());
    #[cfg(target_os = "ios")]
    let documents_ui = ios_documents::bind(&app, picker.clone(), lifecycle.clone());
    #[cfg(target_os = "android")]
    let _documents_ui = android_documents_ui::bind(&app, commands.clone());
    let selection: source_choices::Selection = Default::default();
    #[cfg(target_os = "ios")]
    let audio_sources = ios_audio::scope::Native::new(lifecycle.clone());
    let (stop, stopped) = oneshot::channel();
    #[cfg(any(windows, target_os = "android", target_os = "ios", target_os = "macos"))]
    let session_close = {
        let retiring_selection = selection.clone();
        #[cfg(target_os = "ios")]
        let retiring_audio = audio_sources.clone();
        let owner = Rc::new(std::cell::RefCell::new(session_close::SessionClose::new(
            stop,
            move || {
                // Native retirement may process notifications. Never hold the
                // choice mutex while proving Source/queue/session release.
                #[cfg(target_os = "ios")]
                retiring_audio.retire()?;
                retiring_selection.lock().unwrap().clear()
            },
        )));
        #[cfg(target_os = "ios")]
        {
            let cancelling_audio = audio_sources.clone();
            owner
                .borrow_mut()
                .cancel_before_stop(move || cancelling_audio.cancel());
        }
        owner
    };
    #[cfg(target_os = "ios")]
    let screen_service = ios_screen::normal::bind(&app, selection.clone(), lifecycle.clone())?;
    #[cfg(target_os = "ios")]
    let close_ui = ios_close::bind_with_screen(
        &app,
        session_close.clone(),
        documents_ui.clone(),
        screen_service,
    );
    #[cfg(target_os = "macos")]
    let (_screen_ui, screen_updates) = macos_screen::normal::bind(
        &app,
        session_close.clone(),
        selection.clone(),
        lifecycle.clone(),
    );
    #[cfg(windows)]
    let _screen_ui = screen_ui::bind_with_sources(&app, session_close.clone(), selection.clone());
    #[cfg(target_os = "android")]
    let _screen_ui = screen_ui::bind_with_sources(
        &app,
        session_close.clone(),
        selection.clone(),
        lifecycle.clone(),
    );
    let preview = preview::Hub::new();
    preview_ui::bind(&app, preview.clone(), selection.clone());
    preview_ui::render(&app, &preview.snapshot());
    // Desktop: room sound starts on; mobile keeps its explicit route admission.
    #[cfg(any(windows, target_os = "macos"))]
    let playback = playback::Controls::default().start_on();
    #[cfg(not(any(windows, target_os = "macos")))]
    let playback = playback::Controls::default();
    #[cfg(target_os = "ios")]
    let room_playback = source_choices::ios_playback_factory(
        selection.clone(),
        playback.clone(),
        playback::ios_backend(),
    );
    #[cfg(not(target_os = "ios"))]
    let room_playback = playback::factory(playback.clone());
    let devices = device_ui::bind_with_playback(&app, selection.clone(), playback.clone());
    let _own_sources = own_sources_ui::bind(&app, selection.clone());
    let lobby = lobby_preview::Lobby::bind(&app, selection.clone(), preview.clone());
    bind_room_entry(&app, commands.clone(), lobby.clone());
    markers_ui::bind(&app, commands.clone(), marker_profile);
    // Fill the lobby's camera and microphone lists right away. Listing opens
    // no device; other platforms first need an explicit permission step.
    #[cfg(windows)]
    {
        let weak = app.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(200), move || {
            if let Some(app) = weak.upgrade()
                && app.get_devices_supported()
                && !app.get_source_choice_locked()
            {
                app.invoke_query_devices();
            }
        });
    }
    #[cfg(target_os = "android")]
    let camera_choice_ui =
        android_camera::bind(&app, devices.clone(), lifecycle.clone(), selection.clone());
    #[cfg(target_os = "macos")]
    let permission_ui =
        macos_microphone::bind_sources(&app, devices.clone(), lifecycle.clone(), selection.clone());
    #[cfg(target_os = "macos")]
    let _screen_permission = macos_screen_permission::bind(&app);
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    let _repaint = window_repaint::bind(&app);
    #[cfg(target_os = "ios")]
    let audio_permission_ui = ios_audio::bind_sources(
        &app,
        devices.clone(),
        lifecycle.clone(),
        selection.clone(),
        audio_sources,
    );
    #[cfg(target_os = "ios")]
    let camera_permission_ui = ios_camera::bind_original_sources(
        &app,
        devices.clone(),
        lifecycle.clone(),
        selection.clone(),
    );
    playback_ui::bind(&app, playback.clone());
    playback_ui::render(&app, &playback);
    let video = video_display::Controls::default();
    video_display_ui::bind(&app, video.clone());
    video_display_ui::render(&app, &video);
    let received_screen = video_display::ScreenControls::default();
    video_display_ui::bind_screen(&app, received_screen.clone());
    video_display_ui::render_screen(&app, &received_screen);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    bind_about(&app, &about);
    #[cfg(any(target_os = "android", target_os = "ios"))]
    bind_inline_about(&app);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let weak_about = about.as_weak();
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let weak_close = app.as_weak();
    let closing_devices = devices.clone();
    let closing_lobby = lobby.clone();
    let closing_preview = preview.clone();
    let closing_playback = playback.clone();
    let closing_video = video.clone();
    let closing_received_screen = received_screen.clone();
    #[cfg(target_os = "android")]
    let closing_camera_choice = camera_choice_ui.clone();
    #[cfg(target_os = "ios")]
    let closing_audio_permission = audio_permission_ui.clone();
    #[cfg(target_os = "ios")]
    let closing_camera_permission = camera_permission_ui.clone();
    #[cfg(target_os = "ios")]
    let closing_session = close_ui.clone();
    #[cfg(any(windows, target_os = "android", target_os = "macos"))]
    let closing_screen = _screen_ui.clone();
    #[cfg(target_os = "macos")]
    let closing_permission = permission_ui.clone();
    app.window().on_close_requested(move || {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if let Some(app) = weak_close.upgrade()
            && app.get_about_visible()
        {
            app.set_about_visible(false);
            return slint::CloseRequestResponse::KeepWindowShown;
        }
        #[cfg(target_os = "macos")]
        closing_permission.shutdown();
        #[cfg(target_os = "android")]
        if let Some(camera) = &closing_camera_choice {
            camera.shutdown();
        }
        #[cfg(target_os = "ios")]
        closing_camera_permission.shutdown();
        #[cfg(target_os = "ios")]
        closing_audio_permission.shutdown();
        picker.shutdown();
        closing_lobby.shutdown();
        closing_devices.shutdown();
        closing_preview.shutdown();
        closing_playback.shutdown();
        closing_video.shutdown();
        closing_received_screen.shutdown();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(about) = weak_about.upgrade() {
            let _ = about.hide();
        }
        #[cfg(any(windows, target_os = "android", target_os = "macos"))]
        {
            closing_screen.request_close();
            slint::CloseRequestResponse::KeepWindowShown
        }
        #[cfg(target_os = "ios")]
        {
            closing_session.request_close();
            slint::CloseRequestResponse::KeepWindowShown
        }
        #[cfg(not(any(windows, target_os = "android", target_os = "ios", target_os = "macos")))]
        {
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        }
    });
    let (state, mut snapshots) = watch::channel(Snapshot::default());
    let weak_app = app.as_weak();
    let queued = Arc::new(AtomicBool::new(false));
    let worker_commands = commands.clone();
    // Retain the profile lease until every application-owned worker has joined.
    let worker_store = store.clone();
    // Install the native window/event-loop proxy before either UI bridge can
    // submit callbacks from the session thread.
    app.show()?;
    #[cfg(all(test, windows))]
    screen_ui::consent_tests::install(&app, selection.clone(), _screen_ui.clone());
    let worker = std::thread::Builder::new()
        .name("localtake-session".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async move {
                let mut actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
                    worker_store,
                    receiver,
                    state,
                    media_recorder::factory(selection, Some(preview.clone())),
                    Some(video_display::attach_screen(video_display::attach(
                        room_playback,
                        video.clone(),
                    ), received_screen.clone())),
                    lifecycle,
                ));
                let actor_result = tokio::select! {
                    result = &mut actor => Some(result),
                    _ = stopped => None,
                    _ = playback_ui::forward(weak_app.clone(), playback.clone()) => None,
                    _ = video_display_ui::forward(
                        weak_app.clone(), video.clone(), received_screen.clone(), preview,
                    ) => None,
                    _ = async {
                        #[cfg(target_os = "macos")]
                        macos_screen::normal::forward(weak_app.clone(), screen_updates).await;
                        #[cfg(not(target_os = "macos"))]
                        std::future::pending::<()>().await;
                    } => None,
                    _ = async {
                        while snapshots.changed().await.is_ok() {
                            // At most one pending UI callback, even while a native
                            // dialog stalls the event loop. Read the newest model
                            // when the callback runs instead of queueing snapshots.
                            if queued.swap(true, Ordering::AcqRel) { continue; }
                            let latest = snapshots.clone();
                            let pending = queued.clone();
                            if weak_app.upgrade_in_event_loop(move |app| {
                                pending.store(false, Ordering::Release);
                                render(&app, latest.borrow().clone());
                            }).is_err() { break; }
                        }
                    } => None,
                };
                let actor_result = if let Some(result) = actor_result {
                    result
                } else {
                    // Keep the runtime alive until the session has closed its
                    // transports and released the identity lease itself.
                    let _ = worker_commands.send(Command::Shutdown).await;
                    actor.await
                };
                actor_result.map_err(std::io::Error::other)
            })?;
            Ok::<(), std::io::Error>(())
        })?;
    #[cfg(any(windows, target_os = "android", target_os = "ios", target_os = "macos"))]
    session_close.borrow_mut().attach(worker);
    let result = app.run();
    lobby.join();
    #[cfg(target_os = "ios")]
    camera_permission_ui.shutdown();
    #[cfg(target_os = "ios")]
    audio_permission_ui.shutdown();
    #[cfg(target_os = "macos")]
    permission_ui.shutdown();
    devices.shutdown();
    #[cfg(any(windows, target_os = "android", target_os = "macos"))]
    let session_result = _screen_ui.finish_session();
    #[cfg(target_os = "ios")]
    let session_result = close_ui.finish_session();
    #[cfg(not(any(windows, target_os = "android", target_os = "ios", target_os = "macos")))]
    let _ = stop.send(());
    devices.join();
    #[cfg(not(any(windows, target_os = "android", target_os = "ios", target_os = "macos")))]
    worker
        .join()
        .map_err(|_| "Native session thread failed")??;
    #[cfg(any(windows, target_os = "android", target_os = "ios", target_os = "macos"))]
    session_result?;
    result?;
    Ok(())
}

fn submit(
    app: &slint::Weak<StudioWindow>,
    commands: &mpsc::Sender<Command>,
    command: Command,
    busy: bool,
) -> bool {
    if app
        .upgrade()
        .is_some_and(|app| app.get_application_closing())
    {
        return false;
    }
    if app
        .upgrade()
        .is_some_and(|app| app.get_document_export_active())
        && !matches!(
            command,
            Command::Disconnect | Command::Shutdown | Command::CancelExport
        )
    {
        return false;
    }
    #[cfg(any(windows, target_os = "android", target_os = "macos"))]
    if app.upgrade().is_some_and(|app| {
        app.get_screen_closing()
            || (app.get_screen_handover_pending()
                && !matches!(command, Command::Disconnect | Command::CancelExport))
    }) {
        return false;
    }
    let command = if matches!(
        command,
        Command::Create { .. } | Command::Join { .. } | Command::Resume { .. } | Command::Reconnect
    ) {
        match app.upgrade() {
            Some(app) if app.get_lifecycle_reopen_required() => {
                let Ok(generation) = app.get_lifecycle_generation().parse::<u64>() else {
                    return false;
                };
                Command::ConfirmLifecycle {
                    generation,
                    command: Box::new(command),
                }
            }
            _ => command,
        }
    } else {
        command
    };
    let ok = commands.try_send(command).is_ok();
    if let Some(app) = app.upgrade() {
        if ok {
            if busy {
                app.set_busy(true);
            }
            app.set_error("".into());
        } else {
            app.set_error("Anfrage noch nicht übernommen. Bitte erneut versuchen.".into());
        }
    }
    ok
}

/// Room entry always releases the lobby device check first, so the room opens
/// camera and microphone only after the lobby has closed them.
fn bind_room_entry(
    app: &StudioWindow,
    sender: mpsc::Sender<Command>,
    lobby: Rc<lobby_preview::Lobby>,
) {
    let entry = move |app: &StudioWindow, command: Command| {
        let (weak, tx) = (app.as_weak(), sender.clone());
        lobby.enter(app, move || {
            submit(&weak, &tx, command, true);
        });
    };
    let (weak, enter) = (app.as_weak(), entry.clone());
    app.on_create_room(move |server, name, room_name| {
        if let Some(app) = weak.upgrade() {
            enter(
                &app,
                Command::Create {
                    server: server.into(),
                    name: name.into(),
                    room_name: room_name.into(),
                },
            );
        }
    });
    let (weak, enter) = (app.as_weak(), entry.clone());
    app.on_join_room(move |link, name| {
        if let Some(app) = weak.upgrade() {
            enter(
                &app,
                Command::Join {
                    link: link.into(),
                    name: name.into(),
                },
            );
        }
    });
    let weak = app.as_weak();
    app.on_resume_room(move |key| {
        if let Some(app) = weak.upgrade() {
            entry(&app, Command::Resume { key: key.into() });
        }
    });
}

pub(crate) fn bind(
    app: &StudioWindow,
    sender: mpsc::Sender<Command>,
) -> Rc<folder_picker::FolderPicker> {
    let archive_sender_for_export = sender.clone();
    let picker = Rc::new(folder_picker::FolderPicker::default());
    app.set_folder_picker_supported(picker.supported());
    let (weak_picker, picker_state, picker_sender) =
        (app.as_weak(), picker.clone(), sender.clone());
    app.on_browse_archive(move |current| {
        let Some(app) = weak_picker.upgrade() else { return; };
        if picker_state.closing() || app.get_folder_picker_open() { return; }
        if app.get_connected() || app.get_busy() {
            app.set_error("Zum Wechseln der Originalablage den Raum trennen und laufende Dateiarbeit abwarten.".into());
            return;
        }
        app.set_folder_picker_open(true);
        app.set_error("".into());
        let selected = picker_state.select(app.window(), &current, "Originalablage auswählen");
        app.set_folder_picker_open(false);
        if picker_state.closing() { return; }
        match selected {
            Ok(Some(directory)) => {
                submit(&weak_picker, &picker_sender, Command::Archive { directory: Some(directory) }, true);
            },
            Ok(None) => {},
            Err(error) => app.set_error(error.into()),
        }
    });

    // Direct room entry; launch_with() replaces these with bind_room_entry(),
    // which releases the lobby device check first.
    let (weak, tx) = (app.as_weak(), sender.clone());
    app.on_create_room(move |server, name, room_name| {
        submit(
            &weak,
            &tx,
            Command::Create {
                server: server.into(),
                name: name.into(),
                room_name: room_name.into(),
            },
            true,
        );
    });
    let (weak, tx) = (app.as_weak(), sender.clone());
    app.on_join_room(move |link, name| {
        submit(
            &weak,
            &tx,
            Command::Join {
                link: link.into(),
                name: name.into(),
            },
            true,
        );
    });
    let (weak, tx) = (app.as_weak(), sender.clone());
    app.on_resume_room(move |key| {
        submit(&weak, &tx, Command::Resume { key: key.into() }, true);
    });
    let weak = app.as_weak();
    app.on_forget_room(move |key| {
        let Some(app) = weak.upgrade() else { return };
        if !hide_room(&key) {
            app.set_error("Raum konnte nicht aus der Liste genommen werden.".into());
            return;
        }
        let rows: Vec<SavedRoomRow> = app
            .get_saved_rooms()
            .iter()
            .filter(|row| row.key != key)
            .collect();
        app.set_saved_rooms(ModelRc::new(VecModel::from(rows)));
    });
    let (weak, tx) = (app.as_weak(), sender.clone());
    app.on_disconnect_room(move || {
        submit(&weak, &tx, Command::Disconnect, true);
    });
    let (weak, tx) = (app.as_weak(), sender.clone());
    app.on_reconnect_room(move || {
        submit(&weak, &tx, Command::Reconnect, true);
    });
    let (weak, tx) = (app.as_weak(), sender.clone());
    app.on_send_chat(move |text| match Command::chat(&text) {
        Ok(command) => submit(&weak, &tx, command, false),
        Err(error) => {
            if let Some(app) = weak.upgrade() {
                app.set_error(error.to_string().into());
            }
            false
        }
    });
    let weak = app.as_weak();
    let archive_sender = sender.clone();
    app.on_choose_archive(move |directory| {
        if weak
            .upgrade()
            .is_some_and(|app| app.get_document_export_active())
        {
            return;
        }
        submit(
            &weak,
            &archive_sender,
            Command::Archive {
                directory: if directory.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(directory.as_str()))
                },
            },
            true,
        );
    });
    let weak = app.as_weak();
    let (weak_sync, tx) = (app.as_weak(), sender.clone());
    app.on_sync_archive(move || {
        submit(&weak_sync, &tx, Command::SyncArchive, false);
    });
    let (weak_prepare, tx) = (app.as_weak(), sender.clone());
    app.on_prepare_recording(move || {
        if weak_prepare
            .upgrade()
            .is_some_and(|app| app.get_can_prepare())
        {
            submit(
                &weak_prepare,
                &tx,
                Command::RecordPrepare {
                    command_id: uuid::Uuid::new_v4(),
                },
                false,
            );
        }
    });
    let (weak_resume, tx) = (app.as_weak(), sender.clone());
    app.on_resume_recording(move || {
        if let Some(app) = weak_resume.upgrade()
            && let Ok(recording_id) = uuid::Uuid::parse_str(app.get_resume_recording_id().as_str())
        {
            submit(
                &weak_resume,
                &tx,
                Command::RecordResume { recording_id },
                false,
            );
        }
    });
    let (weak_stop, tx) = (app.as_weak(), sender.clone());
    app.on_stop_recording(move || {
        let Some(app) = weak_stop.upgrade() else {
            return;
        };
        if !app.get_can_stop() {
            return;
        }
        if let Ok(recording_id) = uuid::Uuid::parse_str(app.get_recording_id().as_str()) {
            submit(
                &weak_stop,
                &tx,
                Command::RecordStop {
                    command_id: uuid::Uuid::new_v4(),
                    recording_id,
                },
                false,
            );
        }
    });
    app.on_choose_quality(move |index| {
        let quality = match index {
            0 => Quality::P720,
            2 => Quality::P2160,
            _ => Quality::P1080,
        };
        submit(&weak, &sender, Command::Quality(quality), false);
    });
    web_archive_check_ui::bind(app, archive_sender_for_export.clone(), picker.clone());
    export_ui::bind(app, archive_sender_for_export, picker.clone());
    picker
}

pub(crate) fn bind_about(app: &StudioWindow, about: &AboutWindow) {
    let weak = about.as_weak();
    app.on_open_about(move || {
        if let Some(about) = weak.upgrade() {
            let _ = about.show();
        }
    });
}

pub(crate) fn bind_inline_about(app: &StudioWindow) {
    app.set_inline_about(true);
    let weak = app.as_weak();
    app.on_open_about(move || {
        if let Some(app) = weak.upgrade() {
            app.set_about_visible(true);
        }
    });
}

pub(crate) fn render(app: &StudioWindow, state: Snapshot) {
    markers_ui::render(app, &state);
    // Before fields move out of the snapshot below (host diagnostics).
    let diagnoses: std::collections::HashMap<_, _> = state
        .participants
        .iter()
        .map(|p| (p.id, diagnostics_ui::describe(&state, p.id)))
        .collect();
    if app.get_application_closing() {
        return;
    }
    #[cfg(any(windows, target_os = "macos"))]
    if app.get_screen_closing() {
        return;
    }
    app.set_lifecycle_generation(state.lifecycle.generation.to_string().into());
    app.set_lifecycle_reopen_required(state.lifecycle.reopen_required);
    app.set_lifecycle_notice(state.lifecycle.notice().into());
    use localtake_native_core::recording::Phase;
    app.invoke_update_camera_recovery(
        state
            .recorder
            .previous_camera_id
            .as_deref()
            .unwrap_or_default()
            .into(),
    );
    export_ui::render(app, &state);
    web_archive_check_ui::render(app, &state);
    video_display_ui::participants(app, &state);
    let host = state
        .participants
        .iter()
        .any(|p| Some(p.id) == state.participant_id && p.role == "host");
    let stop_recording_id = state.record_stop_target();
    let resume_recording_id = state.resume_recording_id();
    app.set_resume_recording_id(
        resume_recording_id
            .map(|id| id.to_string())
            .unwrap_or_default()
            .into(),
    );
    #[cfg(target_os = "macos")]
    app.set_macos_screen_take_active(matches!(
        state.recorder.phase,
        Phase::Preparing | Phase::Prepared | Phase::Recording | Phase::Finalizing
    ));
    app.set_can_prepare(
        state.connected
            && !state.busy
            && host
            && state.archive.available
            && ((state.clock.synchronized && state.recorder.source_ready)
                || state
                    .participants
                    .iter()
                    .any(|p| p.role == "guest" && p.connected && p.ready))
            && matches!(
                state.recorder.phase,
                Phase::Idle | Phase::Finished | Phase::Unavailable
            )
            && state
                .room_take
                .as_ref()
                .is_none_or(|take| matches!(take.phase.as_str(), "done" | "cancelled")),
    );
    app.set_can_stop(stop_recording_id.is_some());
    app.set_recording_id(
        stop_recording_id
            .map(|id| id.to_string())
            .unwrap_or_default()
            .into(),
    );
    let label = match state.recorder.phase {
        Phase::Unavailable => "Keine Aufnahmequelle für diesen Raum freigegeben.",
        Phase::Idle => "Quellen gewählt. Geräteformate werden beim Vorbereiten geprüft.",
        Phase::Preparing => "Quellen und lokale Speicherung werden vorbereitet …",
        Phase::Prepared => "Alle Quellen vorbereitet. Warte auf gemeinsamen Start.",
        Phase::Recording => "Aufnahme läuft lokal.",
        Phase::Finalizing => "Quellen werden beendet und Originale werden gesichert …",
        Phase::Finished => "Aufnahme beendet.",
    };
    let saved = state
        .recorder
        .status
        .as_ref()
        .map(|s| {
            s.sources
                .iter()
                .map(|source| {
                    use localtake_native_core::originals::{Kind, SourceState};
                    let status = match source.state {
                        SourceState::Recording
                            if source.kind == Kind::Video && source.captured_seconds == 0. =>
                        {
                            "läuft an"
                        }
                        SourceState::Recording => "läuft",
                        SourceState::Finalizing => "wird gesichert",
                        SourceState::Saved if state.recorder.phase == Phase::Recording => {
                            "lokal gesichert"
                        }
                        SourceState::Saved => "vollständig",
                        SourceState::Partial => "Teilbestand",
                        SourceState::Failed => "fehlgeschlagen",
                    };
                    format!(
                        "{}: {status} · {:.2} s gesichert{}",
                        source.label,
                        source.saved_seconds,
                        source
                            .error
                            .as_ref()
                            .or(source.warning.as_ref())
                            .map(|e| format!("\n{e}"))
                            .unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let excluded = state
        .room_take
        .as_ref()
        .map(|take| {
            take.excluded
                .iter()
                .map(|(id, reason)| {
                    let name = state
                        .participants
                        .iter()
                        .find(|peer| peer.id == *id)
                        .map_or("Teilnehmer", |peer| peer.name.as_str());
                    format!("{name} nimmt nicht auf: {reason}")
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    app.set_recording_status(
        format!("{label}\n{}\n{saved}\n{excluded}", state.recorder.reason)
            .trim()
            .into(),
    );
    // Display only: one short status line, the take phase and its times.
    let take_phase = state.room_take.as_ref().map(|t| t.phase.as_str());
    let sources = state
        .recorder
        .status
        .as_ref()
        .map(|s| &s.sources[..])
        .unwrap_or(&[]);
    let mut active = sources.iter().filter(|source| {
        source.state == localtake_native_core::originals::SourceState::Recording
            && source.error.is_none()
            && source.captured_seconds > 0.
    });
    let has_own_media = active.clone().next().is_some();
    let phase = match state.recorder.phase {
        Phase::Finalizing => 3,
        Phase::Recording => 2,
        Phase::Preparing | Phase::Prepared => 1,
        _ => 0,
    };
    let shared_phase = match take_phase {
        Some("preparing") => 1,
        Some("recording") => 2,
        Some("stopping") => 3,
        _ => 0,
    };
    app.set_recording_phase(phase);
    app.set_own_media_recording(phase == 2 && has_own_media);
    app.set_room_recording_phase(shared_phase);
    app.set_group_stop_pending(state.group_stop_pending);
    let clock = |seconds: f64| {
        let s = seconds.max(0.) as u64;
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    app.set_recording_time(
        clock(sources.iter().map(|s| s.captured_seconds).fold(0., f64::max)).into(),
    );
    app.set_saved_time(
        if sources.is_empty() {
            String::new()
        } else {
            let saved = sources
                .iter()
                .filter(|s| {
                    phase != 2 || s.state != localtake_native_core::originals::SourceState::Saved
                })
                .map(|s| s.saved_seconds)
                .reduce(f64::min);
            clock(
                saved.unwrap_or_else(|| sources.iter().map(|s| s.saved_seconds).fold(0., f64::max)),
            )
        }
        .into(),
    );
    let failed = sources.iter().find(|s| s.error.is_some());
    let waiting = state
        .participants
        .iter()
        .find(|p| p.connected && !p.ready && Some(p.id) != state.participant_id);
    let (short, tone) = if state.group_stop_pending && !state.connected {
        ("Raumstopp wird bei Verbindung geprüft.".into(), 2)
    } else if let Some(since) = state.recorder.camera_gap_since {
        (format!("Kamera fehlt seit {} s", since.elapsed().as_secs()), 2)
    } else if let Some(source) = failed {
        (format!("Spur ausgefallen: {}", source.label), 3)
    } else if resume_recording_id.is_some() {
        ("Lokale Aufnahme unterbrochen".into(), 2)
    } else if phase == 1 || shared_phase == 1 {
        ("Aufnahme wird vorbereitet …".into(), 0)
    } else if phase == 2 && has_own_media {
        if active.all(|source| source.kind == localtake_native_core::originals::Kind::Audio) {
            ("Eigene Aufnahme läuft · nur Ton".into(), 0)
        } else {
            ("Eigene Aufnahme läuft".into(), 0)
        }
    } else if phase == 3 {
        ("Eigene Originale werden gesichert …".into(), 0)
    } else if shared_phase == 2 {
        ("Raum nimmt auf · du nicht".into(), 2)
    } else if shared_phase == 3 {
        ("Raum sichert Originale …".into(), 0)
    } else if state.recorder.phase == Phase::Finished
        && state.recorder.status.as_ref().is_some_and(|status| {
            status.state == localtake_native_core::originals::SourceState::Partial
        })
    {
        ("Aufnahme als Teilbestand gesichert".into(), 2)
    } else if state.room_take.as_ref().is_some_and(|take| {
        take.phase == "done"
            && take.participants.iter().any(|id| {
                !state.participants.iter().any(|peer| {
                    peer.id == *id
                        && peer.recording.as_ref().is_some_and(|status| {
                            status.recording_id == Some(take.id)
                                && matches!(status.state.as_str(), "saved" | "partial" | "failed")
                        })
                })
            })
    }) {
        ("Raum freigegeben · Originale stehen aus".into(), 2)
    } else if !state.session_open {
        (String::new(), 0)
    } else if !state.connected {
        ("Verbindung unterbrochen".into(), 2)
    } else if !state.archive.available {
        ("Noch nicht bereit: Aufnahmeordner fehlt".into(), 2)
    } else if !state.recorder.source_ready && !app.get_can_prepare() {
        (
            "Noch nicht bereit: keine Kamera und kein Mikrofon gewählt".into(),
            2,
        )
    } else if !host {
        ("Der Host startet die Aufnahme".into(), 0)
    } else if !state.clock.synchronized && !app.get_can_prepare() {
        ("Raumzeit wird abgeglichen …".into(), 0)
    } else if app.get_can_prepare() {
        match waiting {
            Some(p) => (format!("Bereit · {} richtet noch Geräte ein", p.name), 1),
            None => ("Bereit zur Aufnahme".into(), 1),
        }
    } else {
        ("Warte auf den Abschluss der letzten Aufnahme".into(), 0)
    };
    app.set_status_short(short.into());
    app.set_status_tone(tone);
    app.set_connected(state.connected);
    app.set_source_choice_locked(
        state.session_open
            || state.busy
            || state.export.running
            || state.web_archive_check.running
            || state.web_original_check.running
            || state.original_repair.running,
    );
    app.set_screen_live_allowed(state.session_open && state.live_screen.allowed);
    app.set_screen_live_enabled(state.live_screen.enabled);
    app.set_screen_live_error(state.live_screen.error.clone().into());
    app.set_screen_live_status(
        if !state.session_open || !state.live_screen.allowed {
            "Screen live für diesen Raum nicht freigegeben."
        } else if !state.live_screen.enabled {
            "Screen live pausiert."
        } else if state.live_screen.active {
            "Screen live wird gesendet."
        } else if app.get_android_screen_controls() {
            "Screen live wird vorbereitet. Vor einer Originalaufnahme wird die Live-Quelle vollständig übergeben."
        } else {
            "Screen live wird vorbereitet."
        }
        .into(),
    );
    app.set_live_allowed(state.session_open && state.live_camera.allowed);
    app.set_live_enabled(state.live_camera.enabled);
    app.set_audio_allowed(state.session_open && state.live_audio.allowed);
    app.set_audio_enabled(state.live_audio.enabled);
    app.set_audio_error(state.live_audio.error.into());
    app.set_audio_status(
        if !state.session_open || !state.live_audio.allowed {
            "Live-Audio ist ausgeschaltet. Freigabe vor dem Raumöffnen wählen."
        } else if !state.live_audio.enabled {
            "Live-Audio pausiert. Eine laufende Originalaufnahme läuft weiter."
        } else if state.live_audio.active {
            "Live-Audio wird an die Raumteilnehmer gesendet."
        } else {
            "Live-Audio wird vorbereitet. Bei einem Fehler pausieren und erneut freigeben."
        }
        .into(),
    );
    app.set_live_error(state.live_camera.error.into());
    app.set_live_status(
        if !state.session_open || !state.live_camera.allowed {
            "Live ist ausgeschaltet. Freigabe vor dem Raumöffnen wählen."
        } else if !state.live_camera.enabled {
            "Live-Kamera pausiert. Eine laufende Originalaufnahme läuft weiter."
        } else if state.live_camera.active {
            "Live-Kamera sendet an die Raumteilnehmer."
        } else {
            "Live-Kamera wird vorbereitet. Bei einem Fehler außerhalb einer Aufnahme pausieren und erneut freigeben."
        }
        .into(),
    );
    app.set_busy(
        state.busy
            || state.export.running
            || state.web_archive_check.running
            || state.web_original_check.running
            || state.original_repair.running,
    );
    app.set_clock_status(if !state.connected {
        "Raumzeit noch nicht abgeglichen.".into()
    } else if state.clock.synchronized {
        format!("Raumzeit geschätzt · {} Messungen · Unsicherheit ca. {:.1} ms. Geräteverzögerung nicht gemessen.", state.clock.samples, state.clock.uncertainty_ms.unwrap_or(0.)).into()
    } else {
        "Raumzeit wird abgeglichen. Noch kein ausreichend aktueller und genauer Zeitbezug.".into()
    });
    app.set_status(state.status.into());
    app.set_error(state.error.into());
    app.set_catalog_warning(state.catalog_warning.into());
    app.set_archive_directory(state.archive.directory.into());
    app.set_archive_available(state.archive.available);
    app.set_archive_status(
        if state.archive.available {
            "Aufnahmeordner geprüft. Deine Originale werden lokal gesichert und gehen danach an den Host; als Host empfängst du die Originale der Gäste. Lokale Originale bleiben erhalten."
        } else {
            "Kein Aufnahmeordner gewählt."
        }
        .into(),
    );
    app.set_archive_error(state.archive.error.into());
    let readable_originals: std::collections::HashSet<_> = state
        .archive
        .entries
        .iter()
        .filter(|e| e.recording.is_some())
        .map(|e| (e.recording_id, e.participant_id))
        .collect();
    app.set_archive_catalog(
        state
            .archive
            .entries
            .iter()
            .map(|entry| {
                format!(
                    "{} · {} · {} · {}{}",
                    entry
                        .recording
                        .as_ref()
                        .map(|r| r.participant_name.as_str())
                        .unwrap_or("Metadaten nicht lesbar"),
                    entry.recording_id,
                    entry.participant_id,
                    match entry.completion {
                        localtake_native_core::originals::CompletionMetadata::Unchecked => "Abschlussbeleg noch nicht zugeordnet",
                        localtake_native_core::originals::CompletionMetadata::Missing => "Abschlussbeleg fehlt · Aufnahme möglicherweise unterbrochen",
                        localtake_native_core::originals::CompletionMetadata::Unreadable => "Abschlussbeleg nicht lesbar oder ungültig",
                        localtake_native_core::originals::CompletionMetadata::Partial => "Abschlussbeleg: Teilbestand oder offener Abschluss",
                        localtake_native_core::originals::CompletionMetadata::SourcesSaved => "Abschlussbeleg: Quellen als gespeichert gemeldet · Medien nicht neu geprüft",
                    },
                    entry
                        .issue
                        .as_ref()
                        .map(|s| format!(" · {s}"))
                        .unwrap_or_default()
                )
            })
            .chain(state.archive.sessions.iter().map(|entry| {
                if let Some(manifest)=&entry.manifest {
                    let missing=manifest.participants.iter().filter(|p|!readable_originals.contains(&(manifest.recording_id,p.id))).count();
                    format!("Sitzungsroster {} · {} erwartet, {} ohne lesbare Aufnahmemetadaten. Medien und Vollständigkeit nicht neu geprüft.", manifest.recording_id, manifest.participants.len(), missing)
                } else {format!("Sitzungsroster {} · {}",entry.recording_id,entry.issue.as_deref().unwrap_or("Metadaten nicht lesbar"))}
            }))
            .chain(state.archive.web_archives.entries.iter().map(|entry| {
                let kind=match entry.kind {localtake_native_core::originals::WebCatalogKind::Archive=>"Web-Archivbeleg",localtake_native_core::originals::WebCatalogKind::Transfer=>"Web-Übertragungsbeleg"};
                if let Some(r)=&entry.recording {
                    format!("{kind} · {} · {} · {} · {}/{} · laut Beleg {} Mediendatei(en) / {} Bytes · {}{} · Integrität und Belegfingerprint nicht neu geprüft.",r.participant_name,r.recording_id,r.participant_id,entry.path[0],entry.path[1],entry.declared_media_files,entry.declared_media_bytes,if entry.declared_complete==Some(true){"laut Beleg vollständig"}else{"laut Beleg Teilbestand"},entry.destination_id.map(|id|format!(" · angegebenes Ziel {id}")).unwrap_or_default())
                }else{format!("{kind} · {} · {}/{} · {} · {}",entry.participant_id,entry.path.join("/"),entry.catalog_file,"Metadaten nicht lesbar",entry.issue.as_deref().unwrap_or("Beleg ungeprüft"))}
            }))
            .chain(state.archive.web_archives.issues.iter().map(|issue|format!("Web-Bestandsübersicht: {issue}")))
            .chain(state.archive.web_archives.limited.then_some("Web-Bestandsübersicht begrenzt; weitere Belege können fehlen. Native Originalbestände bleiben getrennt.".to_owned()))
            .collect::<Vec<_>>()
            .join("\n")
            .into(),
    );
    app.set_is_host(
        state
            .participants
            .iter()
            .any(|p| Some(p.id) == state.participant_id && p.role == "host"),
    );
    if let Some(active) = &state.active {
        remember_room_title(&active.key, &state.room_name);
        // A room in use belongs on the list again.
        unhide_room(&active.key);
    }
    app.set_identity(
        state
            .active
            .map(|r| format!("{} · {} · Raum {}", state.room_name, r.server, r.room_id))
            .unwrap_or_default()
            .into(),
    );
    app.set_invite_link(state.invite_link.into());
    app.set_quality_index(match state.quality {
        Some(Quality::P720) => 0,
        Some(Quality::P2160) => 2,
        _ => 1,
    });
    let people: Vec<_> = state
        .participants
        .iter()
        .map(|p| {
            let direct = state
                .links
                .iter()
                .find(|link| link.peer_id == p.id)
                .map(|link| {
                    let status = if link.control_open && link.files_open {
                        if link.archive_status.is_empty() {
                            " · Direktverbindung bereit".to_owned()
                        } else {
                            format!(" · {}", link.archive_status)
                        }
                    } else {
                        " · Direktverbindung wird aufgebaut".to_owned()
                    };
                    let errors = [&link.camera_error, &link.audio_error]
                        .into_iter()
                        .filter(|e| !e.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if errors.is_empty() {
                        status
                    } else {
                        format!("{status}\n{errors}")
                    }
                })
                .unwrap_or_default();
            let detail = format!(
                "{} · {}{}",
                if p.role == "host" { "Host" } else { "Gast" },
                if p.connected { "verbunden" } else { "getrennt" },
                direct,
            );
            (p, detail)
        })
        .collect();
    app.set_participants(
        people
            .iter()
            .map(|(p, detail)| format!("{} · {detail}", p.name))
            .collect::<Vec<_>>()
            .join("\n")
            .into(),
    );
    let people: Vec<_> = people
        .into_iter()
        .map(|(p, detail)| ParticipantRow {
            name: p.name.clone().into(),
            detail: detail.into(),
            connected: p.connected,
            own: Some(p.id) == state.participant_id,
            initial: p.name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into()).into(),
            role: if p.role == "host" { "Host" } else { "Gast" }.into(),
            state: if !p.connected {
                "Offline"
            } else if p.ready {
                "Bereit"
            } else {
                "Richtet ein"
            }
            .into(),
            transfer: state
                .links
                .iter()
                .find(|link| link.peer_id == p.id)
                .map(|link| link.archive_status.clone())
                .unwrap_or_default()
                .into(),
            progress: state
                .links
                .iter()
                .find(|link| link.peer_id == p.id)
                .and_then(|link| link.archive_progress)
                .filter(|(_, total)| *total > 0)
                .map_or(-1., |(done, total)| (done as f64 / total as f64) as f32),
            done: state
                .links
                .iter()
                .any(|link| link.peer_id == p.id && link.archive_done),
            diagnosis: diagnoses.get(&p.id).cloned().unwrap_or_default().into(),
        })
        .collect();
    app.set_transfer_count(people.iter().filter(|r| !r.transfer.is_empty()).count() as i32);
    // Snapshots are frequent; replace the rows only when they changed.
    let shown = app.get_participant_rows();
    if shown.row_count() != people.len() || shown.iter().zip(&people).any(|(a, b)| a != *b) {
        app.set_participant_rows(ModelRc::new(VecModel::from(people)));
    }
    app.set_room_label(state.room_name.clone().into());
    app.set_chat(
        state
            .chat
            .iter()
            .map(|c| format!("{}: {}", c.name, c.text))
            .collect::<Vec<_>>()
            .join("\n")
            .into(),
    );
    // Chat as a list: name small, text below, own messages marked.
    let rows: Vec<ChatRow> = state
        .chat
        .iter()
        .map(|c| ChatRow {
            name: c.name.clone().into(),
            text: c.text.clone().into(),
            own: Some(c.from) == state.participant_id,
        })
        .collect();
    let shown = app.get_chat_rows();
    if shown.row_count() != rows.len() || shown.iter().zip(&rows).any(|(a, b)| a != *b) {
        app.set_chat_rows(ModelRc::new(VecModel::from(rows)));
    }
    // Newest first, titled with the room name; time and own name below. The
    // participant name of the newest room prefills the name field once.
    let mut used: Vec<_> = state
        .saved_rooms
        .into_iter()
        .filter(|r| !room_hidden(&r.key))
        .map(|r| (room_last_used(&r.key), r))
        .collect();
    used.sort_by(|a, b| b.0.cmp(&a.0));
    if !app.get_name_prefilled() {
        if let Some((_, first)) = used.first() {
            if app.get_participant_name().is_empty() && !first.name.trim().is_empty() {
                app.set_participant_name(first.name.trim().into());
            }
            app.set_name_prefilled(true);
        }
    }
    let rows = used
        .into_iter()
        .map(|(when, r)| SavedRoomRow {
            name: room_title(&r.key).unwrap_or_else(|| "Raumname unbekannt".into()).into(),
            detail: format!(
                "{} · {}",
                ago(when),
                if r.name.trim().is_empty() { "ohne Namen" } else { r.name.trim() }
            )
            .into(),
            label: format!("{} · {} · {}", r.name, r.server, r.room_id).into(),
            server: r.server.to_string().into(),
            key: r.key.into(),
        })
        .collect::<Vec<_>>();
    // Snapshots are frequent; a new model would rebuild the listed rooms.
    let saved = app.get_saved_rooms();
    if saved.row_count() != rows.len() || saved.iter().zip(&rows).any(|(a, b)| a != *b) {
        app.set_saved_rooms(ModelRc::new(VecModel::from(rows)));
    }
    #[cfg(target_os = "macos")]
    app.invoke_refresh_macos_screen();
}
