use super::*;
use crate::{
    audio_source::{self, Format},
    ios_audio::{
        session::{self, Close, tests::duplex::Fixture},
        sources::Sources,
    },
};
use localtake_native_core::Lifecycle;
use std::{
    sync::{Condvar, atomic::AtomicBool},
    time::Instant,
};

fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !ready() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Clone)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);
impl Gate {
    fn new() -> Self {
        Self(Arc::new((Mutex::new(false), Condvar::new())))
    }
    fn release(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
    fn block(&self) {
        let mut open = self.0.0.lock().unwrap();
        while !*open {
            open = self.0.1.wait(open).unwrap();
        }
    }
}
struct Release(Gate);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.release();
    }
}
struct Sink {
    signal: Arc<Signal>,
    gate: Option<Gate>,
    entered: Arc<AtomicBool>,
    released: bool,
    panic_after_dispose: bool,
}
impl Output for Sink {
    fn capacity(&mut self) -> Result<Option<usize>> {
        self.signal.wait(Duration::from_millis(2));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        assert!(samples.iter().all(|s| s.is_finite()));
        Ok(())
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.signal.ios_queue_disposed(self.released);
        self.entered.store(true, Ordering::Release);
        if let Some(gate) = &self.gate {
            gate.block();
        }
        if self.panic_after_dispose {
            panic!("synthetic output owner panic after cleanup");
        }
    }
}
fn output(
    access: OutputAccess,
    gate: Option<Gate>,
    released: bool,
    panic_after_dispose: bool,
) -> (Worker, Audio, Arc<AtomicBool>) {
    let audio = Audio::available();
    audio.set_enabled(true);
    let entered = Arc::new(AtomicBool::new(false));
    let observed = entered.clone();
    let worker = Worker::spawn(
        audio.clone(),
        audio.state().revision,
        Arc::new(move |signal| {
            signal.bind_ios_session(access.clone())?;
            signal.ios_queue_attempt()?;
            Ok(Box::new(Sink {
                signal,
                gate: gate.clone(),
                entered: observed.clone(),
                released,
                panic_after_dispose,
            }))
        }),
    )
    .unwrap();
    wait(|| {
        worker
            .signal
            .ios_session
            .get()
            .is_some_and(|r| r.native.load(Ordering::Acquire) == 1)
    });
    (worker, audio, entered)
}
fn input<B: session::Backend>(owner: &session::Owner<B>) -> audio_source::Source {
    let access = owner.access().unwrap();
    access
        .spawn_live(Instant::now(), |control, access| {
            access.check()?;
            control.prepared(Format::float(access.settings())?)?;
            assert!(control.wait_capture().is_none());
            Ok(())
        })
        .unwrap()
        .0
}

#[tokio::test(flavor = "current_thread")]
async fn input_join_preserves_output_until_its_actual_thread_join() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let mut source = input(&owner);
    let access = owner.output_access().unwrap();
    let (mut worker, _audio, _) = output(access, None, true, false);
    source.close().await.unwrap();
    assert!(!worker.signal.stopped());
    assert_eq!(fixture.count("deactivate"), 0);
    assert_eq!(owner.close(), Ok(Close::Pending));
    wait(|| worker.thread.as_ref().unwrap().is_finished());
    assert_eq!(owner.close(), Ok(Close::Pending), "finished is not joined");
    worker.join();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(fixture.count("deactivate"), 1);
    assert!(!fixture.occupied());
}
#[tokio::test(flavor = "current_thread")]
async fn output_join_and_stale_access_do_not_retire_a_still_running_input() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let original = owner.access().unwrap();
    let mut source = input(&owner);
    let first = owner.output_access().unwrap();
    let stale = first.clone();
    let (mut worker, _audio, _) = output(first, None, true, false);
    worker.join();
    assert_eq!(original.check(), Ok(()));
    assert!(stale.check().is_err());
    let next = owner.output_access().unwrap();
    assert!(stale.check().is_err());
    assert_eq!(original.check(), Ok(()));
    let (mut second, _audio, _) = output(next, None, true, false);
    assert!(matches!(stale.claim(), Err(session::Error::Interrupted)));
    second.join();
    assert_eq!(original.check(), Ok(()));
    source.close().await.unwrap();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(fixture.count("activate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn existing_source_keeper_reuses_session_for_live_original_live_while_output_continues() {
    let fixture = Fixture::new();
    let make = fixture.clone();
    let mut sources = Sources::new(
        "private-selected-input".into(),
        Lifecycle::default(),
        move |_, life| make.prepare(life),
    )
    .unwrap();
    fn quiet(control: audio_source::Control, access: session::Access) -> audio_source::Result<()> {
        access.check()?;
        control.prepared(Format::float(access.settings())?)?;
        assert!(control.wait_capture().is_none());
        Ok(())
    }
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let (mut source, _) = sources
        .spawn_live(Instant::now(), move |control, access| {
            send.send(access.clone()).unwrap();
            quiet(control, access)
        })
        .unwrap();
    let stale_input = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    let old_input = sources.acquire(Instant::now()).err();
    assert_eq!(
        old_input,
        Some(crate::ios_audio::sources::Error::Session(
            session::Error::Busy
        ))
    );
    let access = sources.output_access().unwrap();
    let (mut worker, _audio, _) = output(access, None, true, false);
    source.close().await.unwrap();
    for original in [true, false] {
        let (mut next, _) = if original {
            let (_, plan, _, _) = crate::media_take::tests::plans();
            sources.spawn_recording(plan, quiet).unwrap()
        } else {
            sources.spawn_live(Instant::now(), quiet).unwrap()
        };
        assert!(!worker.signal.stopped());
        assert!(stale_input.check().is_err());
        assert!(
            !worker.signal.stopped(),
            "old access cannot retire a later input/output"
        );
        assert_eq!(fixture.count("category"), 1);
        assert_eq!(fixture.count("select"), 1);
        next.close().await.unwrap();
    }
    assert_eq!(fixture.count("deactivate"), 0);
    assert_eq!(sources.close(), Ok(Close::Pending));
    worker.join();
    assert_eq!(sources.close(), Ok(Close::Closed));
    assert_eq!(fixture.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn blocked_output_destructor_and_cancelled_join_wait_keep_session_owned() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let gate = Gate::new();
    let release = Release(gate.clone());
    let notified = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = notified.clone();
    let access = owner
        .output_access()
        .unwrap()
        .notify_on_join(Arc::new(move || {
            count.fetch_add(1, Ordering::AcqRel);
        }));
    let (mut worker, _audio, entered) = output(access, Some(gate.clone()), true, false);
    worker.request_close();
    wait(|| entered.load(Ordering::Acquire));
    assert_eq!(notified.load(Ordering::Acquire), 0);
    assert_eq!(owner.close(), Ok(Close::Pending));
    let join = tokio::task::spawn_blocking(move || worker.join());
    assert!(
        tokio::time::timeout(Duration::from_millis(10), join)
            .await
            .is_err()
    );
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert_eq!(fixture.count("deactivate"), 0);
    drop(release);
    wait(|| notified.load(Ordering::Acquire) == 1);
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(fixture.count("deactivate"), 1);
}
#[test]
fn failed_dispose_or_panicked_worker_quarantines_without_native_retry() {
    for (released, panic) in [(false, false), (true, true)] {
        let fixture = Fixture::new();
        let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
        let (mut worker, _audio, _) = output(owner.output_access().unwrap(), None, released, panic);
        worker.join();
        let error = owner.close().unwrap_err();
        assert!(matches!(error, session::Error::Release(_)));
        assert_eq!(owner.close(), Err(error));
        assert_eq!(fixture.count("deactivate"), 0);
        assert!(fixture.occupied());
    }
}
#[test]
fn failed_release_cannot_be_overridden_by_a_later_success_report() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let (mut worker, _audio, _) = output(owner.output_access().unwrap(), None, false, false);
    worker.request_close();
    wait(|| worker.thread.as_ref().unwrap().is_finished());
    worker.signal.ios_queue_disposed(true);
    worker.join();
    assert!(matches!(owner.close(), Err(session::Error::Release(_))));
    assert!(fixture.occupied());
}
#[test]
fn join_notification_panic_cannot_bypass_a_successful_receipt() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let access = owner
        .output_access()
        .unwrap()
        .notify_on_join(Arc::new(|| panic!("synthetic output notification panic")));
    let (mut worker, _audio, _) = output(access, None, true, false);
    worker.join();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert!(!fixture.occupied());
}
#[test]
fn shared_session_interruption_stops_existing_playback_without_auto_restart() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let (mut worker, audio, _) = output(owner.output_access().unwrap(), None, true, false);
    fixture.interrupt();
    wait(|| worker.thread.as_ref().unwrap().is_finished());
    assert!(worker.signal.stopped());
    assert!(!audio.state().enabled);
    worker.join();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(fixture.count("activate"), 1);
    drop(audio);
}

#[test]
fn poisoned_receipt_storage_quarantines_even_after_successful_queue_disposal() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let (mut worker, _audio, _) = output(owner.output_access().unwrap(), None, true, false);
    let signal = worker.signal.clone();
    assert!(
        std::thread::spawn(move || {
            let _guard = signal.ios_session.get().unwrap().ticket.lock().unwrap();
            panic!("synthetic output receipt poison");
        })
        .join()
        .is_err()
    );
    worker.join();
    assert!(matches!(owner.close(), Err(session::Error::Release(_))));
    assert!(fixture.occupied());
    assert_eq!(fixture.count("deactivate"), 0);
}

#[test]
fn interruption_during_backend_preparation_disables_output_before_ready() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let access = owner.output_access().unwrap();
    let interrupt = fixture.clone();
    let audio = Audio::available();
    audio.set_enabled(true);
    let mut worker = Worker::spawn(
        audio.clone(),
        audio.state().revision,
        Arc::new(move |signal| {
            signal.bind_ios_session(access.clone())?;
            signal.ios_queue_attempt()?;
            interrupt.interrupt();
            Ok(Box::new(Sink {
                signal,
                gate: None,
                entered: Arc::new(AtomicBool::new(false)),
                released: true,
                panic_after_dispose: false,
            }))
        }),
    )
    .unwrap();
    wait(|| worker.thread.as_ref().unwrap().is_finished());
    assert!(!audio.state().enabled);
    assert_eq!(owner.close(), Ok(Close::Pending));
    worker.join();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(fixture.count("deactivate"), 1);
}
