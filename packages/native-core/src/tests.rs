use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{fs, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};
use uuid::Uuid;
#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "app_private_archive_tests.rs"]
mod app_private_archive_tests;
#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "original_import_ui_actor_tests.rs"]
mod original_import_ui_actor_tests;
#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "partial_import_ui_actor_tests.rs"]
mod partial_import_ui_actor_tests;
#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "web_archive_check_actor_tests.rs"]
mod web_archive_check_actor_tests;
#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "web_original_ui_actor_tests.rs"]
mod web_original_ui_actor_tests;
#[cfg(all(feature = "rtc", feature = "originals"))]
#[path = "web_publication_ui_actor_tests.rs"]
mod web_publication_ui_actor_tests;

fn room() -> SavedRoom {
    SavedRoom {
        version: 1,
        endpoint: Endpoint::parse("http://localhost:3123").unwrap(),
        name: "Native".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "test-session-token".into(),
            invite_token: Some("test-invite-token".into()),
        },
    }
}

#[test]
fn origins_and_invites_cannot_smuggle_credentials_or_change_rooms() {
    for url in [
        "http://remote.example/",
        "https://user:secret@example.org/",
        "https://example.org/?token=secret",
        "https://example.org/#invite=secret",
        "https://example.org/subpath",
        "file:///tmp/test",
    ] {
        assert!(Endpoint::parse(url).is_err());
    }
    for url in [
        "https://example.org",
        "http://127.0.0.1:3000",
        "http://[::1]:3000",
    ] {
        assert!(Endpoint::parse(url).is_ok());
    }
    let saved = room();
    let token = format!(
        "{}.signature",
        URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&serde_json::json!({"roomId":saved.credentials.room_id})).unwrap()
        )
    );
    let link = saved
        .endpoint
        .invite_link(saved.credentials.room_id, &token);
    assert_eq!(
        Invitation::parse(&link).unwrap().room_id,
        saved.credentials.room_id
    );
    assert!(Invitation::parse(&saved.endpoint.invite_link(Uuid::new_v4(), &token)).is_err());
    assert!(
        Invitation::parse(&(link.clone() + "&room=" + &saved.credentials.room_id.to_string()))
            .is_err()
    );
    assert!(!format!("{:?}", saved.credentials).contains("test-session-token"));
    // Paul 30.11.: invitations use /join (Android App Links); the older root
    // form stays valid, other paths do not.
    let url = url::Url::parse(&link).unwrap();
    assert_eq!(url.path(), "/join");
    let parsed = Invitation::parse(&link).unwrap();
    assert_eq!(parsed.endpoint, saved.endpoint);
    let root = link.replacen("/join#", "/#", 1);
    assert_eq!(
        Invitation::parse(&root).unwrap().room_id,
        saved.credentials.room_id
    );
    assert!(Invitation::parse(&link.replacen("/join#", "/other#", 1)).is_err());
}

#[test]
fn saved_identity_is_complete_exclusive_immutable_and_origin_scoped() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let locks = dir.path().join("locks");
    let saved = room();
    let store = Store::open(&profile, &locks).unwrap();
    assert!(matches!(
        Store::open(&profile, &locks),
        Err(Error::ProfileInUse)
    ));
    store.save(&saved).unwrap();
    assert_eq!(store.load(&saved.key()).unwrap(), saved);
    let before = fs::read(profile.join("rooms").join(format!("{}.json", saved.key()))).unwrap();
    let lease = store.lease(&saved).unwrap();
    let other = Store::open(dir.path().join("other"), &locks).unwrap();
    assert!(matches!(other.lease(&saved), Err(Error::IdentityInUse)));
    drop(lease);
    assert!(other.lease(&saved).is_ok());
    let mut replacement = saved.clone();
    replacement.credentials.participant_id = Uuid::new_v4();
    assert_eq!(store.save(&replacement), Err(Error::IdentityConflict));
    assert_eq!(
        fs::read(profile.join("rooms").join(format!("{}.json", saved.key()))).unwrap(),
        before
    );
    let mut other_server = saved.clone();
    other_server.endpoint = Endpoint::parse("https://other.example").unwrap();
    assert_ne!(saved.key(), other_server.key());
    store.save(&other_server).unwrap();
    drop(store);
    let restarted = Store::open(&profile, &locks).unwrap();
    assert_eq!(restarted.list().unwrap().rooms.len(), 2);
    assert_eq!(restarted.load(&saved.key()).unwrap(), saved);
}

#[test]
fn incomplete_unknown_corrupt_and_oversized_identity_files_never_replace_saved_access() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("profile"), dir.path().join("locks")).unwrap();
    let saved = room();
    store.save(&saved).unwrap();
    let rooms = dir.path().join("profile/rooms");
    fs::write(rooms.join(".interrupted-tmp"), b"{\"version\":").unwrap();
    assert_eq!(store.list().unwrap().rooms.len(), 1);
    assert!(store.load("../../foreign").is_err());
    let path = rooms.join(format!("{}.json", saved.key()));
    for bad in [
        b"{broken".to_vec(),
        vec![b'x'; 32_769],
        serde_json::to_vec(&serde_json::json!({"version":99})).unwrap(),
    ] {
        fs::write(&path, &bad).unwrap();
        assert!(store.load(&saved.key()).is_err());
        assert!(store.save(&saved).is_err());
        assert_eq!(fs::read(&path).unwrap(), bad);
    }
}

#[test]
fn text_limits_match_web_utf16_and_trim_rules() {
    assert_eq!(text("\u{feff}  Name \n", 60, false).unwrap(), "Name");
    assert!(text(&"😀".repeat(1001), 2000, false).is_err());
    assert!(text(" \n ", 2000, false).is_err());
    assert_eq!(text("\u{85}", 60, false).unwrap(), "\u{85}");
}

struct Client {
    commands: mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
    task: tokio::task::JoinHandle<()>,
    store: Arc<Store>,
}
impl Client {
    fn start(path: &std::path::Path, locks: &std::path::Path) -> Self {
        let store = Arc::new(Store::open(path, locks).unwrap());
        let (commands, receiver) = mpsc::channel(16);
        let (tx, state) = watch::channel(Snapshot::default());
        let task = tokio::spawn(run(store.clone(), receiver, tx));
        Self {
            commands,
            state,
            task,
            store,
        }
    }
    async fn wait(&mut self, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
        timeout(Duration::from_secs(15), async {
            loop {
                let current = self.state.borrow_and_update().clone();
                if predicate(&current) {
                    return current;
                }
                self.state.changed().await.unwrap();
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "expected native state transition; latest={}",
                serde_json::to_string(&*self.state.borrow()).unwrap()
            )
        })
    }
    async fn send(&self, command: Command) {
        self.commands.send(command).await.unwrap();
    }
    async fn stop(self) {
        drop(self.commands);
        self.task.await.unwrap();
    }
}

async fn server(
    address: &str,
) -> (
    String,
    tokio::task::JoinHandle<()>,
    Arc<localtake_server::coordinator::Coordinator>,
) {
    let listener = tokio::net::TcpListener::bind(address).await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let mut config = localtake_server::coordinator::Config::new("n".repeat(64), origin.clone());
    config.turn_enabled = false;
    let coordinator = localtake_server::coordinator::Coordinator::new(config).unwrap();
    let app = coordinator.clone();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            localtake_server::http::router(app)
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    (origin, task, coordinator)
}

#[tokio::test]
async fn coordinator_control_reconnect_and_server_restart_keep_both_native_identities() {
    let dir = tempfile::tempdir().unwrap();
    let locks = dir.path().join("locks");
    let (origin, server_task, coordinator) = server("127.0.0.1:0").await;
    let mut host = Client::start(&dir.path().join("host"), &locks);
    let mut guest = Client::start(&dir.path().join("guest"), &locks);
    host.send(Command::Create {
        server: origin.clone(),
        name: "Native host".into(),
        room_name: "Isolated native test".into(),
    })
    .await;
    let initial = host.wait(|s| s.connected && s.clock.synchronized).await;
    assert_eq!(initial.clock.epoch, initial.server_epoch);
    let original = host
        .store
        .load(&initial.active.as_ref().unwrap().key)
        .unwrap();
    guest
        .send(Command::Join {
            link: initial.invite_link.clone(),
            name: "Native guest".into(),
        })
        .await;
    let guest_initial = guest.wait(|s| s.connected && s.clock.synchronized).await;
    assert_eq!(guest_initial.clock.epoch, guest_initial.server_epoch);
    host.wait(|s| {
        s.participants.len() == 2 && s.participants.iter().all(|p| !p.ready && !p.archive_ready)
    })
    .await;
    #[cfg(feature = "rtc")]
    for client in [&mut host, &mut guest] {
        client
            .wait(|s| s.links.len() == 1 && s.links[0].control_open && s.links[0].files_open)
            .await;
    }
    guest.send(Command::Chat("from guest".into())).await;
    host.wait(|s| s.chat.iter().any(|c| c.text == "from guest"))
        .await;
    host.send(Command::Quality(Quality::P720)).await;
    guest.wait(|s| s.quality == Some(Quality::P720)).await;
    host.send(Command::Chat("from host".into())).await;
    guest
        .wait(|s| s.chat.iter().any(|c| c.text == "from host"))
        .await;
    host.send(Command::Disconnect).await;
    host.wait(|s| !s.connected && !s.busy && !s.clock.synchronized)
        .await;
    host.send(Command::Join {
        link: initial.invite_link,
        name: "do not replace saved name or identity".into(),
    })
    .await;
    let resumed = host
        .wait(|s| s.connected && s.participants.len() == 2 && s.clock.synchronized)
        .await;
    #[cfg(feature = "rtc")]
    host.wait(|s| s.links.len() == 1 && s.links[0].control_open && s.links[0].files_open)
        .await;
    assert_eq!(resumed.participant_id, initial.participant_id);
    assert_eq!(host.store.load(&original.key()).unwrap(), original);
    assert_eq!(host.store.list().unwrap().rooms.len(), 1);
    let old_epoch = resumed.server_epoch;
    coordinator.shutdown();
    server_task.abort();
    let _ = server_task.await;
    let (_, restarted, _) = server(origin.trim_start_matches("http://")).await;
    host.wait(|s| {
        s.connected
            && s.server_epoch != old_epoch
            && s.participants.len() == 2
            && s.clock.synchronized
            && s.clock.epoch == s.server_epoch
    })
    .await;
    let recovered = guest
        .wait(|s| {
            s.connected
                && s.server_epoch != old_epoch
                && s.participants.len() == 2
                && s.clock.synchronized
                && s.clock.epoch == s.server_epoch
        })
        .await;
    assert_eq!(recovered.participant_id, guest_initial.participant_id);
    assert_eq!(host.state.borrow().participant_id, initial.participant_id);
    #[cfg(feature = "rtc")]
    for client in [&mut host, &mut guest] {
        client
            .wait(|s| s.links.len() == 1 && s.links[0].control_open && s.links[0].files_open)
            .await;
    }
    host.stop().await;
    guest.stop().await;
    restarted.abort();
}

#[tokio::test]
async fn explicit_shutdown_finishes_with_live_command_producers_and_releases_the_identity() {
    let dir = tempfile::tempdir().unwrap();
    let locks = dir.path().join("locks");
    let (origin, server_task, _) = server("127.0.0.1:0").await;
    let mut client = Client::start(&dir.path().join("owner"), &locks);
    client
        .send(Command::Create {
            server: origin,
            name: "Native shutdown".into(),
            room_name: "".into(),
        })
        .await;
    let initial = client.wait(|s| s.connected).await;
    let room = client.store.load(&initial.active.unwrap().key).unwrap();
    let other = Store::open(dir.path().join("other"), &locks).unwrap();
    assert!(matches!(other.lease(&room), Err(Error::IdentityInUse)));
    let ui_producer = client.commands.clone();
    client.send(Command::Shutdown).await;
    timeout(Duration::from_secs(10), &mut client.task)
        .await
        .unwrap()
        .unwrap();
    assert!(ui_producer.is_closed());
    assert!(!client.state.borrow().connected);
    assert!(client.state.borrow().links.is_empty());
    assert!(other.lease(&room).is_ok());
    server_task.abort();
}

#[tokio::test]
async fn cancelled_http_creation_cannot_publish_identity_or_connect_late() {
    use axum::{Json, Router, routing::post};
    let started = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let (started_handler, release_handler) = (started.clone(), release.clone());
    let credentials = room().credentials;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new().route(
        "/api/rooms",
        post(move || {
            let started = started_handler.clone();
            let release = release_handler.clone();
            let c = credentials.clone();
            async move {
                started.notify_one();
                release.notified().await;
                Json(c)
            }
        }),
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::start(&dir.path().join("profile"), &dir.path().join("locks"));
    client
        .send(Command::Create {
            server: origin,
            name: "Native".into(),
            room_name: "".into(),
        })
        .await;
    timeout(Duration::from_secs(5), started.notified())
        .await
        .unwrap();
    client.send(Command::Disconnect).await;
    client
        .wait(|s| !s.connected && !s.busy && s.status.starts_with("Getrennt"))
        .await;
    release.notify_one();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(client.store.list().unwrap().rooms.is_empty());
    assert!(client.state.borrow().active.is_none());
    client.stop().await;
    server.abort();
}

#[tokio::test]
async fn credential_requests_do_not_follow_redirects_or_save_rejected_responses() {
    use axum::{Router, response::Redirect, routing::post};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let called = Arc::new(AtomicUsize::new(0));
    let target_called = called.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let redirect = format!("{origin}/unexpected-target");
    let router = Router::new()
        .route(
            "/api/rooms",
            post(move || {
                let url = redirect.clone();
                async move { Redirect::temporary(&url) }
            }),
        )
        .route(
            "/unexpected-target",
            post(move || {
                target_called.fetch_add(1, Ordering::SeqCst);
                async { "must not receive name or invitation" }
            }),
        );
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::start(&dir.path().join("profile"), &dir.path().join("locks"));
    client
        .send(Command::Create {
            server: origin,
            name: "Synthetic".into(),
            room_name: "".into(),
        })
        .await;
    client.wait(|s| !s.busy && !s.error.is_empty()).await;
    assert_eq!(called.load(Ordering::SeqCst), 0);
    assert!(client.store.list().unwrap().rooms.is_empty());
    client.stop().await;
    server.abort();
}

#[tokio::test]
async fn optional_room_name_uses_the_coordinators_existing_fallback() {
    let (origin, server, _) = server("127.0.0.1:0").await;
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::start(&dir.path().join("profile"), &dir.path().join("locks"));
    client
        .send(Command::Create {
            server: origin,
            name: "Native fallback".into(),
            room_name: "".into(),
        })
        .await;
    let connected = client.wait(|s| s.connected).await;
    assert_eq!(connected.room_name, "Native fallback");
    client.stop().await;
    server.abort();
}

#[tokio::test]
async fn one_unreadable_room_does_not_block_another_saved_identity() {
    let (origin, server, _) = server("127.0.0.1:0").await;
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let mut client = Client::start(&profile, &dir.path().join("locks"));
    client
        .send(Command::Create {
            server: origin,
            name: "Native recovery".into(),
            room_name: "".into(),
        })
        .await;
    let before = client.wait(|s| s.connected).await;
    let key = before.active.unwrap().key;
    let identity = client.store.load(&key).unwrap();
    let corrupt = profile.join("rooms/unreadable.json");
    fs::write(&corrupt, b"{interrupted").unwrap();
    client.send(Command::Reconnect).await;
    let after = client
        .wait(|s| s.connected && !s.catalog_warning.is_empty())
        .await;
    assert_eq!(after.participant_id, before.participant_id);
    assert_eq!(after.saved_rooms.len(), 1);
    assert_eq!(client.store.load(&key).unwrap(), identity);
    assert_eq!(fs::read(corrupt).unwrap(), b"{interrupted");
    client.stop().await;
    server.abort();
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn archive_choice_survives_restart_but_a_missing_or_busy_root_stays_disabled() {
    use crate::originals::Archive;
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let locks = dir.path().join("locks");
    let root = dir.path().join("originals");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("synthetic-canary"), b"keep").unwrap();
    let mut client = Client::start(&profile, &locks);
    client
        .send(Command::Archive {
            directory: Some(root.clone()),
        })
        .await;
    client.wait(|s| s.archive.available && !s.busy).await;
    client.stop().await;
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    let held = Archive::open(&root).unwrap();
    let mut busy = Client::start(&profile, &locks);
    busy.wait(|s| !s.archive.available && !s.archive.error.is_empty() && !s.busy)
        .await;
    busy.stop().await;
    drop(held);
    let mut reopened = Client::start(&profile, &locks);
    reopened.wait(|s| s.archive.available && !s.busy).await;
    reopened.stop().await;
    let preserved = dir.path().join("disconnected-volume");
    fs::rename(&root, &preserved).unwrap();
    let mut missing = Client::start(&profile, &locks);
    missing
        .wait(|s| !s.archive.available && !s.archive.error.is_empty() && !s.busy)
        .await;
    assert!(!root.exists());
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        choice
    );
    assert_eq!(
        fs::read(preserved.join("synthetic-canary")).unwrap(),
        b"keep"
    );
    missing.send(Command::Archive { directory: None }).await;
    missing
        .wait(|s| s.archive.directory.is_empty() && s.archive.error.is_empty() && !s.busy)
        .await;
    missing.stop().await;
    let mut disabled = Client::start(&profile, &locks);
    disabled.wait(|s| !s.status.is_empty()).await;
    assert!(!disabled.state.borrow().archive.available);
    assert!(disabled.state.borrow().archive.directory.is_empty());
    disabled.stop().await;
    assert!(!root.exists());
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn offline_export_uses_selected_catalog_identity_and_refreshes_without_changing_archive_choice()
 {
    use crate::originals::Archive;
    for kind in [
        crate::ExportKind::Audio,
        crate::ExportKind::Video,
        crate::ExportKind::Recording,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("source");
        let destination = dir.path().join("destination");
        fs::create_dir(&destination).unwrap();
        let archive = Archive::open(&root).unwrap();
        let r = offline_export_source(&archive, kind, 1);
        let other = offline_export_source(&archive, kind, 3);
        drop(archive);
        let hidden = dir.path().join("temporarily-not-in-catalog");
        fs::rename(
            root.join("local").join(other.recording_id.to_string()),
            &hidden,
        )
        .unwrap();
        let mut client = Client::start(&dir.path().join("profile"), &dir.path().join("locks"));
        client.wait(|s| !s.status.is_empty()).await;
        client
            .send(Command::Archive {
                directory: Some(root.clone()),
            })
            .await;
        client.wait(|s| s.archive.available && !s.busy).await;
        assert_eq!(client.state.borrow().archive.entries.len(), 1);
        let choice = fs::read(dir.path().join("profile/archive-choice.json")).unwrap();
        // A stale index or mixed IDs must not silently select a different take.
        client
            .send(Command::Export {
                kind,
                recording_id: r.recording_id,
                participant_id: other.participant_id,
                destination: destination.clone(),
            })
            .await;
        client.wait(|s| !s.error.is_empty()).await;
        assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
        fs::rename(
            &hidden,
            root.join("local").join(other.recording_id.to_string()),
        )
        .unwrap();
        client.send(Command::RefreshArchive).await;
        client
            .wait(|s| !s.busy && s.archive.entries.len() == 2)
            .await;
        client
            .send(Command::Export {
                kind,
                recording_id: other.recording_id,
                participant_id: other.participant_id,
                destination: destination.clone(),
            })
            .await;
        let after = client
            .wait(|s| !s.export.running && !s.export.output_directory.is_empty())
            .await;
        assert_eq!(after.export.recording_id, Some(other.recording_id));
        assert_eq!(after.export.participant_id, Some(other.participant_id));
        assert!(!after.session_open && !after.connected && after.export.error.is_empty());
        assert_eq!(after.export.kind, kind);
        let directory = std::path::PathBuf::from(after.export.output_directory);
        if kind == crate::ExportKind::Recording {
            let manifest: crate::originals::RecordingExportManifest =
                serde_json::from_slice(&fs::read(directory.join("recording-export.json")).unwrap())
                    .unwrap();
            assert_eq!(manifest.report.recording.recording_id, other.recording_id);
            assert_eq!(
                manifest.report.recording.participant_id,
                other.participant_id
            );
            assert_eq!(manifest.media.len(), 1);
            assert!(!manifest.session_membership_verified && !manifest.retirement_allowed);
            assert!(
                manifest.metadata_verified
                    && manifest.metadata.iter().any(|m| m.path == "recording.json")
            );
            let wav = fs::read(directory.join(&manifest.media[0].file)).unwrap();
            assert_eq!(&wav[56..], 0.75f32.to_le_bytes().repeat(960));
        } else if kind == crate::ExportKind::Audio {
            let marker = directory.join("audio-timeline.json");
            let timeline: crate::originals::AudioTimeline =
                serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
            assert_eq!(timeline.recording.recording_id, other.recording_id);
            let wav = fs::read(marker.parent().unwrap().join(&timeline.outputs[0].file)).unwrap();
            assert_eq!(&wav[56..], 0.75f32.to_le_bytes().repeat(960));
        } else {
            let timeline: crate::originals::VideoTimeline =
                serde_json::from_slice(&fs::read(directory.join("video-timeline.json")).unwrap())
                    .unwrap();
            assert_eq!(timeline.recording.recording_id, other.recording_id);
            assert_eq!(timeline.outputs.len(), 1);
            let file = fs::File::open(directory.join(&timeline.outputs[0].file)).unwrap();
            let size = file.metadata().unwrap().len();
            let mut reader = mp4::Mp4Reader::read_header(file, size).unwrap();
            assert_eq!(
                reader.read_sample(1, 1).unwrap().unwrap().bytes.as_ref(),
                [0, 0, 0, 2, 0x65, 0x83]
            );
        }
        assert_eq!(
            fs::read(dir.path().join("profile/archive-choice.json")).unwrap(),
            choice
        );
        client.stop().await;
        assert_eq!(Archive::open(&root).unwrap().catalog().unwrap().len(), 2);
    }
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn web_catalog_actor_open_refresh_reopen_and_disable_keep_declarations_out_of_original_actions()
 {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    fs::create_dir(&root).unwrap();
    let (r, mut value, file) = crate::original_web_catalog_tests::write_fixture(&root);
    let profile = dir.path().join("profile");
    let locks = dir.path().join("locks");
    let destination = dir.path().join("export");
    fs::create_dir(&destination).unwrap();
    let mut client = Client::start(&profile, &locks);
    client.wait(|s| !s.status.is_empty()).await;
    client
        .send(Command::Archive {
            directory: Some(root.clone()),
        })
        .await;
    let state = client
        .wait(|s| s.archive.available && !s.busy && s.archive.web_archives.entries.len() == 1)
        .await;
    assert!(
        state.archive.entries.is_empty()
            && state.archive.sessions.is_empty()
            && !state.archive.web_archives.integrity_verified
            && !state.archive.web_archives.fingerprints_verified
    );
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    client
        .send(Command::Export {
            kind: crate::ExportKind::Recording,
            recording_id: r.recording_id,
            participant_id: r.participant_id,
            destination: destination.clone(),
        })
        .await;
    client.wait(|s| !s.error.is_empty()).await;
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
    value["inventory"]["complete"] = false.into();
    fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
    client.send(Command::RefreshArchive).await;
    client
        .wait(|s| {
            !s.busy
                && s.archive
                    .web_archives
                    .entries
                    .first()
                    .is_some_and(|e| e.declared_complete == Some(false))
        })
        .await;
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        choice
    );
    assert!(!root.join("local").exists());
    client.stop().await;
    let mut reopened = Client::start(&profile, &locks);
    reopened
        .wait(|s| s.archive.available && !s.busy && s.archive.web_archives.entries.len() == 1)
        .await;
    reopened.send(Command::Archive { directory: None }).await;
    let state = reopened
        .wait(|s| !s.busy && !s.archive.available && s.archive.directory.is_empty())
        .await;
    assert!(
        state.archive.web_archives.entries.is_empty()
            && state.archive.web_archives.issues.is_empty()
    );
    reopened.stop().await;
    assert!(crate::originals::Archive::open(&root).is_ok());
    assert!(!root.join("local").exists());
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn offline_export_rejects_open_room_and_shutdown_awaits_the_owned_file_job() {
    use crate::originals::Archive;
    for kind in [
        crate::ExportKind::Audio,
        crate::ExportKind::Video,
        crate::ExportKind::Recording,
        crate::ExportKind::Session,
        crate::ExportKind::WebArchive,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("source");
        let destination = dir.path().join("destination");
        fs::create_dir(&destination).unwrap();
        let archive = Archive::open(&root).unwrap();
        let r = offline_export_source(&archive, kind, 1);
        drop(archive);
        let (origin, server_task, _) = server("127.0.0.1:0").await;
        let profile = dir.path().join("profile");
        let locks = dir.path().join("locks");
        let mut client = Client::start(&profile, &locks);
        client.wait(|s| !s.status.is_empty()).await;
        client
            .send(Command::Archive {
                directory: Some(root.clone()),
            })
            .await;
        client.wait(|s| s.archive.available && !s.busy).await;
        client
            .send(Command::Create {
                server: origin,
                name: "Synthetic offline export guard".into(),
                room_name: "".into(),
            })
            .await;
        client.wait(|s| s.connected).await;
        client
            .send(offline_export_command(kind, &r, destination.clone()))
            .await;
        client
            .wait(|s| s.error.contains(&format!("Zum {}", kind.label())))
            .await;
        assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
        client.send(Command::Disconnect).await;
        client.wait(|s| !s.session_open && !s.busy).await;
        client
            .send(offline_export_command(kind, &r, destination))
            .await;
        client.send(Command::Shutdown).await;
        client.task.await.unwrap();
        let final_state = client.state.borrow();
        assert!(!final_state.export.running && !final_state.export.cancelling);
        assert!(
            final_state.export.status.contains("abgebrochen")
                || final_state.export.status.contains("bestätigt")
        );
        assert!(Archive::open(&root).is_ok());
        drop(final_state);
        drop(client.store);
        assert!(Store::open(&profile, &locks).is_ok());
        server_task.abort();
    }
}

#[cfg(all(feature = "rtc", feature = "originals"))]
fn offline_export_source(
    archive: &crate::originals::Archive,
    kind: crate::ExportKind,
    value: u8,
) -> crate::originals::Recording {
    match kind {
        crate::ExportKind::PartialOriginalsImport => {
            crate::original_completion_tests::one_second(archive).0
        }
        crate::ExportKind::OriginalsImport => {
            let (r, _, _, c) = crate::original_completion_tests::one_second(archive);
            archive.finish(&r, &c).unwrap();
            r
        }
        crate::ExportKind::Audio
        | crate::ExportKind::Recording
        | crate::ExportKind::Session
        | crate::ExportKind::WebArchive => {
            let (r, t) = crate::original_tests::fixture();
            crate::original_tests::audio(archive, &r, &t, 0, 0, &[f32::from(value) / 4.; 960])
                .unwrap();
            if kind == crate::ExportKind::Session {
                crate::original_session_tests::remember_recording(archive, &r);
            }
            r
        }
        crate::ExportKind::Video => {
            let (r, t, c) = crate::original_tests::video_fixture();
            let mut w = archive.avc(&r, &t, 0, 0, &c).unwrap();
            w.packet(0, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80 + value].into())
                .unwrap();
            w.finish(|_| {}).unwrap();
            r
        }
    }
}

#[cfg(all(feature = "rtc", feature = "originals"))]
fn offline_export_command(
    kind: crate::ExportKind,
    r: &crate::originals::Recording,
    destination: std::path::PathBuf,
) -> Command {
    if kind == crate::ExportKind::Session {
        Command::ExportSession {
            recording_id: r.recording_id,
            destination,
        }
    } else {
        Command::Export {
            kind,
            recording_id: r.recording_id,
            participant_id: r.participant_id,
            destination,
        }
    }
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn offline_session_export_selects_roster_without_participant_and_refreshes_full_identity() {
    use crate::originals::*;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    let destination = dir.path().join("destination");
    fs::create_dir(&destination).unwrap();
    let a = Archive::open(&root).unwrap();
    let first = crate::original_session_tests::room();
    a.remember_session(&first, first.archive_destination_id.unwrap(), |_| {})
        .unwrap();
    let second = crate::original_session_tests::room();
    a.remember_session(&second, second.archive_destination_id.unwrap(), |_| {})
        .unwrap();
    drop(a);
    let hidden = root.join("hidden-synthetic-roster");
    fs::rename(
        root.join("local")
            .join(second.take.as_ref().unwrap().id.to_string()),
        &hidden,
    )
    .unwrap();
    let profile = dir.path().join("profile");
    let locks = dir.path().join("locks");
    let mut client = Client::start(&profile, &locks);
    client.wait(|s| !s.status.is_empty()).await;
    client
        .send(Command::Archive {
            directory: Some(root.clone()),
        })
        .await;
    client.wait(|s| s.archive.available && !s.busy).await;
    assert!(client.state.borrow().archive.entries.is_empty());
    for command in [
        Command::ExportSession {
            recording_id: second.take.as_ref().unwrap().id,
            destination: destination.clone(),
        },
        Command::Export {
            kind: crate::ExportKind::Session,
            recording_id: first.take.as_ref().unwrap().id,
            participant_id: first.peers[0].id,
            destination: destination.clone(),
        },
    ] {
        client.send(command).await;
        client
            .wait(|s| s.error.contains("Zum Sitzungsexport"))
            .await;
        assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
    }
    fs::rename(
        &hidden,
        root.join("local")
            .join(second.take.as_ref().unwrap().id.to_string()),
    )
    .unwrap();
    client.send(Command::RefreshArchive).await;
    client
        .wait(|s| !s.busy && s.archive.sessions.len() == 2)
        .await;
    client
        .send(Command::ExportSession {
            recording_id: second.take.as_ref().unwrap().id,
            destination,
        })
        .await;
    let after = client
        .wait(|s| !s.export.running && !s.export.output_directory.is_empty())
        .await;
    assert_eq!(after.export.kind, crate::ExportKind::Session);
    assert!(after.export.participant_id.is_none());
    assert_eq!(
        after.export.recording_id,
        Some(second.take.as_ref().unwrap().id)
    );
    assert!(after.export.detail.contains("3 erwartet: 3 fehlend"));
    assert!(!after.export.detail.contains("Ein Teilnehmerbestand"));
    let m: SessionExportManifest = serde_json::from_slice(
        &fs::read(std::path::Path::new(&after.export.output_directory).join("session-export.json"))
            .unwrap(),
    )
    .unwrap();
    assert!(
        m.participants
            .iter()
            .all(|p| p.status == SessionExportStatus::Missing && p.package.is_none())
    );
    client.stop().await;
    let a = Archive::open(root).unwrap();
    assert!(a.catalog().unwrap().is_empty());
    assert_eq!(a.sessions().unwrap().len(), 2);
}

#[cfg(all(feature = "rtc", feature = "originals"))]
#[tokio::test]
async fn configured_host_receives_without_capture_readiness_and_guest_storage_does_not_grant_host_authority()
 {
    let dir = tempfile::tempdir().unwrap();
    let locks = dir.path().join("locks");
    let (origin, server_task, _) = server("127.0.0.1:0").await;
    let mut host = Client::start(&dir.path().join("host"), &locks);
    let mut guest = Client::start(&dir.path().join("guest"), &locks);
    for (client, path) in [
        (&mut host, dir.path().join("host-originals")),
        (&mut guest, dir.path().join("guest-originals")),
    ] {
        fs::create_dir(&path).unwrap();
        client
            .send(Command::Archive {
                directory: Some(path),
            })
            .await;
        client.wait(|s| s.archive.available && !s.busy).await;
    }
    host.send(Command::Create {
        server: origin,
        name: "Host".into(),
        room_name: "Synthetic archive".into(),
    })
    .await;
    let ready = host
        .wait(|s| {
            s.connected
                && s.participants
                    .iter()
                    .any(|p| p.role == "host" && p.archive_ready && !p.ready)
        })
        .await;
    guest
        .send(Command::Join {
            link: ready.invite_link,
            name: "Guest".into(),
        })
        .await;
    guest
        .wait(|s| {
            s.connected
                && s.participants.len() == 2
                && s.participants
                    .iter()
                    .any(|p| p.role == "host" && p.archive_ready)
        })
        .await;
    let both = host
        .wait(|s| s.participants.len() == 2 && s.participants.iter().all(|p| p.archive_ready))
        .await;
    assert!(both.participants.iter().all(|p| !p.ready));
    assert!(
        both.participants
            .iter()
            .find(|p| p.role == "guest")
            .unwrap()
            .archive_ready
    );
    host.send(Command::Archive { directory: None }).await;
    host.wait(|s| s.connected && s.archive.available && !s.archive.error.is_empty())
        .await;
    host.send(Command::Disconnect).await;
    host.wait(|s| !s.connected && !s.busy).await;
    // A coordinator keeps the destination ID after removing a host with no
    // current take. This legitimate state must not kill the guest session.
    guest
        .wait(|s| s.connected && s.participants.len() == 1)
        .await;
    host.stop().await;
    guest.stop().await;
    server_task.abort();
}
