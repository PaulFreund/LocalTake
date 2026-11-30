//! Receive-only consent with the actual playback worker. Every microphone
//! method in the SDK fixture panics; these tests never open native audio.
use super::*;
use crate::ios_audio::{scope::Output, session::tests::playback::Fixture as Only};
use std::sync::{Condvar, Mutex};

fn listen(
    life: Lifecycle,
) -> (
    bridge::Owner<impl session::Backend>,
    bridge::Client,
    mpsc::Receiver<bridge::Wake>,
    Only,
) {
    let data = Only::new();
    let seen = data.clone();
    let sources = Sources::playback(life.clone(), move |life| seen.prepare(life)).unwrap();
    let (send, receive) = mpsc::sync_channel(1);
    let (owner, client) = bridge::Owner::new(
        sources,
        life,
        Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
        Arc::new(|_, _| panic!("receive-only must not create an input")),
    )
    .unwrap();
    (owner, client, receive, data)
}
fn select_output(client: bridge::Client) -> Selection {
    let selection: Selection = Default::default();
    selection
        .lock()
        .unwrap()
        .set_ios_output(Some(Output::new(client).unwrap()))
        .unwrap();
    selection
}
#[derive(Default)]
struct EndGate {
    hold: Mutex<bool>,
    entered: AtomicBool,
    wake: Condvar,
}
impl EndGate {
    fn release(&self) {
        *self.hold.lock().unwrap() = false;
        self.wake.notify_all();
    }
}
struct GatedSink {
    signal: Arc<playback::Signal>,
    end: Arc<EndGate>,
    released: bool,
}
impl playback::Output for GatedSink {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        thread::sleep(Duration::from_millis(1));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> playback::Result<()> {
        assert_eq!(samples.len(), 960);
        Ok(())
    }
}
impl Drop for GatedSink {
    fn drop(&mut self) {
        let mut hold = self.end.hold.lock().unwrap();
        self.end.entered.store(true, Ordering::Release);
        let limit = Instant::now() + Duration::from_secs(5);
        while *hold && Instant::now() < limit {
            hold = self
                .end
                .wake
                .wait_timeout(hold, limit.saturating_duration_since(Instant::now()))
                .unwrap()
                .0;
        }
        self.signal.ios_queue_disposed(self.released && !*hold);
    }
}
fn gated(end: Arc<EndGate>, released: bool) -> playback::Backend {
    Arc::new(move |signal| {
        signal.ios_queue_attempt()?;
        Ok(Box::new(GatedSink {
            signal,
            end: end.clone(),
            released,
        }))
    })
}

#[tokio::test(flavor = "current_thread")]
async fn receive_choice_has_no_source_row_or_input_spec_and_cannot_coexist_with_capture() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let selection = select_output(client);
    let mut choices = selection.lock().unwrap();
    assert!(choices.rows().is_empty() && choices.specs().is_empty());
    assert_eq!(choices.len(), 0);
    assert!(!choices.has_microphone() && !choices.audio_requested());
    assert!(choices.ios_output_selected());
    assert!(
        choices
            .add(
                Kind::Input,
                "arbitrary-input".into(),
                "must not open".into()
            )
            .is_err()
    );
    let (capture, input, _, _) = setup();
    assert!(Output::new(input.clone()).is_err());
    assert!(
        choices
            .add_ios_input(Input::new(input), "capture".into())
            .is_err()
    );
    assert_eq!(data.count("watch"), 0);
    choices.set_ios_output(None).unwrap();
    drop(choices);
    assert!(receive.try_recv().is_err());
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(capture.close(), Ok(Close::Closed));
}

#[tokio::test(flavor = "current_thread")]
async fn receive_consent_waits_actual_output_join_and_old_backend_cannot_borrow_next_room() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let selection = select_output(client);
    let end = Arc::new(EndGate::default());
    *end.hold.lock().unwrap() = true;
    let mut output = factory(
        selection.clone(),
        Default::default(),
        gated(end.clone(), true),
    )();
    let grant = pending(&selection);
    let (specs, consent) = freeze(selection.clone()).unwrap();
    assert!(specs.is_empty());
    let retained = grant.resolve().unwrap();
    output.audio.set_enabled(true);
    ready(&owner, &receive, &output.audio).await;
    output.request_close();
    until(|| end.entered.load(Ordering::Acquire)).await;
    assert!(selection.lock().unwrap().locked());
    assert!(
        tokio::time::timeout(Duration::from_millis(20), consent.close_ios_playback())
            .await
            .is_err()
    );
    assert!(data.occupied());
    assert_eq!(data.count("deactivate"), 0);
    end.release();
    output.close().await.unwrap();
    consent.close_ios_playback().await;
    drop(consent);
    flush(&owner, &receive);
    assert!(!selection.lock().unwrap().locked());
    assert!(!selection.lock().unwrap().ios_output_selected());
    selection.lock().unwrap().set_ios_output(None).unwrap();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
    let (next_owner, next_client, next_receive, next_data) = listen(Lifecycle::default());
    selection
        .lock()
        .unwrap()
        .set_ios_output(Some(Output::new(next_client).unwrap()))
        .unwrap();
    let mut next = factory(
        selection.clone(),
        Default::default(),
        gated(Arc::default(), true),
    )();
    let (_, next_consent) = freeze(selection.clone()).unwrap();
    next.audio.set_enabled(true);
    ready(&next_owner, &next_receive, &next.audio).await;
    let mut stale = playback::factory_with(Default::default(), retained)();
    stale.audio.set_enabled(true);
    denied(&stale).await;
    assert_eq!(next_data.count("activate"), 1);
    assert_eq!(data.count("activate"), 1);
    stale.close().await.unwrap();
    next.close().await.unwrap();
    next_consent.close_ios_playback().await;
    drop(next_consent);
    flush(&next_owner, &next_receive);
    next_owner.close().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn uncertain_receive_dispose_never_unlocks_consent_even_after_real_worker_end() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let selection = select_output(client);
    let mut output = factory(
        selection.clone(),
        Default::default(),
        gated(Arc::default(), false),
    )();
    let (_, consent) = freeze(selection.clone()).unwrap();
    output.audio.set_enabled(true);
    ready(&owner, &receive, &output.audio).await;
    output.close().await.unwrap();
    flush(&owner, &receive);
    assert!(
        tokio::time::timeout(Duration::from_millis(20), consent.close_ios_playback())
            .await
            .is_err()
    );
    drop(consent);
    assert!(selection.lock().unwrap().locked());
    assert!(freeze(selection.clone()).is_none());
    assert!(owner.close().is_err());
    assert!(owner.close().is_err());
    assert_eq!(data.count("activate"), 1);
    assert_eq!(data.count("deactivate"), 0);
    assert!(data.occupied());
}

#[tokio::test(flavor = "current_thread")]
async fn receive_pause_requires_fresh_output_owner_but_never_consumes_a_microphone_choice() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let selection = select_output(client);
    let mut output = factory(
        selection.clone(),
        Default::default(),
        gated(Arc::default(), true),
    )();
    let grant = pending(&selection);
    let (_, consent) = freeze(selection.clone()).unwrap();
    for expected in [1, 2] {
        output.audio.set_enabled(true);
        ready(&owner, &receive, &output.audio).await;
        assert_eq!(data.count("activate"), expected);
        output.audio.set_enabled(false);
        until(|| {
            flush(&owner, &receive);
            data.count("deactivate") == expected
        })
        .await;
        assert!(!grant.ended());
        assert!(selection.lock().unwrap().locked());
        assert!(selection.lock().unwrap().specs().is_empty());
    }
    output.close().await.unwrap();
    consent.close_ios_playback().await;
    drop(consent);
    flush(&owner, &receive);
    owner.close().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn receive_reselection_cannot_validate_old_pending_opening_or_enable_ui_admission() {
    let (owner, client, receive, data) = listen(Lifecycle::default());
    let selection = select_output(client);
    let controls = playback::Controls::default();
    let mut output = factory(
        selection.clone(),
        controls.clone(),
        gated(Arc::default(), true),
    )();
    let old = pending(&selection);
    assert!(!controls.ios_granted());
    selection.lock().unwrap().set_ios_output(None).unwrap();
    let (next, next_client, _, next_data) = listen(Lifecycle::default());
    selection
        .lock()
        .unwrap()
        .set_ios_output(Some(Output::new(next_client).unwrap()))
        .unwrap();
    let (_, consent) = freeze(selection.clone()).unwrap();
    assert!(matches!(old.resolve(), Err(STALE)));
    assert!(!controls.ios_granted());
    output.audio.set_enabled(true);
    denied(&output).await;
    assert_eq!(data.count("watch"), 0);
    assert_eq!(next_data.count("watch"), 0);
    assert!(receive.try_recv().is_err());
    output.close().await.unwrap();
    consent.close_ios_playback().await;
    drop(consent);
    owner.close().unwrap();
    next.close().unwrap();
}
