//! Same actual owner driver and fake !Send device; fence clock is synthetic.
use super::*;
use crate::android_screen_frame::clock::{Clock, Reading};
struct Timed {
    inner: Fake,
    clock: Clock,
    origin: Instant,
    omit: bool,
}
const MONO: i64 = 7_000_000_000_000;
impl Device for Timed {
    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }
    fn check(&mut self) -> crate::android_screen_frame::Result<()> {
        self.inner.check()
    }
    fn start(&mut self) -> crate::android_screen_frame::Result<()> {
        self.inner.start()
    }
    fn start_qualified(&mut self) -> crate::android_screen_frame::Result<()> {
        self.inner.call("qualified");
        self.inner.start()
    }
    fn pause(&mut self) -> crate::android_screen_frame::Result<()> {
        self.inner.pause()
    }
    fn next(&mut self, timeout: u32) -> crate::android_screen_frame::Result<Option<Frame>> {
        self.inner.next(timeout)
    }
    fn preview(&mut self, timeout: u32) -> crate::android_screen_frame::Result<Option<Frame>> {
        self.inner.preview(timeout)
    }
    fn next_qualified(
        &mut self,
        timeout: u32,
    ) -> crate::android_screen_frame::Result<Option<Frame>> {
        let mut frame = self.inner.next(timeout)?;
        if let Some(f) = frame.as_mut().filter(|_| !self.omit) {
            let ns = f.timestamp_ns * 1_000_000;
            f.ready = Some(self.clock.project(
                f.timestamp_ns,
                MONO + ns,
                Reading {
                    before: self.origin + Duration::from_nanos(ns as u64 + 10),
                    monotonic_ns: MONO + ns + 10,
                    after: self.origin + Duration::from_nanos(ns as u64 + 11),
                },
            )?);
        }
        Ok(frame)
    }
}
fn spawn(h: &Harness, omit: bool) -> Owner {
    let h = h.clone();
    let owner = Owner::spawn(move || {
        let t = Instant::now();
        Ok(Timed {
            inner: Fake::new(h),
            clock: Clock::new(Reading {
                before: t,
                monotonic_ns: MONO,
                after: t + Duration::from_nanos(1),
            })?,
            origin: t,
            omit,
        })
    })
    .unwrap();
    assert_eq!(owner.wait_prepared(deadline()).unwrap(), Some((16, 16)));
    owner
}
#[test]
fn qualified_preview_handoffs_keep_the_exact_owner_and_fixed_clock_anchor() {
    let h = Harness::new();
    let mut owner = spawn(&h, false);
    let mut first = owner.acquire(Delivery::QualifiedLatest).unwrap();
    h.push(1);
    let a = take(&mut first);
    let anchor = a.ready.unwrap().anchor();
    assert_eq!(a.ready.unwrap().raw_image_ns(), 1);
    assert_eq!(a.ready.unwrap().signal_ns(), MONO + 1_000_000);
    release(&first);
    let mut preview = owner.acquire(Delivery::Preview).unwrap();
    h.push(2);
    assert!(take(&mut preview).ready.is_none());
    release(&preview);
    let mut next = owner.acquire(Delivery::QualifiedLatest).unwrap();
    h.push(3);
    let b = take(&mut next);
    assert_eq!(b.ready.unwrap().anchor(), anchor);
    assert_eq!(b.timestamp_ns, 3);
    release(&next);
    assert_eq!(joined(&mut owner).end, Ok(()));
    let s = h.0.0.lock().unwrap();
    assert_eq!(s.calls.iter().filter(|x| **x == "claim").count(), 1);
    assert_eq!(s.calls.iter().filter(|x| **x == "qualified").count(), 2);
}
#[test]
fn missing_fence_proof_is_terminal_and_cannot_fall_back_to_raw_delivery() {
    let h = Harness::new();
    let mut owner = spawn(&h, true);
    let mut c = owner.acquire(Delivery::QualifiedLatest).unwrap();
    h.push(1);
    h.wait(|s| s.dropped);
    assert_eq!(
        c.next(deadline()),
        Err(Error::Capture(crate::android_screen_frame::Error::Clock))
    );
    assert!(matches!(
        owner.acquire(Delivery::Preview),
        Err(Error::Capture(crate::android_screen_frame::Error::Clock))
    ));
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(crate::android_screen_frame::Error::Clock))
    );
}
#[test]
fn qualified_ordered_queue_overflow_clears_the_old_frame_and_joins() {
    let h = Harness::new();
    let mut owner = spawn(&h, false);
    let mut c = owner.acquire(Delivery::QualifiedOrdered).unwrap();
    h.push(1);
    h.push(2);
    h.wait(|s| s.dropped);
    assert_eq!(c.next(deadline()), Err(Error::Full));
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::OwnerEnded));
    assert_eq!(joined(&mut owner).end, Err(Error::Full));
}
#[test]
fn devices_without_explicit_qualification_never_start_an_unqualified_capture() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::QualifiedLatest).unwrap();
    h.wait(|s| s.dropped);
    assert_eq!(
        c.next(deadline()),
        Err(Error::Capture(crate::android_screen_frame::Error::Clock))
    );
    assert_eq!(
        h.0.0
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|x| **x == "start")
            .count(),
        0
    );
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(crate::android_screen_frame::Error::Clock))
    );
}
