use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
fn plan() -> Plan {
    Plan {
        width: 4,
        height: 2,
        fps: 30,
        cursor: false,
    }
}
fn time(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
fn meta(n: i64) -> Meta {
    Meta {
        pts: time(n, 30),
        duration: time(1, 30),
        display_time: Some(n as u64 + 9007199254740993),
        color: Color::Srgb,
    }
}
fn prepared() -> Life {
    let mut life = Life::new(99);
    life.registered = true;
    life
}
fn running() -> Life {
    let mut life = prepared();
    life.start().unwrap();
    life.started(Ok(()));
    life
}
fn pool() -> Arc<frame::Pool> {
    let pool = frame::Pool::new(plan());
    pool.accept(true);
    pool
}
fn push(pool: &Arc<frame::Pool>, n: i64, byte: u8) -> Result<bool> {
    pool.fill(meta(n), |bytes| {
        bytes.fill(byte);
        Ok(())
    })
}
#[test]
fn prepared_is_inert_and_only_one_explicit_start_is_admitted() {
    let mut life = prepared();
    assert_eq!(life.progress(), Progress::Prepared);
    assert_eq!(life.next(), Action::Wait);
    assert!(!life.enter(99, 0));
    life.start().unwrap();
    assert_eq!(life.progress(), Progress::Starting);
    assert_eq!(life.start(), Err(Error::State));
    assert!(!life.enter(99, 0));
    life.started(Ok(()));
    assert_eq!(life.progress(), Progress::Running);
    assert!(life.enter(99, 0));
}
#[test]
fn late_duplicate_start_results_cannot_replace_the_first_outcome() {
    let mut life = running();
    life.started(Err(Error::Platform));
    assert_eq!(life.progress(), Progress::Running);
    life.close();
    life.started(Ok(()));
    assert_eq!(life.progress(), Progress::Closing);
    assert!(!life.enter(99, 0));
}
#[test]
fn close_before_start_removes_output_then_requires_the_real_queue_fence() {
    let mut life = prepared();
    life.close();
    assert_eq!(life.start(), Err(Error::State));
    assert_eq!(life.next(), Action::Remove);
    assert_eq!(life.next(), Action::Wait);
    life.removed(Ok(()));
    assert_eq!(life.next(), Action::Fence);
    assert_eq!(life.next(), Action::Wait);
    life.drained = true;
    assert_eq!(life.next(), Action::Done);
    assert_eq!(life.progress(), Progress::Ended(Ok(())));
}
#[test]
fn cancellation_while_start_is_pending_keeps_owner_until_late_start_then_stop() {
    let mut life = prepared();
    life.start().unwrap();
    life.close();
    assert_eq!(life.next(), Action::Wait);
    life.started(Ok(()));
    assert!(!life.running());
    assert_eq!(life.next(), Action::Stop);
    assert_eq!(life.next(), Action::Wait);
    life.stopped(Ok(()));
    assert_eq!(life.next(), Action::Remove);
    life.removed(Ok(()));
    assert_eq!(life.next(), Action::Fence);
    life.drained = true;
    assert_eq!(life.next(), Action::Done);
}
#[test]
fn failed_start_still_needs_actual_stop_removal_and_fence() {
    let mut life = prepared();
    life.start().unwrap();
    life.started(Err(Error::Platform));
    assert_eq!(life.next(), Action::Stop);
    life.stopped(Ok(()));
    assert_eq!(life.next(), Action::Remove);
    life.removed(Ok(()));
    assert_eq!(life.next(), Action::Fence);
    life.drained = true;
    life.next();
    assert_eq!(life.progress(), Progress::Ended(Err(Error::Platform)));
}
#[test]
fn queue_fence_does_not_release_an_inflight_copy() {
    let mut life = running();
    assert!(life.enter(99, 0));
    life.close();
    assert_eq!(life.next(), Action::Stop);
    life.stopped(Ok(()));
    assert_eq!(life.next(), Action::Remove);
    life.removed(Ok(()));
    assert_eq!(life.next(), Action::Fence);
    life.drained = true;
    assert_eq!(life.next(), Action::Wait);
    life.inflight -= 1;
    assert_eq!(life.next(), Action::Done);
    assert!(!life.enter(99, 0));
}
#[test]
fn failed_stop_retains_the_whole_owner_and_never_attempts_early_removal() {
    let mut life = running();
    life.close();
    assert_eq!(life.next(), Action::Stop);
    life.stopped(Err(Error::Platform));
    assert_eq!(life.progress(), Progress::Retained(Error::Platform));
    for _ in 0..100 {
        assert_eq!(life.next(), Action::Wait);
    }
    life.stopped(Ok(()));
    assert_eq!(life.next(), Action::Wait);
    assert_eq!(life.removal, Call::None);
}
#[test]
fn failed_removal_retains_ownership_and_does_not_invent_a_drain() {
    let mut life = running();
    life.close();
    life.next();
    life.stopped(Ok(()));
    assert_eq!(life.next(), Action::Remove);
    life.removed(Err(Error::Platform));
    assert_eq!(life.progress(), Progress::Retained(Error::Platform));
    assert_eq!(life.next(), Action::Wait);
    assert!(!life.fence);
}
#[test]
fn stream_error_is_not_a_stop_completion_and_cannot_end_retirement() {
    let mut life = running();
    life.fail(Error::Changed);
    assert_eq!(life.next(), Action::Stop);
    life.fail(Error::Platform);
    assert_eq!(life.next(), Action::Wait);
    assert_eq!(life.fault, Some(Error::Changed));
    assert_eq!(life.stop, Call::Pending);
}
#[test]
fn foreign_callbacks_do_nothing_and_unrequested_output_is_terminal() {
    let mut life = running();
    assert!(!life.enter(98, 0));
    assert!(!life.enter(0, 0));
    assert_eq!(life.progress(), Progress::Running);
    assert!(!life.enter(99, 1));
    assert_eq!(life.progress(), Progress::Closing);
    assert_eq!(life.fault, Some(Error::Changed));
}
#[test]
fn held_flight_survives_close_and_drop_decrements_only_its_own_registration() {
    let shared = Shared::new(99, plan());
    {
        let mut life = shared.lock();
        life.registered = true;
        life.start().unwrap();
    }
    shared.started(Ok(()));
    let flight = shared.enter(99, 0).unwrap();
    shared.close();
    assert!(shared.enter(99, 0).is_none());
    assert_eq!(shared.lock().inflight, 1);
    drop(flight);
    assert_eq!(shared.lock().inflight, 0);
}
#[test]
fn retirement_notices_are_coalesced_and_queued_late_delivery_sees_no_freed_address() {
    let retired = Retirement::default();
    assert!(!retired.schedule());
    assert_eq!(retired.attach(0), Err(Error::State));
    retired.attach(123).unwrap();
    assert_eq!(retired.attach(124), Err(Error::State));
    assert!(retired.schedule());
    assert!(!retired.schedule());
    assert_eq!(retired.delivered(), 123);
    assert!(retired.schedule());
    assert!(retired.finish(123));
    assert!(!retired.finish(123));
    assert_eq!(retired.delivered(), 0);
    assert!(!retired.schedule());
}
#[test]
fn old_registration_callbacks_cannot_change_a_new_registration() {
    let old = Shared::new(99, plan());
    old.close();
    old.lock().closed = true;
    let next = Shared::new(99, plan());
    {
        let mut life = next.lock();
        life.registered = true;
        life.start().unwrap();
    }
    old.started(Ok(()));
    old.fail(Error::Platform);
    assert_eq!(next.lock().progress(), Progress::Starting);
    assert_eq!(old.lock().progress(), Progress::Ended(Ok(())));
}
#[test]
fn config_bounds_memory_dimensions_and_native_refresh_rate() {
    for p in [
        Plan { width: 0, ..plan() },
        Plan {
            width: 3842,
            ..plan()
        },
        Plan {
            height: 2162,
            ..plan()
        },
        Plan {
            height: 3,
            ..plan()
        },
        Plan { fps: 0, ..plan() },
        Plan { fps: 61, ..plan() },
    ] {
        assert_eq!(p.validate(), Err(Error::Format));
    }
    let p = Plan {
        width: 1920,
        height: 1080,
        fps: 60,
        cursor: true,
    }
    .validate()
    .unwrap();
    assert_eq!(p.bytes() * 3, 24883200);
    assert_eq!(p.period(), time(1, 60));
}
#[test]
fn only_complete_frame_status_produces_an_image() {
    assert_eq!(frame::complete(0), Ok(true));
    for status in 1..=5 {
        assert_eq!(frame::complete(status), Ok(false));
    }
    for status in [-1, 6, i64::MAX] {
        assert_eq!(frame::complete(status), Err(Error::Format));
    }
}
#[test]
fn padded_bgra_rows_copy_exact_bytes_without_padding() {
    let p = plan();
    let input: Vec<_> = (0..40).collect();
    let mut output = vec![255; p.bytes()];
    p.copy(&input, 24, &mut output).unwrap();
    assert_eq!(&output[..16], &input[..16]);
    assert_eq!(&output[16..], &input[24..40]);
    assert_eq!(p.extent(40, 24), Ok(40));
}
#[test]
fn invalid_native_extents_are_rejected_before_borrow_or_copy() {
    let p = plan();
    for (size, stride) in [
        (31, 16),
        (40, 15),
        (40, 16385),
        (frame::MAX_NATIVE_BYTES + 1, 16),
    ] {
        assert_eq!(p.extent(size, stride), Err(Error::Format));
    }
    assert_eq!(p.copy(&[0; 31], 16, &mut [0; 32]), Err(Error::Format));
    assert_eq!(p.copy(&[0; 32], 16, &mut [0; 31]), Err(Error::Format));
}
#[test]
fn copied_pixels_raw_pts_duration_display_ticks_and_color_remain_one_owned_record() {
    let pool = pool();
    let mut m = meta(1);
    m.pts = time(9007199254740993, 1000000000);
    m.duration = Time::default();
    m.color = Color::Unknown;
    pool.fill(m, |b| {
        b.fill(19);
        Ok(())
    })
    .unwrap();
    let frame = pool.take().unwrap();
    assert_eq!(frame.meta(), m);
    assert_eq!(frame.sequence(), 1);
    assert_eq!(frame.bytes(), [19; 32]);
    assert_eq!(frame.plan(), plan());
    pool.close();
    assert_eq!(frame.meta(), m);
    assert_eq!(frame.bytes(), [19; 32]);
}
#[test]
fn latest_preview_replacement_is_counted_without_claiming_lossless_originals() {
    let pool = pool();
    push(&pool, 1, 1).unwrap();
    push(&pool, 2, 2).unwrap();
    push(&pool, 3, 3).unwrap();
    assert_eq!(pool.dropped(), 2);
    let frame = pool.take().unwrap();
    assert_eq!(frame.meta(), meta(3));
    assert_eq!(frame.bytes(), [3; 32]);
    assert_eq!(frame.sequence(), 3);
}
#[test]
fn three_held_leases_bound_all_buffers_and_release_allows_reuse() {
    let pool = pool();
    let mut held = Vec::new();
    for n in 1..=3 {
        assert_eq!(push(&pool, n, n as u8), Ok(true));
        held.push(pool.take().unwrap());
    }
    assert_eq!(push(&pool, 4, 4), Ok(false));
    assert_eq!(pool.dropped(), 1);
    assert_eq!(held[0].bytes(), [1; 32]);
    drop(held.remove(0));
    assert_eq!(push(&pool, 5, 5), Ok(true));
    let frame = pool.take().unwrap();
    assert_eq!(frame.bytes(), [5; 32]);
    assert_eq!(held[0].bytes(), [2; 32]);
}
#[test]
fn unready_or_closed_pool_never_copies_or_allocates_more_buffers() {
    let pool = frame::Pool::new(plan());
    let called = AtomicUsize::new(0);
    assert_eq!(
        pool.fill(meta(1), |_| {
            called.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        Ok(false)
    );
    pool.accept(true);
    pool.close();
    pool.accept(true);
    assert_eq!(
        pool.fill(meta(2), |_| {
            called.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        Ok(false)
    );
    assert_eq!(called.load(Ordering::SeqCst), 0);
}
#[test]
fn close_during_copy_keeps_borrow_alive_but_does_not_publish_late_pixels() {
    let pool = pool();
    let (entered, ready) = std::sync::mpsc::sync_channel(1);
    let (release, wait) = std::sync::mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let p = pool.clone();
        let writer = scope.spawn(move || {
            p.fill(meta(1), |b| {
                b.fill(9);
                entered.send(()).unwrap();
                wait.recv().unwrap();
                Ok(())
            })
        });
        ready.recv().unwrap();
        pool.close();
        release.send(()).unwrap();
        assert_eq!(writer.join().unwrap(), Ok(false));
    });
    assert!(pool.take().is_none());
}
#[test]
fn copy_error_and_unwind_return_the_same_preallocated_buffer() {
    let pool = pool();
    assert_eq!(
        pool.fill(meta(1), |_| Err(Error::Format)),
        Err(Error::Format)
    );
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pool.fill(meta(1), |_| panic!("synthetic copy failure"))
    }));
    assert!(result.is_err());
    for n in 1..=20 {
        push(&pool, n, n as u8).unwrap();
        drop(pool.take().unwrap());
    }
}
#[test]
fn pts_must_be_valid_and_strictly_increasing_as_exact_rationals() {
    let pool = pool();
    push(&pool, 1, 1).unwrap();
    assert_eq!(
        pool.fill(
            Meta {
                pts: time(2, 60),
                ..meta(2)
            },
            |_| Ok(())
        ),
        Err(Error::Time)
    );
    assert_eq!(push(&pool, 0, 0), Err(Error::Time));
    for bad in [
        Time {
            flags: 3,
            ..time(2, 30)
        },
        Time {
            epoch: 1,
            ..time(2, 30)
        },
        time(-1, 30),
        time(2, 0),
    ] {
        assert_eq!(
            pool.fill(
                Meta {
                    pts: bad,
                    ..meta(2)
                },
                |_| Ok(())
            ),
            Err(Error::Time)
        );
    }
    assert_eq!(push(&pool, 2, 2), Ok(true));
}
#[test]
fn exact_large_fractional_pts_do_not_pass_through_float_or_microsecond_rounding() {
    let pool = pool();
    let first = time(9007199254740993, 1000000000);
    let second = time(9007199254740994, 1000000000);
    for at in [first, second] {
        pool.fill(Meta { pts: at, ..meta(1) }, |b| {
            b.fill(4);
            Ok(())
        })
        .unwrap();
        assert_eq!(pool.take().unwrap().meta().pts, at);
    }
}
#[test]
fn metadata_is_not_inherited_from_a_previous_color_or_display_tick() {
    let pool = pool();
    push(&pool, 1, 1).unwrap();
    drop(pool.take().unwrap());
    let next = Meta {
        color: Color::Unknown,
        display_time: None,
        ..meta(2)
    };
    pool.fill(next, |_| Ok(())).unwrap();
    assert_eq!(pool.take().unwrap().meta(), next);
}
#[test]
fn stop_admission_prevents_new_copies_while_held_frames_remain_readable() {
    let shared = Shared::new(99, plan());
    {
        let mut l = shared.lock();
        l.registered = true;
        l.start().unwrap();
    }
    shared.started(Ok(()));
    push(&shared.pool, 1, 7).unwrap();
    let frame = shared.take().unwrap();
    shared.close();
    assert!(shared.take().is_none());
    assert_eq!(push(&shared.pool, 2, 8), Ok(false));
    assert!(shared.enter(99, 0).is_none());
    assert_eq!(frame.bytes(), [7; 32]);
}
