use super::*;
use crate::{
    audio_source::{Control, Format},
    ios_audio::{
        bridge,
        session::{Close, tests::BridgeFixture},
        sources::Sources,
    },
    source_choices::{self, Selection},
};
use localtake_native_core::Lifecycle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

type Records = Rc<RefCell<Vec<(String, BridgeFixture)>>>;
fn setup(
    uid: &str,
    life: Lifecycle,
    selection: Selection,
) -> (
    Rc<bridge::Owner<impl session::Backend>>,
    Input,
    mpsc::Receiver<bridge::Wake>,
    Records,
    Arc<AtomicBool>,
) {
    let (send, receive) = mpsc::sync_channel(1);
    let slot = Arc::new(AtomicBool::new(false));
    let records: Records = Default::default();
    let seen = records.clone();
    let occupied = slot.clone();
    let main = thread::current().id();
    let sources = Sources::new(uid.into(), life.clone(), move |id, life| {
        assert_eq!(thread::current().id(), main);
        assert!(
            selection.try_lock().is_ok(),
            "native preparation under choice mutex"
        );
        let fixture = BridgeFixture::new(occupied.clone());
        seen.borrow_mut().push((id, fixture.clone()));
        fixture.prepare(life)
    })
    .unwrap();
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
    (Rc::new(owner), Input::new(client), receive, records, slot)
}
fn denied(spec: Spec) {
    thread::spawn(move || {
        let Spec::Audio {
            source,
            live_source,
            ..
        } = spec
        else {
            panic!("audio");
        };
        let expected = Some(audio_source::Error::Session(session::Error::Interrupted));
        assert_eq!(live_source.unwrap()(Instant::now()).err(), expected);
        let (_, plan, _, _) = crate::media_take::tests::plans();
        assert_eq!(source(plan).err(), expected);
    })
    .join()
    .unwrap();
}
fn start<B: session::Backend>(
    spec: Spec,
    owner: &bridge::Owner<B>,
    receive: &mpsc::Receiver<bridge::Wake>,
    original: bool,
) -> audio_source::Source {
    let worker = thread::spawn(move || {
        let Spec::Audio {
            source,
            live_source,
            ..
        } = spec
        else {
            panic!("audio");
        };
        if original {
            let (_, plan, _, _) = crate::media_take::tests::plans();
            source(plan)
        } else {
            live_source.unwrap()(Instant::now())
        }
    });
    receive
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .deliver(owner)
        .unwrap();
    let (source, state) = worker.join().unwrap().unwrap();
    // Factory return proves the Source thread exists, not that its provider
    // passed the initial Access check. Tests below intentionally retire the
    // room after preparation; establish that boundary before racing shutdown.
    wait(|| matches!(*state.borrow(), audio_source::State::Prepared(_)));
    while let Ok(wake) = receive.try_recv() {
        wake.deliver(owner).unwrap();
    }
    source
}
fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn selected_but_unbound_factories_cannot_dispatch_or_prepare() {
    let selection = Selection::default();
    let (owner, input, receive, records, _) =
        setup("private-uid", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local name".into())
        .unwrap();
    let specs = selection.lock().unwrap().specs();
    assert_eq!(specs[0].label(), "Mikrofon 1");
    denied(specs[0].clone());
    assert!(receive.try_recv().is_err());
    assert!(records.borrow().is_empty());
    selection.lock().unwrap().clear().unwrap();
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[test]
fn dropped_room_and_reopened_same_choice_cannot_reauthorize_retained_factories() {
    let selection = Selection::default();
    let (owner, input, receive, records, _) =
        setup("old-uid", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let (specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    let retained = specs[0].clone();
    drop(consent);
    denied(retained);
    let (reopened, consent) = source_choices::freeze(selection.clone()).unwrap();
    denied(reopened[0].clone());
    drop(consent);
    assert!(receive.try_recv().is_err());
    assert!(records.borrow().is_empty());
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[tokio::test(flavor = "current_thread")]
async fn exact_input_and_one_room_support_live_original_live_only_after_each_actual_join() {
    let selection = Selection::default();
    let (owner, input, receive, records, slot) =
        setup("private-uid-ÄΩ", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "friendly private name".into())
        .unwrap();
    let (specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    assert_eq!(specs[0].label(), "Mikrofon 1");
    assert!(selection.lock().unwrap().remove(0).is_err());
    for original in [false, true, false] {
        let mut source = start(specs[0].clone(), &owner, &receive, original);
        assert!(slot.load(Ordering::Acquire));
        assert_eq!(owner.service(), Ok(Close::Pending));
        source.close().await.unwrap();
        receive
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .deliver(&owner)
            .unwrap();
        assert!(!slot.load(Ordering::Acquire));
    }
    assert_eq!(records.borrow().len(), 3);
    for (id, fixture) in records.borrow().iter() {
        assert_eq!(id, "private-uid-ÄΩ");
        assert_eq!(fixture.count("select"), 1);
        assert_eq!(fixture.count("deactivate"), 1);
    }
    drop(consent);
    denied(specs[0].clone());
}
#[test]
fn room_revocation_cancels_waiter_and_late_main_job_without_native_preparation() {
    let selection = Selection::default();
    let (owner, input, receive, records, _) = setup("uid", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let (mut specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    let spec = specs.remove(0);
    let worker = thread::spawn(move || {
        let Spec::Audio { live_source, .. } = spec else {
            panic!()
        };
        live_source.unwrap()(Instant::now()).err()
    });
    let late = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(consent);
    assert_eq!(
        worker.join().unwrap(),
        Some(audio_source::Error::Session(session::Error::Interrupted))
    );
    assert_eq!(late.deliver(&owner), Ok(Close::Closed));
    assert!(records.borrow().is_empty());
}
#[test]
fn new_explicit_uid_and_room_do_not_reactivate_old_factory_or_old_cancellation() {
    let selection = Selection::default();
    let (old_owner, old_input, old_receive, old_records, _) =
        setup("old", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(old_input, "old".into())
        .unwrap();
    let (old_specs, old_consent) = source_choices::freeze(selection.clone()).unwrap();
    drop(old_consent);
    selection.lock().unwrap().clear().unwrap();
    assert_eq!(old_owner.close(), Ok(Close::Closed));
    let (new_owner, input, receive, records, _) =
        setup("new", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "new".into())
        .unwrap();
    let (new_specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    denied(old_specs[0].clone());
    drop(old_owner);
    assert!(old_receive.try_recv().is_err());
    assert!(old_records.borrow().is_empty());
    let source = start(new_specs[0].clone(), &new_owner, &receive, false);
    drop(consent);
    // Source Drop joins on this caller; main owner is still retained separately.
    drop(source);
    while let Ok(wake) = receive.try_recv() {
        wake.deliver(&new_owner).unwrap();
    }
    assert_eq!(new_owner.close(), Ok(Close::Closed));
    assert_eq!(records.borrow()[0].0, "new");
}
#[test]
fn input_revocation_while_choice_mutex_is_held_never_dispatches_native_work() {
    let selection = Selection::default();
    let (owner, input, receive, records, _) = setup("uid", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let mut guard = selection.lock().unwrap();
    guard.remove(0).unwrap();
    assert!(receive.try_recv().is_err());
    assert!(records.borrow().is_empty());
    drop(guard);
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[test]
fn short_suspend_resume_does_not_reuse_a_frozen_room_consent() {
    let life = Lifecycle::default();
    let selection = Selection::default();
    let (owner, input, receive, records, _) = setup("uid", life.clone(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let (specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    life.suspend();
    life.resume();
    denied(specs[0].clone());
    assert!(receive.try_recv().is_err());
    assert!(records.borrow().is_empty());
    drop(consent);
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[test]
fn session_close_revokes_waiter_before_stop_and_retires_only_after_worker_join() {
    let selection = Selection::default();
    let (owner, input, receive, records, _) = setup("uid", Lifecycle::default(), selection.clone());
    let client = input.client.clone();
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let (mut specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    let spec = specs.remove(0);
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let stopped = Arc::new(Mutex::new(Some(stopped)));
    let cancel_count = Rc::new(Cell::new(0));
    let cancelled = cancel_count.clone();
    let before_stop = stopped.clone();
    let retired = Rc::new(Cell::new(0));
    let retirement = retired.clone();
    let native = owner.clone();
    let clearing = selection.clone();
    let mut close = crate::session_close::SessionClose::new(stop, move || {
        assert!(clearing.try_lock().is_ok());
        assert_eq!(native.close(), Ok(Close::Closed));
        clearing.lock().unwrap().clear()?;
        retirement.set(retirement.get() + 1);
        Ok(())
    });
    close.cancel_before_stop(move || {
        assert_eq!(
            before_stop.lock().unwrap().as_mut().unwrap().try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        );
        client.revoke();
        cancelled.set(cancelled.get() + 1);
    });
    let worker = thread::spawn(move || {
        let Spec::Audio { live_source, .. } = spec else {
            panic!()
        };
        assert_eq!(
            live_source.unwrap()(Instant::now()).err(),
            Some(audio_source::Error::Session(session::Error::Interrupted))
        );
        stopped
            .lock()
            .unwrap()
            .take()
            .unwrap()
            .blocking_recv()
            .unwrap();
        drop(consent);
        Ok(())
    });
    let late = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    close.attach(worker);
    assert_eq!(retired.get(), 0);
    close.request();
    close.request();
    wait(|| close.poll());
    assert_eq!(cancel_count.get(), 1);
    assert_eq!(retired.get(), 1);
    assert!(close.evidence().worker_joined);
    assert_eq!(close.result(), Ok(()));
    assert_eq!(late.deliver(&owner), Ok(Close::Closed));
    assert!(records.borrow().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn selection_retirement_preserves_failed_native_cleanup_without_retry() {
    let selection = Selection::default();
    let (owner, input, receive, records, slot) =
        setup("uid", Lifecycle::default(), selection.clone());
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let (specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    let mut source = start(specs[0].clone(), &owner, &receive, false);
    let fixture = records.borrow()[0].1.clone();
    fixture.fail("deactivate");
    drop(consent);
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert_eq!(fixture.count("deactivate"), 0);
    source.close().await.unwrap();
    let failed = owner.close().unwrap_err();
    assert!(failed.blocks_reuse());
    selection.lock().unwrap().clear().unwrap();
    assert_eq!(owner.close(), Err(failed));
    assert_eq!(fixture.count("deactivate"), 1);
    assert!(slot.load(Ordering::Acquire));
    denied(specs[0].clone());
}

#[test]
fn session_close_drop_cancels_queued_factory_before_its_final_join_fallback() {
    let selection = Selection::default();
    let (owner, input, receive, records, _) = setup("uid", Lifecycle::default(), selection.clone());
    let client = input.client.clone();
    selection
        .lock()
        .unwrap()
        .add_ios_input(input, "local".into())
        .unwrap();
    let (mut specs, consent) = source_choices::freeze(selection.clone()).unwrap();
    let spec = specs.remove(0);
    let (stop, _stopped) = tokio::sync::oneshot::channel();
    let mut close = crate::session_close::SessionClose::new(stop, || Ok(()));
    close.cancel_before_stop(move || client.revoke());
    close.attach(thread::spawn(move || {
        let Spec::Audio { source, .. } = spec else {
            panic!()
        };
        let (_, plan, _, _) = crate::media_take::tests::plans();
        assert_eq!(
            source(plan).err(),
            Some(audio_source::Error::Session(session::Error::Interrupted))
        );
        drop(consent);
        Ok(())
    }));
    let late = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(close);
    assert_eq!(late.deliver(&owner), Ok(Close::Closed));
    assert!(records.borrow().is_empty());
}
