//! Actual process gate wrappers across independent rooms, with real own workers.
//! SDK/pixels and original consumer/codec are synthetic; no Apple SDK or RTP.
use super::*;
use crate::ios_screen::{process, process::fixture::*};
use crate::video_encoder::macos::ios_screen::fixture::Factory;
use std::sync::atomic::Ordering;

fn finish(owner: &mut Owner<Fake>, control: &Control, scope: &Scope, probe: &Probe, frames: usize) {
    scope.request_close();
    wait(|| {
        owner.poll();
        control.stop_pending()
    });
    control.stop_ack();
    wait(|| owner.poll() == Phase::Ended(Ok(())));
    assert_eq!(scope.phase(), Phase::Ended(Ok(())));
    assert!(owner.capture.is_none() && owner.worker.is_none() && owner.permit.is_none());
    probe.joined(frames);
    free();
}

#[test]
fn process_gates_are_inert_distinct_and_native_proof_rejects_raw_or_room_local_permits() {
    let _serial = SERIAL.lock().unwrap();
    free();
    assert!(Arc::ptr_eq(&process::media(), &process::media()));
    assert!(Arc::ptr_eq(&process::sdk(), &process::sdk()));
    assert!(!Arc::ptr_eq(&process::media(), &process::sdk()));
    let raw = Permit::acquire(process::sdk()).unwrap();
    assert_eq!(process::check_media(&raw), Err(Error::State));
    drop(raw);
    let local = Permit::acquire(Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(process::check_media(&local), Err(Error::State));
    drop(local);
    let media = Permit::acquire(process::media()).unwrap();
    assert_eq!(process::check_media(&media), Ok(()));
    assert!(!process::sdk().load(Ordering::Acquire));
    drop(media);
    free();
    let first = room();
    let control = Arc::new(Control::default());
    control.preflight_error.store(true, Ordering::Release);
    let probe = Arc::new(Probe::default());
    assert!(matches!(
        control.original(&first.original(), probe.clone()),
        Err(Error::Unavailable)
    ));
    assert_eq!(
        first.original().phase(),
        Phase::Ended(Err(Error::Unavailable))
    );
    assert_eq!(probe.created.load(Ordering::Acquire), 0);
    assert_eq!(control.opens.load(Ordering::Acquire), 1);
    assert_eq!(control.drops.load(Ordering::Acquire), 1);
    free();
    let first = room();
    let a = Arc::new(Control::default());
    let p = Arc::new(Probe::default());
    let mut owner = a.original(&first.original(), p.clone()).unwrap();
    let second = room();
    assert!(!first.is(&second) && !first.original().is(&second.original()));
    let b = Arc::new(Control::default());
    let q = Arc::new(Probe::default());
    assert!(matches!(
        b.original(&second.original(), q.clone()),
        Err(Error::Busy)
    ));
    assert_eq!(second.original().phase(), Phase::Ended(Err(Error::Busy)));
    assert_eq!(b.factories.load(Ordering::Acquire), 0);
    assert_eq!(b.opens.load(Ordering::Acquire), 0);
    assert_eq!(q.created.load(Ordering::Acquire), 0);
    finish(&mut owner, &a, &first.original(), &p, 0);
    // A rejected original attempt remains one-use; a fresh explicit room scope
    // may open after join. No old callback or scope can revoke that new owner.
    let fresh = room();
    let mut next = b.original(&fresh.original(), q.clone()).unwrap();
    first.request_close();
    a.cb().started(Ok(()));
    a.cb().stopped(Err(Error::Platform));
    assert!(
        !a.cb()
            .borrowed(0, false, |_| panic!("old process callback"))
    );
    assert_eq!(next.poll(), Phase::Running);
    finish(&mut next, &b, &fresh.original(), &q, 0);
}

#[test]
fn live_room_holds_shared_process_gate_after_sdk_retirement_until_encoder_destructor_join() {
    let _serial = SERIAL.lock().unwrap();
    free();
    let first = room();
    let live = Arc::new(Control::default());
    let factory = Factory::default();
    let held = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_drop = Some(held.clone());
    let mut owner = live.live(&first, factory.clone()).unwrap();
    assert!(live.frame(false));
    wait(|| {
        owner.poll();
        first.stats().attempted_frames == 1
    });
    owner.request_close();
    wait(|| {
        owner.poll();
        live.stop_pending() && held.entered()
    });
    live.stop_ack();
    wait(|| {
        owner.poll();
        live.drops.load(Ordering::Acquire) == 1
    });
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!first.ended());
    let second = room();
    let original = Arc::new(Control::default());
    let probe = Arc::new(Probe::default());
    assert!(matches!(
        original.original(&second.original(), probe.clone()),
        Err(Error::Busy)
    ));
    assert_eq!(original.factories.load(Ordering::Acquire), 0);
    assert_eq!(original.opens.load(Ordering::Acquire), 0);
    assert_eq!(probe.created.load(Ordering::Acquire), 0);
    held.open();
    wait(|| owner.poll() == Phase::Ended(Ok(())));
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    free();
    let fresh = room();
    let mut next = original.original(&fresh.original(), probe.clone()).unwrap();
    assert!(original.frame(true));
    live.cb().stopped(Err(Error::Platform));
    first.request_close();
    assert_eq!(next.poll(), Phase::Running);
    finish(&mut next, &original, &fresh.original(), &probe, 1);
}

#[test]
fn original_room_holds_shared_process_gate_after_sdk_retirement_until_consumer_destructor_join() {
    let _serial = SERIAL.lock().unwrap();
    free();
    let first = room();
    let original = Arc::new(Control::default());
    let probe = Arc::new(Probe::default());
    probe.hold.store(true, Ordering::Release);
    let mut owner = original.original(&first.original(), probe.clone()).unwrap();
    assert!(original.frame(true));
    first.original().request_close();
    wait(|| {
        owner.poll();
        original.stop_pending()
    });
    original.stop_ack();
    wait(|| {
        owner.poll();
        owner.sdk_result == Some(Ok(())) && probe.gate.entered()
    });
    assert!(owner.worker_result.is_none());
    assert_eq!(original.drops.load(Ordering::Acquire), 1);
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    let second = room();
    let live = Arc::new(Control::default());
    let factory = Factory::default();
    assert!(matches!(
        live.live(&second, factory.clone()),
        Err(Error::Busy)
    ));
    assert_eq!(live.factories.load(Ordering::Acquire), 0);
    assert_eq!(live.opens.load(Ordering::Acquire), 0);
    assert_eq!(factory.0.lock().unwrap().creates, 0);
    assert!(second.original().available());
    assert_eq!(second.progress(), Phase::Starting);
    probe.gate.open();
    wait(|| owner.poll() == Phase::Ended(Ok(())));
    probe.joined(1);
    free();
    let mut next = live.live(&second, factory.clone()).unwrap();
    assert!(live.frame(false));
    wait(|| {
        next.poll();
        second.stats().attempted_frames == 1
    });
    first.request_close();
    original.cb().stopped(Err(Error::Platform));
    finish_live(&mut next, &live);
    assert_eq!(factory.0.lock().unwrap().creates, 1);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    free();
}

#[test]
fn actual_original_worker_join_before_sdk_reply_still_blocks_another_room_and_pending_start_needs_late_ack()
 {
    let _serial = SERIAL.lock().unwrap();
    for pending in [false, true] {
        free();
        let first = room();
        let original = Arc::new(Control::default());
        original.pending_start.store(pending, Ordering::Release);
        let probe = Arc::new(Probe::default());
        let mut owner = original.original(&first.original(), probe.clone()).unwrap();
        first.original().request_close();
        wait(|| {
            owner.poll();
            owner.worker_result == Some(Ok(()))
        });
        assert!(owner.worker.is_none());
        assert!(owner.sdk_result.is_none() && owner.capture.is_some());
        assert_eq!(original.drops.load(Ordering::Acquire), 0);
        assert!(process::sdk().load(Ordering::Acquire));
        assert!(process::media().load(Ordering::Acquire));
        probe.joined(0);
        let second = room();
        let live = Arc::new(Control::default());
        let factory = Factory::default();
        assert!(matches!(
            live.live(&second, factory.clone()),
            Err(Error::Busy)
        ));
        assert_eq!(live.opens.load(Ordering::Acquire), 0);
        if pending {
            assert!(!original.stop_pending());
            assert!(
                !original
                    .cb()
                    .borrowed(0, false, |_| panic!("closed pending source"))
            );
            original.cb().started(Ok(()));
        }
        wait(|| {
            owner.poll();
            original.stop_pending()
        });
        original.stop_ack();
        wait(|| owner.poll() == Phase::Ended(Ok(())));
        free();
        let mut next = live.live(&second, factory).unwrap();
        finish_live(&mut next, &live);
        free();
    }
}
