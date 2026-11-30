use super::super::*;
use super::{Consent, Registration as Guarded};
use crate::video_source::{Source, State};
use std::sync::{atomic::AtomicUsize, mpsc};
#[derive(Default)]
struct Calls {
    starts: AtomicUsize,
    drains: AtomicUsize,
    dropped: AtomicUsize,
}
struct Fake {
    calls: Arc<Calls>,
    entered: Option<mpsc::Sender<()>>,
    release: Option<mpsc::Receiver<()>>,
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.calls.dropped.fetch_add(1, Ordering::AcqRel);
    }
}
impl super::super::Registration for Fake {
    fn prepare(&mut self, _: &str, _: Layout, _: Callback) -> Result<()> {
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.calls.starts.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        if let Some(entered) = self.entered.take() {
            entered.send(()).unwrap();
        }
        if let Some(release) = self.release.take() {
            release.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        Ok(())
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.calls.drains.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
fn consent() -> Consent {
    Consent::new(
        localtake_native_core::Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
    )
}
#[test]
fn revoke_wakes_prepared_source_and_actual_sdk_drain_and_thread_join_remain_required() {
    let scope = consent();
    let calls = Arc::new(Calls::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (a, count, permit) = (scope.clone(), calls.clone(), occupied.clone());
    let settings = managed_test_source::settings(localtake_native_core::Quality::P720);
    let (source, state) = Source::spawn_live(Instant::now(), settings, move |control| {
        let _guard = a.watch_source(&control);
        source::run(control, move |wake| {
            Owner::prepare_with(
                "camera".into(),
                settings,
                permit,
                move || {
                    Guarded::new(
                        Fake {
                            calls: count,
                            entered: Some(entered_tx),
                            release: Some(release_rx),
                        },
                        Some(a),
                    )
                },
                wake,
            )
        })
    })
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while *state.borrow() != State::Prepared {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    scope.revoke();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(calls.starts.load(Ordering::Acquire), 0);
    let (joined_tx, joined_rx) = mpsc::channel();
    let closer = thread::spawn(move || {
        drop(source);
        joined_tx.send(()).unwrap();
    });
    assert!(joined_rx.try_recv().is_err());
    release_tx.send(()).unwrap();
    joined_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    closer.join().unwrap();
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(calls.drains.load(Ordering::Acquire), 1);
    assert_eq!(calls.dropped.load(Ordering::Acquire), 1);
    assert_eq!(*state.borrow(), State::Ended(Ok(())));
}
#[test]
fn revoked_registration_cannot_start_but_native_retirement_is_still_called() {
    let scope = consent();
    let calls = Arc::new(Calls::default());
    let mut native = Guarded::new(
        Fake {
            calls: calls.clone(),
            entered: None,
            release: None,
        },
        Some(scope.clone()),
    );
    scope.revoke();
    assert_eq!(native.start(), Err(Error::Changed));
    native.stop().unwrap();
    native.detach_and_drain().unwrap();
    assert_eq!(calls.starts.load(Ordering::Acquire), 0);
    assert_eq!(calls.drains.load(Ordering::Acquire), 1);
}
