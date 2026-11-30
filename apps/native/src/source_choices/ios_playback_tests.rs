use super::*;
#[path = "ios_listen_tests.rs"]
mod listen;
use crate::{
    audio_source::{Control, Format, State},
    ios_audio::{
        bridge,
        scope::Input,
        session::{self, Close, tests::duplex::Fixture},
        sources::Sources,
    },
};
use localtake_native_core::Lifecycle;
use std::{
    sync::{atomic::AtomicUsize, mpsc},
    thread,
    time::{Duration, Instant},
};

fn setup() -> (
    bridge::Owner<impl session::Backend>,
    bridge::Client,
    mpsc::Receiver<bridge::Wake>,
    Fixture,
) {
    let life = Lifecycle::default();
    let data = Fixture::new();
    let seen = data.clone();
    let sources = Sources::new(
        "private-selected-input".into(),
        life.clone(),
        move |_, life| seen.prepare(life),
    )
    .unwrap();
    let (send, receive) = mpsc::sync_channel(1);
    let (owner, client) = bridge::Owner::new(
        sources,
        life,
        Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
        Arc::new(|control: Control, access| {
            access.check()?;
            control.prepared(Format::float(access.settings())?)?;
            assert!(control.wait_capture().is_none());
            Ok(())
        }),
    )
    .unwrap();
    (owner, client, receive, data)
}
fn selected(client: bridge::Client) -> Selection {
    let selection: Selection = Default::default();
    add(&selection, client);
    selection
}
fn add(selection: &Selection, client: bridge::Client) {
    selection
        .lock()
        .unwrap()
        .add_ios_input(Input::new(client), "Synthetic microphone".into())
        .unwrap();
}
struct Sink(Arc<playback::Signal>);
impl playback::Output for Sink {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        thread::sleep(Duration::from_millis(2));
        Ok((!self.0.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> playback::Result<()> {
        assert_eq!(samples.len(), 960);
        assert!(samples.iter().all(|v| v.is_finite()));
        Ok(())
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.0.ios_queue_disposed(true);
    }
}
fn provider(calls: Arc<AtomicUsize>) -> playback::Backend {
    Arc::new(move |signal| {
        signal.ios_queue_attempt()?;
        calls.fetch_add(1, Ordering::AcqRel);
        Ok(Box::new(Sink(signal)))
    })
}
async fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !ready() {
        assert!(Instant::now() < deadline);
        tokio::task::yield_now().await;
        thread::sleep(Duration::from_millis(1));
    }
}
fn flush<B: session::Backend>(owner: &bridge::Owner<B>, receive: &mpsc::Receiver<bridge::Wake>) {
    while let Ok(wake) = receive.try_recv() {
        let _ = wake.deliver(owner);
    }
}
async fn ready<B: session::Backend>(
    owner: &bridge::Owner<B>,
    receive: &mpsc::Receiver<bridge::Wake>,
    audio: &port::Audio,
) {
    until(|| {
        flush(owner, receive);
        audio.state().ready
    })
    .await;
}
async fn denied(port: &port::Port) {
    until(|| !port.audio.state().enabled && !port.audio.state().error.is_empty()).await;
}
fn pending(selection: &Selection) -> Arc<Grant> {
    selection
        .lock()
        .unwrap()
        .ios_playback
        .as_ref()
        .unwrap()
        .grant
        .clone()
}

#[tokio::test(flavor = "current_thread")]
async fn recorder_freeze_pairs_muted_output_and_actual_source_with_one_session() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client);
    let calls = Arc::new(AtomicUsize::new(0));
    let make = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    );
    let mut output = make();
    let ticket = pending(&selection);
    assert!(!output.audio.state().enabled);
    assert_eq!(data.count("activate"), 0);
    assert!(matches!(ticket.resolve(), Err(PENDING)));
    let (specs, consent) = freeze(selection.clone()).unwrap();
    assert!(ticket.resolve().is_ok());
    assert_eq!(data.count("activate"), 0);
    output.audio.set_enabled(true);
    ready(&owner, &receive, &output.audio).await;
    let Spec::Audio { live_source, .. } = specs[0].clone() else {
        panic!("audio")
    };
    let caller = thread::spawn(move || live_source.unwrap()(Instant::now()));
    until(|| {
        flush(&owner, &receive);
        caller.is_finished()
    })
    .await;
    let (mut source, mut updates) = caller.join().unwrap().unwrap();
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    assert_eq!(data.count("activate"), 1);
    assert_eq!(data.count("select"), 1);
    source.close().await.unwrap();
    flush(&owner, &receive);
    assert_eq!(data.count("deactivate"), 0);
    drop(consent);
    output.close().await.unwrap();
    flush(&owner, &receive);
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
    assert_eq!(calls.load(Ordering::Acquire), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn reselecting_same_uid_cannot_validate_an_older_opening_ticket() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut output = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    )();
    let ticket = pending(&selection);
    selection.lock().unwrap().remove(0).unwrap();
    add(&selection, client);
    let (_, consent) = freeze(selection.clone()).unwrap();
    assert!(matches!(ticket.resolve(), Err(STALE)));
    output.audio.set_enabled(true);
    denied(&output).await;
    assert_eq!(calls.load(Ordering::Acquire), 0);
    assert_eq!(data.count("activate"), 0);
    assert!(receive.try_recv().is_err());
    output.close().await.unwrap();
    drop(consent);
    owner.close().unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn second_output_port_cannot_steal_the_pending_room_ticket() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client);
    let calls = Arc::new(AtomicUsize::new(0));
    let make = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    );
    let mut first = make();
    let ticket = pending(&selection);
    let mut second = make();
    assert!(Arc::ptr_eq(&ticket, &pending(&selection)));
    second.audio.set_enabled(true);
    denied(&second).await;
    let (_, consent) = freeze(selection.clone()).unwrap();
    first.audio.set_enabled(true);
    ready(&owner, &receive, &first.audio).await;
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert_eq!(data.count("activate"), 1);
    second.close().await.unwrap();
    drop(consent);
    first.close().await.unwrap();
    flush(&owner, &receive);
    owner.close().unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn closed_unbound_port_does_not_block_a_fresh_room_ticket() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client);
    let calls = Arc::new(AtomicUsize::new(0));
    let make = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    );
    let mut first = make();
    let old = pending(&selection);
    first.close().await.unwrap();
    let mut second = make();
    assert!(!Arc::ptr_eq(&old, &pending(&selection)));
    let (_, consent) = freeze(selection.clone()).unwrap();
    assert!(matches!(old.resolve(), Err(CLOSED)));
    second.audio.set_enabled(true);
    ready(&owner, &receive, &second.audio).await;
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert_eq!(data.count("activate"), 1);
    drop(consent);
    second.close().await.unwrap();
    flush(&owner, &receive);
    owner.close().unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn clearing_selection_cancels_unbound_ticket_without_native_preparation() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client);
    let calls = Arc::new(AtomicUsize::new(0));
    let mut output = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    )();
    let ticket = pending(&selection);
    selection.lock().unwrap().clear().unwrap();
    assert!(selection.lock().unwrap().ios_playback.is_none());
    assert!(matches!(ticket.resolve(), Err(STALE)));
    let (_, consent) = freeze(selection.clone()).unwrap();
    output.audio.set_enabled(true);
    denied(&output).await;
    assert!(matches!(ticket.resolve(), Err(STALE)));
    assert_eq!(calls.load(Ordering::Acquire), 0);
    assert_eq!(data.count("activate"), 0);
    assert!(receive.try_recv().is_err());
    output.close().await.unwrap();
    drop(consent);
    owner.close().unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn unexpected_recorder_first_order_fails_closed_without_rebinding() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client);
    let (_, consent) = freeze(selection.clone()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut output = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    )();
    output.audio.set_enabled(true);
    denied(&output).await;
    assert!(selection.lock().unwrap().ios_playback.is_none());
    assert_eq!(data.count("activate"), 0);
    assert_eq!(calls.load(Ordering::Acquire), 0);
    assert!(receive.try_recv().is_err());
    output.close().await.unwrap();
    drop(consent);
    owner.close().unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn old_bound_output_cannot_borrow_a_later_room_even_after_same_uid_reselection() {
    let (owner, client, receive, data) = setup();
    let selection = selected(client);
    let calls = Arc::new(AtomicUsize::new(0));
    let make = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    );
    let mut first = make();
    let old = pending(&selection);
    let (_, consent) = freeze(selection.clone()).unwrap();
    let retained = old.resolve().unwrap();
    first.audio.set_enabled(true);
    ready(&owner, &receive, &first.audio).await;
    drop(consent);
    until(|| {
        flush(&owner, &receive);
        !data.occupied()
    })
    .await;
    assert!(!first.audio.state().closed);
    selection.lock().unwrap().remove(0).unwrap();
    let (next_owner, next_client, next_receive, next_data) = setup();
    add(&selection, next_client);
    let mut next = make();
    let (_, next_consent) = freeze(selection.clone()).unwrap();
    next.audio.set_enabled(true);
    ready(&next_owner, &next_receive, &next.audio).await;
    let mut stale = playback::factory_with(Default::default(), retained)();
    stale.audio.set_enabled(true);
    denied(&stale).await;
    first.audio.set_enabled(true);
    denied(&first).await;
    assert!(next.audio.state().enabled);
    assert_eq!(calls.load(Ordering::Acquire), 2);
    assert_eq!(data.count("activate"), 1);
    assert_eq!(next_data.count("activate"), 1);
    assert!(receive.try_recv().is_err());
    stale.close().await.unwrap();
    first.close().await.unwrap();
    drop(next_consent);
    next.close().await.unwrap();
    flush(&next_owner, &next_receive);
    owner.close().unwrap();
    next_owner.close().unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn room_without_explicit_ios_input_never_creates_a_default_output() {
    let selection: Selection = Default::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut output = factory(
        selection.clone(),
        Default::default(),
        provider(calls.clone()),
    )();
    let (specs, consent) = freeze(selection.clone()).unwrap();
    assert!(specs.is_empty());
    output.audio.set_enabled(true);
    denied(&output).await;
    assert!(output.audio.state().error.contains("Mikrofoneingang"));
    assert_eq!(calls.load(Ordering::Acquire), 0);
    output.close().await.unwrap();
    drop(consent);
}
