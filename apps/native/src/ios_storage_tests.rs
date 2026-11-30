use super::*;
use localtake_native_core::{Credentials, Endpoint, SavedRoom, Store};
use uuid::Uuid;

#[test]
fn portable_roots_do_not_create_folders_or_choose_an_archive() {
    let root = tempfile::tempdir().unwrap();
    let support = root.path().join("Library/Application Support");
    let base = below_support(&support).unwrap();
    assert_eq!(base, support.join("LocalTake/native"));
    assert!(!support.exists());
    for invalid in [
        PathBuf::new(),
        PathBuf::from("relative"),
        support.join(".."),
        PathBuf::from("bad\0path"),
    ] {
        assert!(below_support(&invalid).is_err());
    }
    assert!(below_support(&root.path().join("x".repeat(4097))).is_err());
}

#[test]
fn actual_store_preserves_identity_and_profile_lease_across_container_roots() {
    let own = tempfile::tempdir().unwrap();
    let base = below_support(&own.path().join("container-a/Library/Application Support")).unwrap();
    let profile = base.join("profiles/default");
    let store = Store::open(&profile, base.join("locks")).unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse("http://127.0.0.1:1").unwrap(),
        name: "Synthetic private iOS profile".into(),
        credentials: Credentials {
            room_id: Uuid::new_v4(),
            participant_id: Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    let key = room.key();
    let file = profile.join("rooms").join(format!("{key}.json"));
    // A bounded synthetic persisted-room fixture; Store performs the actual
    // loading, validation and lease operations below.
    std::fs::write(&file, serde_json::to_vec(&room).unwrap()).unwrap();
    let original = std::fs::read(&file).unwrap();
    assert!(matches!(
        Store::open(&profile, base.join("locks")),
        Err(Error::ProfileInUse)
    ));
    assert!(!base.join("originals").exists());
    assert!(!base.join("exports").exists());
    drop(store);
    let reopened = Store::open(&profile, base.join("locks")).unwrap();
    assert_eq!(
        reopened.load(&key).unwrap().credentials.participant_id,
        room.credentials.participant_id
    );
    assert_eq!(std::fs::read(&file).unwrap(), original);
    drop(reopened);
    // Only this test's own room is copied; this is not an iOS file operation.
    let relocated =
        below_support(&own.path().join("container-b/Library/Application Support")).unwrap();
    let new_profile = relocated.join("profiles/default");
    std::fs::create_dir_all(new_profile.join("rooms")).unwrap();
    let new_file = new_profile.join("rooms").join(format!("{key}.json"));
    std::fs::copy(&file, &new_file).unwrap();
    let store = Store::open(new_profile, relocated.join("locks")).unwrap();
    assert_eq!(
        store.load(&key).unwrap().credentials.participant_id,
        room.credentials.participant_id
    );
    assert_eq!(std::fs::read(&new_file).unwrap(), original);
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert!(!relocated.join("originals").exists());
}
