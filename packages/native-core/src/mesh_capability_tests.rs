use super::*;

#[tokio::test]
async fn late_capabilities_wait_for_old_owner_coalesce_during_join_and_ignore_pauses() {
    let (mut mesh, peer, connection, old_link, _, closing, release) = tests::fixture();
    mesh.configure(Vec::new(), "all").unwrap();
    mesh.publish();
    let observed = mesh.state.subscribe();
    let old_generation = mesh.peers[&peer].generation;
    let camera = mesh.camera.clone();
    let audio = mesh.audio.clone();
    let screen = mesh.screen.clone();
    screen.set_enabled(true);
    let task = tokio::spawn(async move {
        mesh.refresh_media().await.unwrap();
        mesh
    });
    tokio::time::timeout(Duration::from_secs(3), closing.notified())
        .await
        .unwrap();
    assert!(!task.is_finished());
    assert_eq!(observed.borrow().links[0].link_id, Some(old_link));
    // Two further explicit capabilities arrive while the real old task is
    // held. The replacement must capture both; queued status wakes add no link.
    camera.set_enabled(true);
    audio.set_enabled(true);
    release.notify_one();
    let mut mesh = tokio::time::timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap();
    let remote = &mesh.peers[&peer];
    assert_eq!(remote.connection, connection);
    assert_ne!(remote.generation, old_generation);
    assert_ne!(remote.link, Some(old_link));
    assert!(remote.retired.contains(&old_link));
    assert_eq!(
        remote.media,
        Capabilities {
            camera: true,
            screen: true,
            audio: true
        }
    );
    let generation = remote.generation;
    let link = remote.link;
    assert_eq!(remote.retired.len(), 1);
    for _ in 0..8 {
        for enabled in [false, true] {
            camera.set_enabled(enabled);
            screen.set_enabled(enabled);
            audio.set_enabled(enabled);
            mesh.refresh_media().await.unwrap();
            assert_eq!(mesh.peers[&peer].generation, generation);
            assert_eq!(mesh.peers[&peer].link, link);
            assert_eq!(mesh.peers[&peer].retired.len(), 1);
        }
    }
    // Offering a slot alone never manufactures a capture source or packet.
    assert!(!camera.state().active && !screen.state().active && !audio.state().active);
    mesh.close().await;
}
