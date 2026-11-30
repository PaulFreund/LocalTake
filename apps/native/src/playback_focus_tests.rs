use super::super::{Audio, Controls, Output, factory_with};
use super::*;
use std::{
    sync::{
        Condvar,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

fn owner(audio: &Audio) -> Arc<Signal> {
    Arc::new(
        Signal::new()
            .unwrap()
            .with_owner(audio.clone(), audio.state().revision),
    )
}
#[test]
fn all_losses_disable_the_current_revision_without_gain_resume_or_early_release() {
    for loss in [-1, -2, -3] {
        let registry = Arc::new(Registry::default());
        let audio = Audio::available();
        audio.set_enabled(true);
        let signal = owner(&audio);
        let lease = registry.claim(&signal).unwrap();
        audio.ready(audio.state().revision);
        for event in [1, 0, 2, -4] {
            registry.changed(lease.token, event);
            assert!(audio.state().ready && !signal.stopped());
        }
        registry.changed(lease.token, loss);
        let state = audio.state();
        assert!(!state.enabled && !state.ready && state.error == LOST && signal.stopped());
        registry.changed(lease.token, 1);
        assert!(!audio.state().enabled);
        assert!(
            registry.claim(&owner(&audio)).is_err(),
            "stopped is not closed"
        );
        drop(lease);
        assert!(registry.claim(&owner(&audio)).is_ok());
    }
}
#[test]
fn stale_tokens_and_already_dispatched_callbacks_cannot_stop_a_newer_listen() {
    let registry = Arc::new(Registry::default());
    let audio = Audio::available();
    audio.set_enabled(true);
    let old = owner(&audio);
    let lease = registry.claim(&old).unwrap();
    let token = lease.token;
    audio.set_enabled(false);
    drop(lease);
    audio.set_enabled(true);
    let current = owner(&audio);
    let lease = registry.claim(&current).unwrap();
    assert!(lease.token > token);
    registry.changed(token, -1);
    // Model a callback that upgraded the old Weak before lease release.
    old.failed(LOST);
    assert!(audio.state().enabled && !current.stopped());
    assert!(audio.state().error.is_empty());
    drop(lease);
    registry.changed(token, -2);
    assert!(audio.state().enabled);
}

struct Device {
    signal: Arc<Signal>,
    _lease: Lease,
    close: Option<Arc<(Mutex<bool>, Condvar)>>,
}
impl Output for Device {
    fn capacity(&mut self) -> Result<Option<usize>> {
        self.signal.wait(Duration::from_millis(5));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, _: &[f32]) -> Result<()> {
        Ok(())
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        if let Some(gate) = &self.close {
            let mut closed = gate.0.lock().unwrap();
            while !*closed {
                closed = gate.1.wait(closed).unwrap();
            }
        }
        // Lease field is dropped only after the actual device close above.
    }
}
async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn denied_focus_and_constructor_failure_release_the_token_and_require_explicit_retry() {
    for fail in [DENIED, "synthetic native constructor failure"] {
        let registry = Arc::new(Registry::default());
        let attempts = Arc::new(AtomicUsize::new(0));
        let (r, a) = (registry.clone(), attempts.clone());
        let controls = Controls::default();
        let make = factory_with(
            controls.clone(),
            Arc::new(move |signal| {
                let lease = r.claim(&signal)?;
                if a.fetch_add(1, Ordering::SeqCst) == 0 {
                    if fail == DENIED {
                        signal.failed(DENIED);
                    }
                    return Err(fail);
                }
                Ok(Box::new(Device {
                    signal,
                    _lease: lease,
                    close: None,
                }))
            }),
        );
        let mut port = make();
        controls.toggle();
        until(|| {
            controls
                .state()
                .is_some_and(|s| !s.enabled && s.error == fail)
        })
        .await;
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        until(|| registry.0.lock().unwrap().current.is_none()).await;
        registry.changed(1, 1);
        assert!(!controls.state().unwrap().enabled);
        controls.toggle();
        until(|| controls.state().unwrap().ready).await;
        registry.changed(1, -1);
        assert!(controls.state().unwrap().enabled);
        let token = registry.0.lock().unwrap().current.as_ref().unwrap().0;
        registry.changed(token, -2);
        until(|| !controls.state().unwrap().enabled).await;
        until(|| registry.0.lock().unwrap().current.is_none()).await;
        registry.changed(token, 1);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        assert!(!controls.state().unwrap().enabled);
        port.close().await.unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn fast_retry_and_cancelled_room_close_retain_focus_until_actual_owner_close() {
    let registry = Arc::new(Registry::default());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    struct Release(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
            self.0.1.notify_all();
        }
    }
    let _release = Release(gate.clone());
    let opens = Arc::new(AtomicUsize::new(0));
    let (r, g, count) = (registry.clone(), gate.clone(), opens.clone());
    let controls = Controls::default();
    let make = factory_with(
        controls.clone(),
        Arc::new(move |signal| {
            let lease = r.claim(&signal)?;
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Device {
                signal,
                _lease: lease,
                close: Some(g.clone()),
            }))
        }),
    );
    let mut port = make();
    controls.toggle();
    until(|| controls.state().unwrap().ready).await;
    registry.changed(1, -3);
    controls.toggle();
    tokio::time::sleep(Duration::from_millis(20)).await;
    let retained_before_retry = opens.load(Ordering::SeqCst) == 1
        && registry.0.lock().unwrap().current.as_ref().map(|v| v.0) == Some(1)
        && controls.state().unwrap().enabled
        && !controls.state().unwrap().ready;
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    until(|| opens.load(Ordering::SeqCst) == 2 && controls.state().unwrap().ready).await;
    registry.changed(1, -1);
    assert!(retained_before_retry && controls.state().unwrap().enabled);
    *gate.0.lock().unwrap() = false;
    let cancelled = tokio::time::timeout(Duration::from_millis(20), port.close())
        .await
        .is_err();
    let retained_on_close = registry.0.lock().unwrap().current.as_ref().map(|v| v.0) == Some(2)
        && controls.state().is_some();
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    port.close().await.unwrap();
    assert!(cancelled && retained_on_close && controls.state().is_none());
    assert!(registry.0.lock().unwrap().current.is_none());
}
