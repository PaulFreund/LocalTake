//! Fake SDK edges; actual owner, Reader, lease, color conversion and retirement.
use super::*;
use crate::android_screen_frame::{
    clock::{Clock, Reading},
    stream::{Profile, Stream},
};
use localtake_native_core::Quality;
const MONO: i64 = 9_000_000_000_000;
struct Timed {
    inner: Fake,
    clock: Clock,
    anchor: Instant,
    bad_color: bool,
}
impl Device for Timed {
    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }
    fn check(&mut self) -> super::super::super::Result<()> {
        self.inner.check()
    }
    fn start(&mut self) -> super::super::super::Result<()> {
        self.inner.start()
    }
    fn start_qualified(&mut self) -> super::super::super::Result<()> {
        self.inner.call("qualified");
        self.inner.start()
    }
    fn pause(&mut self) -> super::super::super::Result<()> {
        self.inner.pause()
    }
    fn next(&mut self, t: u32) -> super::super::super::Result<Option<Frame>> {
        self.inner.next(t)
    }
    fn next_qualified(&mut self, t: u32) -> super::super::super::Result<Option<Frame>> {
        let mut f = self.inner.next(t)?;
        if let Some(f) = &mut f {
            let now = Instant::now();
            let ns = now.duration_since(self.anchor).as_nanos() as i64;
            f.ready = Some(self.clock.project(
                f.timestamp_ns,
                MONO + f.timestamp_ns * 1_000_000,
                Reading {
                    before: now,
                    monotonic_ns: MONO + ns,
                    after: now,
                },
            )?);
            if self.bad_color {
                f.color = None;
            }
        }
        Ok(f)
    }
}
fn spawn(h: &Harness, bad_color: bool) -> Owner {
    let h = h.clone();
    let o = Owner::spawn(move || {
        let anchor = Instant::now() - Duration::from_millis(100);
        Ok(Timed {
            inner: Fake::new(h),
            clock: Clock::new(Reading {
                before: anchor,
                monotonic_ns: MONO,
                after: anchor,
            })?,
            anchor,
            bad_color,
        })
    })
    .unwrap();
    assert_eq!(o.wait_prepared(deadline()).unwrap(), Some((16, 16)));
    o
}
#[test]
fn qualified_stream_uses_real_reader_and_retains_authority_until_pause_finishes() {
    let h = Harness::new();
    let _unblock = Unblock(h.clone());
    let mut owner = spawn(&h, false);
    let origin = Instant::now() - Duration::from_secs(1);
    let mut stream = Stream::acquire(
        &owner,
        Profile::new(16, 16, Quality::P720).unwrap(),
        origin,
        true,
    )
    .unwrap();
    h.push(1);
    let picture = stream.next(deadline()).unwrap().unwrap();
    assert_eq!(picture.bytes().len(), 384);
    assert_eq!(picture.timing().fact().raw_image_ns(), 1);
    assert_eq!(picture.timing().fact().signal_ns(), MONO + 1_000_000);
    assert_eq!(
        picture.source_color().data_space(),
        crate::android_screen_frame::DATASPACE_SRGB
    );
    drop(picture);
    h.edit(|s| s.pause_gate = true);
    stream.request_close();
    h.called("pause", 1);
    assert_eq!(stream.wait_retired(short()), None);
    assert!(matches!(owner.acquire(Delivery::Preview), Err(Error::Busy)));
    h.edit(|s| s.pause_gate = false);
    assert_eq!(stream.wait_retired(deadline()), Some(Retirement::Paused));
    assert_eq!(stream.retirement(), Some(Retirement::Paused));
    drop(stream);
    let preview = owner.acquire(Delivery::Preview).unwrap();
    release(&preview);
    assert_eq!(joined(&mut owner).end, Ok(()));
}
#[test]
fn conversion_failure_retires_the_exact_consumer_and_remains_latched() {
    let h = Harness::new();
    let mut owner = spawn(&h, true);
    let mut stream = Stream::acquire(
        &owner,
        Profile::new(16, 16, Quality::P720).unwrap(),
        Instant::now() - Duration::from_secs(1),
        false,
    )
    .unwrap();
    h.push(1);
    assert!(matches!(
        stream.next(deadline()),
        Err(crate::android_screen_frame::stream::Error::Color)
    ));
    assert!(matches!(
        stream.next(deadline()),
        Err(crate::android_screen_frame::stream::Error::Color)
    ));
    assert_eq!(stream.wait_retired(deadline()), Some(Retirement::Paused));
    drop(stream);
    assert_eq!(joined(&mut owner).end, Ok(()));
}
