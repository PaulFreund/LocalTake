use crate::macos_screen::stream::original::*;
#[path = "recording_tests.rs"]
mod recording;
#[path = "../status/tests.rs"]
mod status;
use crate::macos_screen::stream::{
    self, ChromaLocation, Color as RawColor, Meta, Plan, Progress, Reader, Shared, Time,
    clock::{self, Observation, Relation},
};
use crate::{
    macos_screen::{Error, Result},
    video_encoder::Settings,
    video_source::Color,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 100_000,
    }
}
fn shared() -> Arc<Shared> {
    Shared::timed(
        99,
        Plan {
            width: 16,
            height: 16,
            fps: 30,
            cursor: false,
        },
    )
}
fn original(shared: &Arc<Shared>) -> Originals {
    Reader(shared.clone())
        .originals(settings(), OriginalConsent::granted(7, true).unwrap())
        .unwrap()
}
fn start(shared: &Arc<Shared>) {
    let mut life = shared.lock();
    life.registered = true;
    life.start().unwrap();
    drop(life);
    shared.started(Ok(()));
    assert!(shared.bind_clock());
}
fn time(value: i64, scale: i32) -> Time {
    Time {
        value,
        scale,
        flags: 1,
        epoch: 0,
    }
}
fn sample(n: i64) -> (Meta, stream::Stamp) {
    let origin = Instant::now();
    let at = origin + Duration::from_secs(2) + Duration::from_millis(n as u64 * 100);
    let stamp = clock::project(
        origin,
        time(20_000 + n * 100, 1000),
        Observation {
            status: 0,
            before: at,
            host: time(100_000 + n * 100, 1000),
            after: at + Duration::from_nanos(100),
            relation: Relation {
                rate: 1.,
                source_anchor: time(20, 1),
                host_anchor: time(100, 1),
            },
            checked: at + Duration::from_millis(500),
        },
    )
    .unwrap();
    (
        Meta {
            pts: stamp.source(),
            duration: Time {
                value: -9,
                scale: 0,
                flags: 16,
                epoch: 8,
            },
            display_time: Some(9_007_199_254_740_993 + n as u64),
            color: RawColor::Srgb,
        },
        stamp,
    )
}
fn push(shared: &Arc<Shared>, n: i64) -> Result<bool> {
    let (meta, stamp) = sample(n);
    shared.pool.fill_timed(meta, stamp, |bytes| {
        for p in bytes.chunks_exact_mut(4) {
            p.copy_from_slice(&[10 + n as u8, 20, 30, 255]);
        }
        Ok(())
    })
}
#[test]
fn explicit_permission_and_exact_profile_precede_irreversible_admission() {
    assert!(OriginalConsent::granted(0, true).is_err());
    assert!(OriginalConsent::granted(7, false).is_err());
    let shared = shared();
    let reader = Reader(shared.clone());
    let mut wrong = settings();
    wrong.width = 18;
    assert!(matches!(
        reader.originals(wrong, OriginalConsent::granted(7, true).unwrap()),
        Err(Error::Format)
    ));
    assert!(!shared.pool.ordered());
    let _original = original(&shared);
    assert!(shared.pool.ordered());
    assert!(matches!(
        reader.originals(settings(), OriginalConsent::granted(8, true).unwrap()),
        Err(Error::State)
    ));
}
#[test]
fn live_or_unqualified_or_already_subscribed_capture_cannot_be_relabelled_original() {
    let plan = shared().pool.plan();
    let unqualified = Shared::new(99, plan);
    assert!(
        Reader(unqualified)
            .originals(settings(), OriginalConsent::granted(7, true).unwrap())
            .is_err()
    );
    let shared = shared();
    let reader = Reader(shared.clone());
    reader.subscribe(Arc::new(|| {})).unwrap();
    assert!(
        reader
            .originals(settings(), OriginalConsent::granted(7, true).unwrap())
            .is_err()
    );
    assert!(!shared.pool.ordered());
    let shared = self::shared();
    start(&shared);
    assert!(
        Reader(shared)
            .originals(settings(), OriginalConsent::granted(7, true).unwrap())
            .is_err()
    );
}
#[test]
fn three_originals_are_fifo_and_live_readers_cannot_steal_them() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    for n in 0..3 {
        assert_eq!(push(&shared, n), Ok(true));
    }
    assert!(Reader(shared.clone()).take().is_none());
    assert!(Reader(shared.clone()).subscribe(Arc::new(|| {})).is_err());
    for n in 0..3 {
        let frame = original.take().unwrap().unwrap();
        assert_eq!(frame.info().sequence(), n as u64 + 1);
        assert_eq!(frame.info().meta(), sample(n).0);
        assert!(frame.settings() == settings());
        assert_eq!(
            frame.color(),
            Color::Bt709Limited(crate::video_source::Transfer::Bt709)
        );
        assert_eq!(frame.chroma_location(), ChromaLocation::Center);
        assert_eq!(frame.consent_revision(), 7);
        assert_eq!(frame.bytes().len(), 384);
    }
    assert!(original.take().unwrap().is_none());
    assert_eq!(shared.pool.dropped(), 0);
}
#[test]
fn pressure_stops_new_admission_but_drains_the_accepted_prefix_before_loss() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    for n in 0..12 {
        push(&shared, n).unwrap();
    }
    assert_eq!(push(&shared, 12), Err(Error::Loss));
    assert_eq!(
        shared.pool.loss_reason(),
        Some(stream::loss::Reason::Capacity)
    );
    for n in 0..12 {
        assert_eq!(original.take().unwrap().unwrap().info().sequence(), n + 1);
    }
    assert!(matches!(original.take(), Err(Error::Loss)));
    assert_eq!(push(&shared, 4), Err(Error::Loss));
    assert!(matches!(original.take(), Err(Error::Loss)));
}
#[test]
fn original_reserve_keeps_uhd_byte_ceiling_and_bounded_scheduling_headroom() {
    for (width, height, expected) in [(1280, 720, 12), (1920, 1080, 12), (3840, 2160, 3)] {
        let plan = Plan {
            width,
            height,
            fps: 30,
            cursor: false,
        };
        assert_eq!(plan.original_slots(), expected);
        assert!(plan.original_slots() * plan.bytes() <= 99_532_800);
    }
}
#[test]
fn authorized_warmup_copies_no_prestart_pixels_and_first_in_window_picture_is_ordinal_one() {
    let shared = shared();
    let mut originals = original(&shared);
    Reader(shared.clone()).original_start_at(2_100_000).unwrap();
    start(&shared);
    let (meta, stamp) = sample(0);
    assert_eq!(
        shared
            .pool
            .fill_timed(meta, stamp, |_| panic!("prestart pixels copied")),
        Ok(false)
    );
    assert_eq!(shared.pool.dropped(), 0);
    assert!(originals.take().unwrap().is_none());
    assert_eq!(push(&shared, 1), Ok(true));
    let frame = originals.take().unwrap().unwrap();
    assert_eq!(frame.info().sequence(), 1);
    assert_eq!(frame.info().meta(), sample(1).0);
    assert_eq!(frame.info().presentation_us(), 2_100_000);
}
#[test]
fn callback_lock_pressure_is_terminal_without_waiting_for_pool_lock() {
    let shared = shared();
    let _original = original(&shared);
    start(&shared);
    // A different thread owns the mutex; the callback returns while it is held.
    let pool = shared.pool.clone();
    let guard = pool.state.lock().unwrap();
    let callback = std::thread::spawn(move || push(&shared, 0));
    assert_eq!(callback.join().unwrap(), Err(Error::Loss));
    assert_eq!(pool.loss_reason(), Some(stream::loss::Reason::MutexBusy));
    drop(guard);
    assert_eq!(pool.loss(), Some(Error::Loss));
}
#[test]
fn later_callback_skip_preserves_the_first_loss_cause_and_prefix() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    shared.pool.skip_for(stream::loss::Reason::ClockUnavailable);
    shared.pool.skip();
    assert_eq!(
        shared.pool.loss_reason(),
        Some(stream::loss::Reason::ClockUnavailable)
    );
    assert_eq!(shared.pool.dropped(), 2);
    assert_eq!(original.take().unwrap().unwrap().info().sequence(), 1);
    assert!(matches!(original.take(), Err(Error::Loss)));
    assert!(shared.pool.arm_originals().is_err());
}
#[test]
fn callback_skip_is_terminal_and_never_arms_again() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    shared.pool.skip();
    assert!(original.take().unwrap().is_some());
    assert!(matches!(original.take(), Err(Error::Loss)));
    assert!(shared.pool.arm_originals().is_err());
}
#[test]
fn stop_and_actual_pool_close_keep_originals_available_for_drain() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    for n in 0..2 {
        push(&shared, n).unwrap();
    }
    original.stop();
    shared.pool.close();
    shared.mark_retired();
    for n in 0..2 {
        assert_eq!(original.take().unwrap().unwrap().info().sequence(), n + 1);
    }
    assert!(original.take().unwrap().is_none());
    assert_eq!(shared.pool.dropped(), 0);
}
#[test]
fn copy_admitted_before_stop_is_published_after_stop() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    let (meta, stamp) = sample(0);
    assert!(
        shared
            .pool
            .fill_timed(meta, stamp, |bytes| {
                original.stop();
                for p in bytes.chunks_exact_mut(4) {
                    p.copy_from_slice(&[1, 2, 3, 255]);
                }
                Ok(())
            })
            .unwrap()
    );
    assert_eq!(original.take().unwrap().unwrap().info().meta(), meta);
}
#[test]
fn native_error_is_reported_after_the_preserved_prefix() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    original.fail(Error::Platform);
    assert!(original.take().unwrap().is_some());
    assert!(matches!(original.take(), Err(Error::Platform)));
    assert!(matches!(original.take(), Err(Error::Platform)));
}
#[test]
fn unsupported_color_and_alpha_cannot_create_a_qualified_original() {
    for alpha in [false, true] {
        let shared = shared();
        let mut original = original(&shared);
        start(&shared);
        let (mut meta, stamp) = sample(0);
        if !alpha {
            meta.color = RawColor::Unknown;
        }
        shared
            .pool
            .fill_timed(meta, stamp, |bytes| {
                bytes.fill(0);
                Ok(())
            })
            .unwrap();
        let expected = if alpha { Error::Alpha } else { Error::Color };
        assert!(matches!(original.take(), Err(e) if e == expected));
        assert!(matches!(original.take(), Err(e) if e == expected));
    }
}
#[test]
fn no_sdk_clock_proof_cannot_create_a_qualified_original() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    shared
        .pool
        .fill(sample(0).0, |bytes| {
            bytes.fill(255);
            Ok(())
        })
        .unwrap();
    assert!(matches!(original.take(), Err(Error::Time)));
}
#[test]
fn abandoning_reader_stops_capture_releases_payloads_and_rejects_inflight_copy() {
    let shared = shared();
    let original = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    let (meta, stamp) = sample(1);
    assert_eq!(
        shared.pool.fill_timed(meta, stamp, |bytes| {
            drop(original);
            bytes.fill(255);
            Ok(())
        }),
        Err(Error::Loss)
    );
    assert!(shared.lock().closing);
    let state = shared.pool.state.lock().unwrap();
    assert!(state.abandoned && state.originals.as_ref().unwrap().is_empty());
    assert_eq!(
        shared.pool.loss_reason(),
        Some(stream::loss::Reason::AbandonedCopy)
    );
}
#[test]
fn subscription_reuses_existing_single_wake_and_owner_retirement() {
    let shared = shared();
    let original = original(&shared);
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    original
        .subscribe(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    assert!(original.subscribe(Arc::new(|| {})).is_err());
    start(&shared);
    assert_eq!(original.progress(), Progress::Running);
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    shared.mark_retired();
    assert_eq!(wakes.load(Ordering::SeqCst), 3);
    assert!(shared.notice.lock().unwrap().is_none());
    assert!(original.subscribe(Arc::new(|| {})).is_err());
}
#[test]
fn previous_live_latest_replacement_stays_lossy_and_never_gets_original_proof() {
    let shared = shared();
    start(&shared);
    push(&shared, 0).unwrap();
    push(&shared, 1).unwrap();
    assert_eq!(Reader(shared.clone()).take().unwrap().sequence(), 2);
    assert_eq!(shared.pool.dropped(), 1);
    assert_eq!(shared.pool.loss(), None);
    assert_eq!(shared.pool.loss_reason(), None);
    assert!(
        Reader(shared)
            .originals(settings(), OriginalConsent::granted(7, true).unwrap())
            .is_err()
    );
}

#[test]
fn missing_fifo_ordinal_is_rejected_before_any_qualified_picture() {
    let shared = shared();
    let mut original = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    push(&shared, 1).unwrap();
    // Simulate corrupted delivery inside the private pool, not a public API.
    shared
        .pool
        .state
        .lock()
        .unwrap()
        .originals
        .as_mut()
        .unwrap()
        .pop_front();
    assert!(matches!(original.take(), Err(Error::Loss)));
    assert!(shared.lock().closing);
    assert_eq!(
        shared.pool.loss_reason(),
        Some(stream::loss::Reason::SequenceGap)
    );
}

#[test]
fn recognized_lifecycle_or_pool_poison_never_qualifies_a_picture() {
    for lifecycle in [true, false] {
        let shared = shared();
        let mut original = original(&shared);
        start(&shared);
        push(&shared, 0).unwrap();
        let other = shared.clone();
        assert!(
            std::thread::spawn(move || {
                if lifecycle {
                    let _guard = other.life.lock().unwrap();
                    panic!("synthetic lifecycle poison");
                } else {
                    let _guard = other.pool.state.lock().unwrap();
                    panic!("synthetic pool poison");
                }
            })
            .join()
            .is_err()
        );
        assert!(matches!(original.take(), Err(Error::State)));
    }
}
