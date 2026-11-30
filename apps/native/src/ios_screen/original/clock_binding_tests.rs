//! Actual Core take/origin objects and the bounded port/Input, with synthetic
//! pixels/SDK clock observations. No replacement Scope origin or capture proof.
use super::{input::Input, scope::Scope};
use crate::ios_screen::{
    Error,
    frames::{
        Chroma, Key, Plan, Tag, VIDEO,
        bgra::{
            Storage,
            tests::{Owned, PLAN, meta},
        },
        ordered::Port,
        pixels,
    },
};
use crate::video_encoder::{Settings, Time};
use crate::video_source::macos::original_tests::fact;
use localtake_native_core::Lifecycle;
use std::time::Duration;
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 30,
        rate_den: 1,
        bitrate: 750_000,
    }
}
fn interval(start: &localtake_native_core::StartedTake) -> Time {
    Time {
        timestamp_us: (start.local_start_ms() * 1000.).round() as u64,
        duration_us: 33_333,
    }
}
#[test]
fn equal_raw_pts_and_numeric_projection_do_not_erase_the_measured_origin() {
    let origin = std::time::Instant::now() - Duration::from_millis(50);
    let m = meta(1, 1);
    let a = fact(origin, 1_000_000, m.pts, 100);
    let b = fact(origin - Duration::from_millis(1), 1_000_000, m.pts, 100);
    assert_eq!(a.source(), b.source());
    assert_eq!(a.local_bounds_ns(), b.local_bounds_ns());
    assert_eq!(a.origin(), origin);
    assert_ne!(a.origin(), b.origin());
    assert_ne!(a, b);
}
#[test]
fn exact_core_origin_and_take_stay_bound_through_bgra_port_and_original_input() {
    let (_clock, prepared, start, _stop) = crate::media_take::tests::plans();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let port = Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared).unwrap();
    port.bind_once().unwrap();
    let p = Owned::new();
    let m = meta(1, 1);
    let stamp = fact(scope.origin(), 1_000_000, m.pts, 100);
    assert_eq!(port.submit_timed_bgra(m, &p, stamp, || Ok(())), Ok(true));
    let frame = port.take().unwrap();
    assert_eq!(frame.sdk_clock().unwrap().origin(), prepared.origin());
    assert_eq!(frame.bound_take().unwrap().token(), prepared.token());
    let mut input = Input::new(prepared.clone(), settings(), port.source()).unwrap();
    input.start(start.clone()).unwrap();
    let sample = input.frame(&frame, interval(&start)).unwrap();
    assert_eq!(sample.prepared().token(), prepared.token());
    assert_eq!(sample.picture().source_meta().pts, stamp.source());
    assert_eq!(sample.picture().bytes().len(), 768);
    assert_eq!(scope.origin(), prepared.origin());
    drop(sample);
    drop(frame);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
}
#[test]
fn foreign_origin_with_equal_pts_and_bounds_fails_before_bgra_lock() {
    let (_clock, prepared, _start, _stop) = crate::media_take::tests::plans();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let port = Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared).unwrap();
    let p = Owned::new();
    let m = meta(1, 1);
    let right = fact(prepared.origin(), 1_000_000, m.pts, 100);
    let wrong = fact(
        prepared.origin() - Duration::from_millis(1),
        1_000_000,
        m.pts,
        100,
    );
    assert_eq!(right.local_bounds_ns(), wrong.local_bounds_ns());
    assert_eq!(
        port.submit_timed_bgra(m, &p, wrong, || Ok(())),
        Err(Error::Time)
    );
    assert_eq!((p.locks.get(), p.unlocks.get()), (0, 0));
    assert!(port.take().is_none());
    assert_eq!(port.completion(), Err(Error::Time));
}
#[test]
fn closed_interrupted_or_wrong_origin_scope_cannot_allocate_take_port() {
    let (_clock, prepared, _start, _stop) = crate::media_take::tests::plans();
    let lifecycle = Lifecycle::default();
    let scope = Scope::new(prepared.origin(), lifecycle.clone());
    lifecycle.suspend();
    assert!(matches!(
        Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared),
        Err(Error::Interrupted)
    ));
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    scope.request_close();
    assert!(matches!(
        Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared),
        Err(Error::State)
    ));
    let scope = Scope::new(
        prepared.origin() - Duration::from_millis(1),
        Lifecycle::default(),
    );
    assert!(matches!(
        Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared),
        Err(Error::Time)
    ));
}
#[test]
fn matching_origin_and_same_source_allocation_do_not_substitute_another_take() {
    let (clock, prepared, mut wire) = crate::media_take::tests::prepared_plan();
    let (start, _stop) = crate::media_take::tests::start_plan(&clock, &prepared, wire.clone());
    wire.id = uuid::Uuid::new_v4();
    let other = clock
        .prepare_take(prepared.room_id(), prepared.participant_id(), wire)
        .unwrap();
    assert_eq!(prepared.origin(), other.origin());
    assert_ne!(prepared.token(), other.token());
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let port = Port::for_take(PLAN, Storage::BgraSrgb, &scope, &other).unwrap();
    let p = Owned::new();
    let m = meta(1, 1);
    let stamp = fact(prepared.origin(), 1_000_000, m.pts, 100);
    port.submit_timed_bgra(m, &p, stamp, || Ok(())).unwrap();
    let frame = port.take().unwrap();
    let mut input = Input::new(prepared, settings(), port.source()).unwrap();
    input.start(start.clone()).unwrap();
    assert!(matches!(
        input.frame(&frame, interval(&start)),
        Err(Error::State)
    ));
    drop(frame);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
}
#[test]
fn room_close_keeps_admitted_prefix_identity_available_for_drain() {
    let (_clock, prepared, start, _stop) = crate::media_take::tests::plans();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let port = Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared).unwrap();
    let p = Owned::new();
    let m = meta(1, 1);
    port.submit_timed_bgra(
        m,
        &p,
        fact(prepared.origin(), 1_000_000, m.pts, 100),
        || Ok(()),
    )
    .unwrap();
    scope.request_close();
    assert!(port.room_is_closing());
    port.stop();
    let frame = port.take().unwrap();
    let mut input = Input::new(prepared, settings(), port.source()).unwrap();
    input.start(start.clone()).unwrap();
    let sample = input.frame(&frame, interval(&start)).unwrap();
    assert_eq!(sample.picture().source_sequence(), 1);
    drop(sample);
    drop(frame);
    assert_eq!(port.completion(), Ok(true));
}
struct Nv12([u8; 768]);
// SAFETY: Both immutable packed planes are owned here through lock/unlock.
unsafe impl pixels::Pixel for Nv12 {
    fn info(&self) -> pixels::Info {
        pixels::Info {
            format: VIDEO,
            width: 16,
            height: 32,
            planes: 2,
            y_width: 16,
            y_height: 32,
            uv_width: 8,
            uv_height: 16,
            y_stride: 16,
            uv_stride: 16,
            bytes: 768,
        }
    }
    fn lock(&self) -> crate::ios_screen::Result<()> {
        Ok(())
    }
    fn unlock(&self) -> crate::ios_screen::Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        unsafe { self.0.as_ptr().add(if index == 0 { 0 } else { 512 }) }
    }
    fn tag(&self, _: Key) -> Tag {
        Tag::Bt709
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
#[test]
fn scoped_nv12_uses_the_same_origin_gate_and_original_source_binding() {
    let (_clock, prepared, start, _stop) = crate::media_take::tests::plans();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let plan = Plan {
        width: 16,
        height: 32,
    };
    let port = Port::for_take(plan, Storage::Nv12, &scope, &prepared).unwrap();
    let m = meta(1, 1);
    port.submit_timed(
        m,
        &Nv12([64; 768]),
        fact(prepared.origin(), 1_000_000, m.pts, 100),
        || Ok(()),
    )
    .unwrap();
    let frame = port.take().unwrap();
    let mut input = Input::new(prepared, settings(), port.source()).unwrap();
    input.start(start.clone()).unwrap();
    let sample = input.frame(&frame, interval(&start)).unwrap();
    assert_eq!(sample.picture().bytes(), &[64; 768]);
    drop(sample);
    drop(frame);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
}
