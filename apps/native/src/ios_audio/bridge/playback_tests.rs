//! Same actual output worker/queue-proof helpers, with a backend which panics
//! on every microphone-specific call. No sensor, SDK or native output is used.
use super::*;
use crate::ios_audio::session::tests::playback::Fixture as OnlyFixture;

fn listen(
    life: Lifecycle,
) -> (
    Owner<impl session::Backend>,
    Client,
    mpsc::Receiver<Wake>,
    OnlyFixture,
) {
    let fixture = OnlyFixture::new();
    let data = fixture.clone();
    let sources = Sources::playback(life.clone(), move |life| data.prepare(life)).unwrap();
    let (send, receive) = mpsc::sync_channel(1);
    let (owner, client) = Owner::new(
        sources,
        life,
        Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
        Arc::new(|_, _| panic!("listen cannot create an input Source")),
    )
    .unwrap();
    (owner, client, receive, fixture)
}
fn deny_input<B: session::Backend>(
    owner: &Owner<B>,
    client: &Client,
    receive: &mpsc::Receiver<Wake>,
    original: bool,
) {
    let caller = client.clone();
    let task = thread::spawn(move || {
        if original {
            let (_, plan, _, _) = crate::media_take::tests::plans();
            caller.factory()(plan).err()
        } else {
            caller.live_factory()(Instant::now()).err()
        }
    });
    deliver(receive, owner).unwrap();
    assert_eq!(
        task.join().unwrap(),
        Some(audio_source::Error::Session(session::Error::Input))
    );
    flush(receive, owner);
}

#[tokio::test(flavor = "current_thread")]
async fn listen_construction_and_both_capture_factories_perform_no_native_transaction() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    assert!(client.input_id().is_empty());
    assert_eq!(data.count("watch"), 0);
    deny_input(&owner, &client, &receive, false);
    deny_input(&owner, &client, &receive, true);
    assert_eq!(data.count("watch"), 0);
    assert_eq!(data.count("activate"), 0);
    assert_eq!(owner.close(), Ok(Close::Closed));
}

#[tokio::test(flavor = "current_thread")]
async fn listen_real_output_ignores_microphone_denial_and_joins_before_session_release() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), true);
    ready(&owner, &receive, &port.audio).await;
    assert_eq!(data.count("playback_category"), 1);
    assert_eq!(data.count("activate"), 1);
    deny_input(&owner, &client, &receive, false);
    deny_input(&owner, &client, &receive, true);
    assert!(port.audio.state().enabled);
    assert_eq!(data.count("activate"), 1);
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert_eq!(data.count("deactivate"), 0);
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
    assert_eq!(data.count("restore"), 1);
    assert!(!data.occupied());
    assert_eq!(calls.load(Ordering::Acquire), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn explicit_listen_pause_and_resume_waits_join_then_prepares_a_fresh_owner() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), true);
    ready(&owner, &receive, &port.audio).await;
    port.audio.set_enabled(false);
    until(|| {
        flush(&receive, &owner);
        data.count("deactivate") == 1
    })
    .await;
    assert!(!data.occupied());
    assert_eq!(calls.load(Ordering::Acquire), 1);
    port.audio.set_enabled(true);
    ready(&owner, &receive, &port.audio).await;
    assert_eq!(calls.load(Ordering::Acquire), 2);
    assert_eq!(data.count("activate"), 2);
    assert_eq!(data.count("playback_category"), 2);
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(data.count("deactivate"), 2);
    assert!(!data.occupied());
}

#[tokio::test(flavor = "current_thread")]
async fn uncertain_listen_queue_disposal_blocks_later_output_without_native_retry() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut first = output(&client, calls.clone(), false);
    ready(&owner, &receive, &first.audio).await;
    first.close().await.unwrap();
    flush(&receive, &owner);
    assert!(matches!(
        owner.close(),
        Err(audio_source::Error::Session(session::Error::Release(_)))
    ));
    let mut retry = output(&client, calls.clone(), true);
    until(|| !retry.audio.state().enabled && !retry.audio.state().error.is_empty()).await;
    retry.close().await.unwrap();
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert_eq!(data.count("activate"), 1);
    assert_eq!(data.count("deactivate"), 0);
    assert!(data.occupied());
}

#[tokio::test(flavor = "current_thread")]
async fn listen_late_jobs_cannot_prepare_after_revoke_or_a_short_lifecycle_cycle() {
    for lifecycle in [false, true] {
        let life = Lifecycle::default();
        let (owner, client, receive, data) = listen(life.clone());
        let calls = Arc::new(AtomicUsize::new(0));
        let mut port = output(&client, calls.clone(), true);
        until(|| client.wire.state().pending_output.is_some()).await;
        let late = receive.recv_timeout(Duration::from_secs(1)).unwrap();
        if lifecycle {
            life.suspend();
            life.resume();
        } else {
            client.revoke();
        }
        port.close().await.unwrap();
        late.deliver(&owner).unwrap();
        flush(&receive, &owner);
        assert_eq!(owner.close(), Ok(Close::Closed));
        assert_eq!(data.count("watch"), 0);
        assert_eq!(data.count("activate"), 0);
        assert_eq!(calls.load(Ordering::Acquire), 0);
    }
}
