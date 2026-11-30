use super::super::{Authorization, Entitlement, candidate};
use super::*;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
fn isolated_owner() -> Owner {
    Owner::with_broker(Arc::new(Broker::default()))
}
fn status(owner: &Owner) -> Status {
    owner.shared.status()
}

#[test]
fn only_one_request_is_admitted_and_refresh_cannot_clear_pending_state() {
    let owner = isolated_owner();
    let s = candidate();
    let callback = owner.begin(Media::Microphone, s).unwrap();
    assert!(status(&owner).pending);
    assert!(owner.begin(Media::Microphone, s).is_none());
    let mut changed = s;
    changed.authorization = Authorization::Authorized;
    assert!(
        owner
            .snapshot(Media::Microphone, || changed)
            .unwrap()
            .1
            .pending
    );
    let (tx, rx) = mpsc::channel();
    callback.notify(|u| {
        tx.send(u).unwrap();
        Ok(())
    });
    assert!(status(&owner).pending);
    let count = AtomicUsize::new(0);
    assert!(rx.recv().unwrap().apply(|| {
        count.fetch_add(1, Ordering::AcqRel);
    }));
    assert_eq!(count.load(Ordering::Acquire), 1);
    assert!(!status(&owner).pending);
}

#[test]
fn blocked_or_already_decided_status_never_admits_a_request() {
    let owner = isolated_owner();
    for auth in [
        Authorization::Authorized,
        Authorization::Denied,
        Authorization::Restricted,
        Authorization::Unknown,
    ] {
        let mut s = candidate();
        s.authorization = auth;
        assert!(owner.begin(Media::Microphone, s).is_none());
    }
    let mut s = candidate();
    s.sandbox = Entitlement::Unknown;
    assert!(owner.begin(Media::Microphone, s).is_none());
    s = candidate();
    s.purpose = false;
    assert!(owner.begin(Media::Microphone, s).is_none());
    assert!(!status(&owner).pending);
    assert!(owner.begin(Media::Microphone, candidate()).is_some());
}

#[test]
fn inline_or_repeated_native_reply_posts_exactly_one_recheck() {
    let owner = isolated_owner();
    let cb = owner.begin(Media::Microphone, candidate()).unwrap();
    let count = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel();
    for _ in 0..5 {
        cb.notify(|u| {
            count.fetch_add(1, Ordering::AcqRel);
            tx.send(u).unwrap();
            Ok(())
        });
    }
    assert_eq!(count.load(Ordering::Acquire), 1);
    assert!(rx.recv().unwrap().apply(|| {}));
    cb.notify(|_| panic!("duplicate callback after UI completion"));
    assert!(!status(&owner).pending);
}

#[test]
fn rejected_or_panicking_dispatch_releases_pending_without_allowing_stale_replies() {
    for panic in [false, true] {
        let owner = isolated_owner();
        let old = owner.begin(Media::Microphone, candidate()).unwrap();
        old.notify(|_| {
            if panic {
                panic!("synthetic dispatcher failure");
            }
            Err(())
        });
        assert!(!status(&owner).pending);
        assert!(status(&owner).dispatch_failed);
        old.notify(|_| panic!("cannot post the old completion twice"));
        let next = owner.begin(Media::Microphone, candidate()).unwrap();
        assert!(!old.current());
        assert!(next.current());
        old.reject();
        assert!(status(&owner).pending);
        assert!(!status(&owner).dispatch_failed);
        next.reject();
        assert!(!status(&owner).pending);
    }
}

#[test]
fn shutdown_before_callback_or_queued_update_prevents_refresh_and_reopening() {
    for queued in [false, true] {
        let owner = isolated_owner();
        let callback = owner.begin(Media::Microphone, candidate()).unwrap();
        let (tx, rx) = mpsc::channel();
        if queued {
            callback.notify(|u| {
                tx.send(u).unwrap();
                Ok(())
            });
        }
        owner.shutdown();
        owner.shutdown();
        callback.notify(|_| panic!("post after shutdown"));
        if queued {
            assert!(!rx.recv().unwrap().apply(|| panic!("UI after shutdown")));
        }
        assert!(!callback.current());
        assert!(owner.begin(Media::Microphone, candidate()).is_none());
        assert!(
            owner
                .snapshot(Media::Microphone, || panic!("OS query after shutdown"))
                .is_none()
        );
    }
}

#[test]
fn owner_drop_retires_but_a_copied_callback_keeps_its_state_safe() {
    let owner = isolated_owner();
    let callback = owner.begin(Media::Microphone, candidate()).unwrap();
    let retained = Arc::downgrade(&callback.shared);
    drop(owner);
    assert!(retained.upgrade().is_some());
    callback.notify(|_| panic!("callback after owner Drop"));
    drop(callback);
    assert!(retained.upgrade().is_none());
}

#[test]
fn shutdown_during_status_query_cannot_return_a_renderable_snapshot() {
    let owner = isolated_owner();
    assert!(
        owner
            .snapshot(Media::Microphone, || {
                owner.shutdown();
                candidate()
            })
            .is_none()
    );
}

#[test]
fn a_real_callback_thread_can_finish_after_retirement_without_a_ui_write() {
    let owner = isolated_owner();
    let callback = owner.begin(Media::Microphone, candidate()).unwrap();
    let (entered_tx, entered_rx) = mpsc::sync_channel(0);
    let (release_tx, release_rx) = mpsc::sync_channel(0);
    let (update_tx, update_rx) = mpsc::channel();
    let thread = thread::spawn(move || {
        callback.notify(|update| {
            entered_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            update_tx.send(update).unwrap();
            Ok(())
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    owner.shutdown();
    release_tx.send(()).unwrap();
    thread.join().unwrap();
    let update = update_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!update.apply(|| panic!("retired UI write")));
    let fresh = isolated_owner();
    assert!(
        fresh
            .begin(Media::Microphone, candidate())
            .unwrap()
            .current()
    );
}

#[test]
fn late_failed_request_cannot_clear_or_replace_a_new_generation() {
    let owner = isolated_owner();
    let old = owner.begin(Media::Microphone, candidate()).unwrap();
    let (tx, rx) = mpsc::channel();
    old.notify(|u| {
        tx.send(u).unwrap();
        Ok(())
    });
    old.reject();
    let fresh = owner.begin(Media::Microphone, candidate()).unwrap();
    assert!(!old.current());
    assert!(fresh.current());
    assert!(
        !rx.recv()
            .unwrap()
            .apply(|| panic!("old result on new generation"))
    );
    old.reject();
    assert!(status(&owner).pending);
    // A late native KeepAlive return must also be rejected by current().
    assert!(!old.current());
    assert!(fresh.current());
}

#[test]
fn generation_exhaustion_or_poison_closes_instead_of_reusing_an_old_request() {
    let owner = isolated_owner();
    owner.shared.lock().generation = u64::MAX;
    assert!(owner.begin(Media::Microphone, candidate()).is_none());
    assert!(status(&owner).closed);
    let poisoned = isolated_owner();
    let shared = poisoned.shared.clone();
    assert!(
        thread::spawn(move || {
            let _held = shared.0.lock().unwrap();
            panic!("synthetic poisoned state");
        })
        .join()
        .is_err()
    );
    assert!(poisoned.begin(Media::Microphone, candidate()).is_none());
    assert!(status(&poisoned).closed);
}

fn scoped(media: Media) -> Snapshot {
    Snapshot {
        media,
        ..candidate()
    }
}

#[test]
fn media_mismatch_cannot_request_or_render_the_other_permission() {
    let owner = isolated_owner();
    assert!(owner.begin(Media::Camera, candidate()).is_none());
    assert!(
        owner
            .begin(Media::Microphone, scoped(Media::Camera))
            .is_none()
    );
    assert!(owner.snapshot(Media::Camera, candidate).is_none());
    assert!(!status(&owner).pending);
    assert!(owner.begin(Media::Camera, scoped(Media::Camera)).is_some());
}

#[test]
fn unanswered_request_survives_shutdown_drop_and_new_media_owner() {
    for shutdown in [false, true] {
        let broker = Arc::new(Broker::default());
        let first = Owner::with_broker(broker.clone());
        let callback = first.begin(Media::Microphone, candidate()).unwrap();
        if shutdown {
            first.shutdown();
        }
        drop(first);
        let second = Owner::with_broker(broker);
        assert_eq!(status(&second).process_media, Some(Media::Microphone));
        assert!(second.begin(Media::Camera, scoped(Media::Camera)).is_none());
        callback.notify(|_| panic!("retired UI cannot post"));
        assert_eq!(status(&second).process_media, None);
        assert!(second.begin(Media::Camera, scoped(Media::Camera)).is_some());
    }
}

#[test]
fn dropping_all_ui_and_callback_handles_still_does_not_cancel_the_native_question() {
    let broker = Arc::new(Broker::default());
    let first = Owner::with_broker(broker.clone());
    let callback = first.begin(Media::Camera, scoped(Media::Camera)).unwrap();
    drop(first);
    drop(callback);
    // A lost native completion leaves the process slot occupied. No timeout,
    // handle Drop or new owner is evidence that an OS dialog has ended.
    let second = Owner::with_broker(broker);
    assert_eq!(status(&second).process_media, Some(Media::Camera));
    assert!(second.begin(Media::Microphone, candidate()).is_none());
}

#[test]
fn only_proven_non_dispatch_or_actual_reply_can_release_an_unanswered_request() {
    for proof in [false, true] {
        let broker = Arc::new(Broker::default());
        let first = Owner::with_broker(broker.clone());
        let callback = first.begin(Media::Camera, scoped(Media::Camera)).unwrap();
        callback.reject();
        assert!(!status(&first).pending);
        let second = Owner::with_broker(broker);
        assert!(second.begin(Media::Microphone, candidate()).is_none());
        first.shutdown();
        if proof {
            callback.not_started();
        } else {
            callback.notify(|_| panic!("retired UI cannot post"));
        }
        assert!(second.begin(Media::Microphone, candidate()).is_some());
    }
}

#[test]
fn stale_completion_and_non_dispatch_cannot_release_a_new_same_or_other_media_ticket() {
    for media in [Media::Microphone, Media::Camera] {
        let broker = Arc::new(Broker::default());
        let first = Owner::with_broker(broker.clone());
        let old = first.begin(Media::Microphone, candidate()).unwrap();
        first.shutdown();
        old.notify(|_| panic!("retired UI cannot post"));
        let second = Owner::with_broker(broker.clone());
        let fresh = second.begin(media, scoped(media)).unwrap();
        old.notify(|_| panic!("stale completion cannot post"));
        old.not_started();
        old.reject();
        assert_eq!(status(&second).process_media, Some(media));
        assert!(fresh.current());
        let third = Owner::with_broker(broker);
        assert!(third.begin(Media::Camera, scoped(Media::Camera)).is_none());
        fresh.not_started();
        assert!(third.begin(Media::Camera, scoped(Media::Camera)).is_some());
    }
}

#[test]
fn real_completion_releases_process_slot_while_a_retired_ui_update_stays_fenced() {
    let broker = Arc::new(Broker::default());
    let first = Owner::with_broker(broker.clone());
    let old = first.begin(Media::Camera, scoped(Media::Camera)).unwrap();
    let (tx, rx) = mpsc::channel();
    old.notify(|update| {
        tx.send(update).unwrap();
        Ok(())
    });
    assert!(status(&first).pending);
    assert_eq!(status(&first).process_media, None);
    first.shutdown();
    let second = Owner::with_broker(broker);
    let fresh = second.begin(Media::Microphone, candidate()).unwrap();
    assert!(!rx.recv().unwrap().apply(|| panic!("retired UI update")));
    assert_eq!(status(&second).process_media, Some(Media::Microphone));
    assert!(fresh.current());
}

#[test]
fn simultaneous_camera_and_microphone_owners_admit_only_one_request() {
    let broker = Arc::new(Broker::default());
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let (tx, rx) = mpsc::channel();
    let threads = [Media::Microphone, Media::Camera].map(|media| {
        let (broker, barrier, tx) = (broker.clone(), barrier.clone(), tx.clone());
        thread::spawn(move || {
            let owner = Owner::with_broker(broker);
            barrier.wait();
            let callback = owner.begin(media, scoped(media));
            tx.send((owner, callback, media)).unwrap();
        })
    });
    barrier.wait();
    let results = (0..2)
        .map(|_| rx.recv_timeout(Duration::from_secs(3)).unwrap())
        .collect::<Vec<_>>();
    for thread in threads {
        thread.join().unwrap();
    }
    assert_eq!(
        results
            .iter()
            .filter(|(_, callback, _)| callback.is_some())
            .count(),
        1
    );
    for (owner, callback, media) in results {
        if let Some(callback) = callback {
            assert_eq!(status(&owner).process_media, Some(media));
            owner.shutdown();
            assert_eq!(broker.status(), (Some(media), false));
            callback.notify(|_| panic!("retired concurrent owner"));
        }
    }
    assert_eq!(broker.status(), (None, false));
}

#[test]
fn completion_only_requests_fresh_scoped_facts_and_cannot_cache_a_grant() {
    for media in [Media::Microphone, Media::Camera] {
        let owner = isolated_owner();
        let callback = owner.begin(media, scoped(media)).unwrap();
        let (tx, rx) = mpsc::channel();
        callback.notify(|update| {
            tx.send(update).unwrap();
            Ok(())
        });
        assert!(rx.recv().unwrap().apply(|| {
            let mut revoked = scoped(media);
            revoked.authorization = Authorization::Denied;
            let (fresh, state) = owner.snapshot(media, || revoked).unwrap();
            assert!(!fresh.capture_allowed());
            assert!(!fresh.requestable());
            assert!(!state.pending);
            assert_eq!(state.process_media, None);
        }));
    }
}
