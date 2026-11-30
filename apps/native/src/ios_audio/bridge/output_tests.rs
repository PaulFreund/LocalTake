use super::*;
use crate::{
    ios_audio::{scope::Input, session::tests::duplex::Fixture},
    playback,
};
use localtake_native_core::playback as port;
use std::sync::atomic::AtomicUsize;
#[path = "playback_tests.rs"]
mod playback_only;

fn duplex() -> (
    Owner<impl session::Backend>,
    Client,
    mpsc::Receiver<Wake>,
    Fixture,
) {
    let life = Lifecycle::default();
    let fixture = Fixture::new();
    let data = fixture.clone();
    let sources = Sources::new(
        "private-selected-input".into(),
        life.clone(),
        move |_, life| data.prepare(life),
    )
    .unwrap();
    let (send, receive) = mpsc::sync_channel(1);
    let (owner, client) = Owner::new(
        sources,
        life,
        Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
        Arc::new(quiet),
    )
    .unwrap();
    (owner, client, receive, fixture)
}
struct Sink {
    signal: Arc<playback::Signal>,
    released: bool,
}
impl playback::Output for Sink {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        thread::sleep(Duration::from_millis(2));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> playback::Result<()> {
        assert_eq!(samples.len(), 960);
        assert!(samples.iter().all(|v| v.is_finite()));
        Ok(())
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.signal.ios_queue_disposed(self.released);
    }
}
fn provider(calls: Arc<AtomicUsize>, released: bool) -> playback::Backend {
    Arc::new(move |signal| {
        signal.ios_queue_attempt()?;
        calls.fetch_add(1, Ordering::AcqRel);
        Ok(Box::new(Sink { signal, released }))
    })
}
async fn turn() {
    tokio::task::yield_now().await;
    thread::sleep(Duration::from_millis(1));
}
async fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !ready() {
        assert!(Instant::now() < deadline, "bounded test wait");
        turn().await;
    }
}
async fn ready<B: session::Backend>(
    owner: &Owner<B>,
    receive: &mpsc::Receiver<Wake>,
    audio: &port::Audio,
) {
    until(|| {
        flush(receive, owner);
        audio.state().ready
    })
    .await;
}
fn output(client: &Client, calls: Arc<AtomicUsize>, released: bool) -> port::Port {
    let port = playback::factory_with(
        Default::default(),
        client.output_backend(provider(calls, released)),
    )();
    port.audio.set_enabled(true);
    port
}

#[tokio::test(flavor = "current_thread")]
async fn output_first_then_live_original_live_reuses_one_main_session() {
    let (owner, client, receive, data) = duplex();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), true);
    ready(&owner, &receive, &port.audio).await;
    for step in 0..3 {
        let (mut input, mut updates) = source(&client, &receive, &owner, step == 1);
        updates
            .wait_for(|s| matches!(s, State::Prepared(_)))
            .await
            .unwrap();
        assert_eq!(data.count("activate"), 1);
        assert_eq!(data.count("select"), 1);
        input.close().await.unwrap();
        flush(&receive, &owner);
        assert_eq!(data.count("deactivate"), 0);
        assert!(port.audio.state().enabled);
    }
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert_eq!(data.count("deactivate"), 1);
    assert!(!data.occupied());
}
#[tokio::test(flavor = "current_thread")]
async fn output_join_does_not_retire_an_existing_input() {
    let (owner, client, receive, data) = duplex();
    let (mut input, mut updates) = source(&client, &receive, &owner, false);
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    let mut port = output(&client, Arc::new(AtomicUsize::new(0)), true);
    ready(&owner, &receive, &port.audio).await;
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(data.count("deactivate"), 0);
    assert!(
        owner
            .wire
            .state()
            .active
            .as_ref()
            .unwrap()
            .1
            .check()
            .is_ok()
    );
    input.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(data.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn answered_output_grant_is_not_reaped_by_a_later_input_request() {
    let (owner, client, receive, data) = duplex();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), true);
    until(|| client.wire.state().pending_output.is_some()).await;
    // Hold the reply at its explicit phase boundary, before the real worker
    // can claim it. No queue is created by this main-thread preparation.
    let request = client.wire.state().pending_output.clone().unwrap();
    request.phase.store(ANSWERED, Ordering::Release);
    let grant = owner.sources.borrow_mut().output_access().unwrap();
    deliver(&receive, &owner).unwrap();
    let caller = client.clone();
    let input = thread::spawn(move || caller.live_factory()(Instant::now()).err());
    until(|| client.wire.state().pending.is_some()).await;
    deliver(&receive, &owner).unwrap();
    assert_eq!(
        client
            .wire
            .state()
            .pending
            .as_ref()
            .unwrap()
            .phase
            .load(Ordering::Acquire),
        WAITING
    );
    assert_eq!(grant.check(), Ok(()));
    assert_eq!(data.count("activate"), 1);
    assert_eq!(data.count("deactivate"), 0);
    client.revoke();
    assert_eq!(input.join().unwrap(), Some(interrupted()));
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(calls.load(Ordering::Acquire), 0);
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_output_waiter_and_late_main_job_do_not_prepare_or_open() {
    let (owner, client, receive, data) = duplex();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), true);
    until(|| client.wire.state().pending_output.is_some()).await;
    let late = receive.recv_timeout(Duration::from_secs(1)).unwrap();
    port.close().await.unwrap();
    assert_eq!(late.deliver(&owner), Ok(Close::Closed));
    flush(&receive, &owner);
    assert_eq!(data.count("activate"), 0);
    assert_eq!(calls.load(Ordering::Acquire), 0);
}
#[tokio::test(flavor = "current_thread")]
async fn timed_out_output_reply_cannot_activate_after_its_worker_ended() {
    let (owner, client, receive, data) = duplex();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), true);
    until(|| client.wire.state().pending_output.is_some()).await;
    let late = receive.recv_timeout(Duration::from_secs(1)).unwrap();
    until(|| !port.audio.state().enabled && !port.audio.state().error.is_empty()).await;
    port.close().await.unwrap();
    late.deliver(&owner).unwrap();
    flush(&receive, &owner);
    assert_eq!(data.count("activate"), 0);
    assert_eq!(calls.load(Ordering::Acquire), 0);
}
#[tokio::test(flavor = "current_thread")]
async fn second_output_request_cannot_cancel_the_first_or_current_input() {
    let (owner, client, receive, data) = duplex();
    let (mut input, _) = source(&client, &receive, &owner, false);
    let calls = Arc::new(AtomicUsize::new(0));
    let mut first = output(&client, calls.clone(), true);
    ready(&owner, &receive, &first.audio).await;
    flush(&receive, &owner);
    let mut second = output(&client, calls.clone(), true);
    until(|| {
        flush(&receive, &owner);
        !second.audio.state().enabled && !second.audio.state().error.is_empty()
    })
    .await;
    second.close().await.unwrap();
    assert!(first.audio.state().enabled);
    assert!(
        owner
            .wire
            .state()
            .active
            .as_ref()
            .unwrap()
            .1
            .check()
            .is_ok()
    );
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert_eq!(data.count("deactivate"), 0);
    first.close().await.unwrap();
    input.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(data.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn closing_bridge_waits_for_both_real_input_and_output_joins() {
    let (owner, client, receive, data) = duplex();
    let (mut input, _) = source(&client, &receive, &owner, false);
    let mut port = output(&client, Arc::new(AtomicUsize::new(0)), true);
    ready(&owner, &receive, &port.audio).await;
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert_eq!(data.count("deactivate"), 0);
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert_eq!(data.count("deactivate"), 0);
    input.close().await.unwrap();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn unknown_output_release_quarantines_shared_owner_without_native_retry() {
    let (owner, client, receive, data) = duplex();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut port = output(&client, calls.clone(), false);
    ready(&owner, &receive, &port.audio).await;
    port.close().await.unwrap();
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
async fn retained_room_output_factory_cannot_reactivate_after_consent_ends() {
    let (owner, client, receive, data) = duplex();
    let mut input = Input::new(client.clone());
    let room = input.bind();
    let calls = Arc::new(AtomicUsize::new(0));
    let factory = room.playback_factory(Default::default(), provider(calls.clone(), true));
    let mut first = factory();
    first.audio.set_enabled(true);
    until(|| client.wire.state().pending_output.is_some()).await;
    let late = receive.recv_timeout(Duration::from_secs(1)).unwrap();
    drop(room);
    first.close().await.unwrap();
    late.deliver(&owner).unwrap();
    flush(&receive, &owner);
    let mut old = factory();
    old.audio.set_enabled(true);
    until(|| !old.audio.state().enabled && !old.audio.state().error.is_empty()).await;
    old.close().await.unwrap();
    assert!(receive.try_recv().is_err());
    assert_eq!(calls.load(Ordering::Acquire), 0);
    assert_eq!(data.count("activate"), 0);
    drop(input.bind());
}
#[tokio::test(flavor = "current_thread")]
async fn input_choice_drop_revokes_output_without_native_work_under_choice_lock() {
    let (owner, client, receive, data) = duplex();
    let mut input = Input::new(client);
    let room = input.bind();
    let calls = Arc::new(AtomicUsize::new(0));
    let factory = room.playback_factory(Default::default(), provider(calls.clone(), true));
    let mut port = factory();
    port.audio.set_enabled(true);
    ready(&owner, &receive, &port.audio).await;
    let selection = crate::source_choices::Selection::default();
    let guard = selection.lock().unwrap();
    drop(input);
    assert_eq!(data.count("deactivate"), 0);
    drop(guard);
    port.close().await.unwrap();
    flush(&receive, &owner);
    assert_eq!(data.count("deactivate"), 1);
    let mut old = factory();
    old.audio.set_enabled(true);
    until(|| !old.audio.state().enabled && !old.audio.state().error.is_empty()).await;
    old.close().await.unwrap();
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert!(receive.try_recv().is_err());
}
