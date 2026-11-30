//! Real Store/actor/archive/export with bounded synthetic files. Container
//! copies are test-owned filesystem fixtures, not an iOS migration or SDK run.
use super::*;
use crate::originals::{Archive, OriginalError};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn setup(root: &Path) -> (Store, PathBuf, PathBuf) {
    let profile = root.join("support/profiles/default");
    let store = Store::open(&profile, root.join("support/locks")).unwrap();
    fs::create_dir_all(root.join("Documents")).unwrap();
    let originals = fs::canonicalize(root.join("Documents"))
        .unwrap()
        .join("LocalTake/originals");
    (
        store.with_app_private_archive(&originals).unwrap(),
        profile,
        originals,
    )
}

fn client(store: Store) -> Client {
    let store = Arc::new(store);
    let (commands, receiver) = mpsc::channel(16);
    let (tx, state) = watch::channel(Snapshot::default());
    let task = tokio::spawn(run(store.clone(), receiver, tx));
    Client {
        commands,
        state,
        task,
        store,
    }
}

fn inventory(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(at).unwrap() {
            let p = entry.unwrap().path();
            // Windows byte-range leases can reject even a read of their own
            // lock file. Data bytes and actual lease ownership are separate
            // proofs; the tests exercise Archive/Profile locks explicitly.
            if p.extension().is_some_and(|e| e == "lock") {
                continue;
            }
            let m = fs::symlink_metadata(&p).unwrap();
            assert!(!m.file_type().is_symlink());
            if m.is_dir() {
                walk(root, &p, out);
            } else {
                assert!(m.is_file() && m.len() < 262_144 && out.len() < 128);
                out.insert(
                    p.strip_prefix(root).unwrap().to_owned(),
                    fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    assert!(out.values().map(Vec::len).sum::<usize>() < 2_097_152);
    out
}

#[test]
fn app_private_binding_does_not_choose_create_or_rewrite_and_clear_keeps_v1_bytes() {
    let own = tempfile::tempdir().unwrap();
    let (store, profile, originals) = setup(own.path());
    assert_eq!(store.archive_choice().unwrap(), None);
    assert!(!originals.exists());
    assert!(!profile.join("archive-choice.json").exists());
    assert!(store.save_archive_choice(Some(&originals)).is_err());
    assert!(!profile.join("archive-choice.json").exists());
    fs::create_dir_all(&originals).unwrap();
    store.save_archive_choice(Some(&originals)).unwrap();
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    assert_eq!(
        choice,
        br#"{"version":2,"directory":null,"location":"appPrivate"}"#
    );
    assert_eq!(store.archive_choice().unwrap().unwrap(), originals);
    fs::write(originals.join("synthetic"), b"preserve").unwrap();
    store.save_archive_choice(None).unwrap();
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        br#"{"version":1,"directory":null}"#
    );
    assert_eq!(store.archive_choice().unwrap(), None);
    assert_eq!(fs::read(originals.join("synthetic")).unwrap(), b"preserve");
}

#[test]
fn app_private_legacy_absolute_choice_is_preserved_until_an_explicit_new_choice() {
    let own = tempfile::tempdir().unwrap();
    let profile = own.path().join("profile");
    let store = Store::open(&profile, own.path().join("locks")).unwrap();
    let old = own.path().join("old-container-originals");
    fs::create_dir(&old).unwrap();
    fs::write(old.join("synthetic"), b"legacy bytes").unwrap();
    store.save_archive_choice(Some(&old)).unwrap();
    let bytes = fs::read(profile.join("archive-choice.json")).unwrap();
    assert_eq!(store.archive_choice().unwrap().unwrap(), old);
    let current = own.path().join("new-container-originals");
    let store = store.with_app_private_archive(&current).unwrap();
    assert!(store.archive_choice().is_err());
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        bytes
    );
    assert!(!current.exists());
    assert_eq!(fs::read(old.join("synthetic")).unwrap(), b"legacy bytes");
    assert!(store.validate_archive_selection(Some(&old)).is_err());
}

#[test]
fn app_private_invalid_choices_missing_roots_and_missing_configuration_fail_closed() {
    let own = tempfile::tempdir().unwrap();
    let (store, profile, originals) = setup(own.path());
    for value in [
        r#"{"version":2,"directory":null,"location":"appPrivate"}"#,
        r#"{"version":1,"directory":null,"location":"appPrivate"}"#,
        r#"{"version":2,"directory":null}"#,
        r#"{"version":2,"directory":null,"location":"external"}"#,
        r#"{"version":2,"directory":null,"location":"appPrivate","extra":true}"#,
        r#"{"version":99,"directory":null}"#,
    ] {
        fs::write(profile.join("archive-choice.json"), value).unwrap();
        assert!(store.archive_choice().is_err());
        assert_eq!(
            fs::read(profile.join("archive-choice.json")).unwrap(),
            value.as_bytes()
        );
        assert!(!originals.exists());
    }
    fs::create_dir_all(&originals).unwrap();
    store.save_archive_choice(Some(&originals)).unwrap();
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    drop(store);
    let unconfigured = Store::open(&profile, own.path().join("support/locks")).unwrap();
    assert!(unconfigured.archive_choice().is_err());
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        choice
    );
}

#[tokio::test]
async fn app_private_actor_rejects_foreign_selection_before_releasing_the_current_archive() {
    let own = tempfile::tempdir().unwrap();
    let (store, profile, originals) = setup(own.path());
    fs::create_dir_all(&originals).unwrap();
    let mut c = client(store);
    c.wait(|s| !s.status.is_empty()).await;
    assert!(!c.state.borrow().archive.available);
    c.send(Command::Archive {
        directory: Some(originals.clone()),
    })
    .await;
    c.wait(|s| s.archive.available && !s.busy).await;
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    let foreign = own.path().join("must-not-be-created");
    c.send(Command::Archive {
        directory: Some(foreign.clone()),
    })
    .await;
    c.wait(|s| s.archive.available && !s.archive.error.is_empty() && !s.busy)
        .await;
    assert!(!foreign.exists());
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        choice
    );
    assert!(matches!(
        Archive::open(&originals),
        Err(OriginalError::Busy)
    ));
    c.stop().await;
    assert!(Archive::open(&originals).is_ok());
}

#[tokio::test]
async fn app_private_restart_busy_missing_and_disable_do_not_manufacture_a_replacement() {
    let own = tempfile::tempdir().unwrap();
    let (store, profile, originals) = setup(own.path());
    fs::create_dir_all(&originals).unwrap();
    fs::write(originals.join("synthetic"), b"keep").unwrap();
    store.save_archive_choice(Some(&originals)).unwrap();
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    drop(store);
    let held = Archive::open(&originals).unwrap();
    let (store, _, _) = setup(own.path());
    let mut busy = client(store);
    busy.wait(|s| !s.busy && !s.archive.error.is_empty()).await;
    assert!(!busy.state.borrow().archive.available);
    busy.stop().await;
    drop(held);
    let (store, _, _) = setup(own.path());
    let mut reopened = client(store);
    reopened.wait(|s| s.archive.available && !s.busy).await;
    reopened.stop().await;
    // Same logical choice in a synthetic current container whose originals
    // are missing. The previous container and its canary stay untouched.
    let missing_root = own.path().join("missing-current-originals");
    let store = Store::open(&profile, own.path().join("support/locks"))
        .unwrap()
        .with_app_private_archive(&missing_root)
        .unwrap();
    let mut missing = client(store);
    missing
        .wait(|s| !s.busy && !s.archive.error.is_empty())
        .await;
    assert!(!missing.state.borrow().archive.available);
    assert!(!missing_root.exists());
    assert_eq!(
        fs::read(profile.join("archive-choice.json")).unwrap(),
        choice
    );
    missing.send(Command::Archive { directory: None }).await;
    missing
        .wait(|s| !s.busy && s.archive.error.is_empty())
        .await;
    missing.stop().await;
    assert_eq!(fs::read(originals.join("synthetic")).unwrap(), b"keep");
    assert!(!missing_root.exists());
}

#[tokio::test]
async fn app_private_container_copy_keeps_identity_choice_original_bytes_and_repeated_real_export()
{
    let own = tempfile::tempdir().unwrap();
    let a = own.path().join("container-a");
    let b = own.path().join("container-b");
    let (store, profile, originals) = setup(&a);
    fs::create_dir_all(&originals).unwrap();
    let saved = room();
    store.save(&saved).unwrap();
    let archive = Archive::open(&originals).unwrap();
    let recording = offline_export_source(&archive, ExportKind::Audio, 2);
    drop(archive);
    store.save_archive_choice(Some(&originals)).unwrap();
    let choice = fs::read(profile.join("archive-choice.json")).unwrap();
    let identity = fs::read(profile.join("rooms").join(format!("{}.json", saved.key()))).unwrap();
    drop(store);
    let before = inventory(&a);
    fs::create_dir(&b).unwrap();
    for (relative, bytes) in &before {
        let path = b.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    assert_eq!(inventory(&b), before);
    let (store, new_profile, new_originals) = setup(&b);
    assert_eq!(store.archive_choice().unwrap().unwrap(), new_originals);
    assert_eq!(store.load(&saved.key()).unwrap(), saved);
    let original_bytes = inventory(&new_originals);
    let mut c = client(store);
    c.wait(|s| s.archive.available && !s.busy && s.archive.entries.len() == 1)
        .await;
    let exports = b.join("Documents/LocalTake/exports");
    fs::create_dir(&exports).unwrap();
    let export = || Command::Export {
        kind: ExportKind::Audio,
        recording_id: recording.recording_id,
        participant_id: recording.participant_id,
        destination: exports.clone(),
    };
    c.send(export()).await;
    c.state.changed().await.unwrap();
    c.wait(|s| !s.busy && !s.export.running && !s.export.output_directory.is_empty())
        .await;
    let first = inventory(&exports);
    assert!(
        first
            .keys()
            .any(|p| p.extension().is_some_and(|e| e == "wav"))
    );
    c.send(export()).await;
    // At least one actual actor publication after the explicit command. A
    // coalesced already-finished task is also valid, unlike the old snapshot.
    c.state.changed().await.unwrap();
    c.wait(|s| !s.busy && !s.export.running && !s.export.output_directory.is_empty())
        .await;
    assert_eq!(inventory(&exports), first);
    assert_eq!(inventory(&new_originals), original_bytes);
    assert_eq!(
        fs::read(new_profile.join("archive-choice.json")).unwrap(),
        choice
    );
    assert_eq!(
        fs::read(
            new_profile
                .join("rooms")
                .join(format!("{}.json", saved.key()))
        )
        .unwrap(),
        identity
    );
    c.stop().await;
    assert!(Archive::open(&new_originals).is_ok());
    assert_eq!(inventory(&a), before);
}
