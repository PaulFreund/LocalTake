//! Synthetic Android image/fence edge; real Reader, SDK Owner and live pipeline.
use crate::android_screen_frame::{
    self as capture,
    clock::{Clock, Reading},
    owner::{Device, Owner},
};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicUsize, Ordering},
    },
    thread::ThreadId,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(crate) struct Probe {
    pub(crate) claims: Arc<AtomicUsize>,
    pub(crate) starts: Arc<AtomicUsize>,
    pub(crate) pauses: Arc<AtomicUsize>,
    pub(crate) drops: Arc<AtomicUsize>,
    color: Arc<AtomicU8>,
}
impl Probe {
    pub(crate) fn color(&self, value: u8) {
        self.color.store(value, Ordering::Release);
    }
    pub(crate) fn owner(&self) -> Owner {
        let probe = self.clone();
        let owner = Owner::spawn(move || {
            let anchor = Instant::now();
            probe.claims.fetch_add(1, Ordering::AcqRel);
            Ok(Generated {
                probe,
                thread: std::thread::current().id(),
                _local: Rc::new(()),
                reader: capture::Reader::new((64, 64))?,
                clock: Clock::new(Reading {
                    before: anchor,
                    monotonic_ns: MONO,
                    after: anchor + Duration::from_nanos(20),
                })?,
                anchor,
                sequence: 0,
            })
        })
        .unwrap();
        assert_eq!(
            owner
                .wait_prepared(Instant::now() + Duration::from_secs(5))
                .unwrap(),
            Some((64, 64))
        );
        owner
    }
}
const MONO: i64 = 11_000_000_000_000_001;
struct Generated {
    probe: Probe,
    thread: ThreadId,
    _local: Rc<()>,
    reader: capture::Reader,
    clock: Clock,
    anchor: Instant,
    sequence: i64,
}
impl Device for Generated {
    fn size(&self) -> (u32, u32) {
        (64, 64)
    }
    fn check(&mut self) -> capture::Result<()> {
        assert_eq!(self.thread, std::thread::current().id());
        Ok(())
    }
    fn start(&mut self) -> capture::Result<()> {
        Err(capture::Error::Native)
    }
    fn start_qualified(&mut self) -> capture::Result<()> {
        self.check()?;
        self.probe.starts.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn pause(&mut self) -> capture::Result<()> {
        self.check()?;
        self.probe.pauses.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn next(&mut self, _: u32) -> capture::Result<Option<capture::Frame>> {
        Err(capture::Error::Native)
    }
    fn next_qualified(&mut self, timeout: u32) -> capture::Result<Option<capture::Frame>> {
        self.check()?;
        assert_eq!(timeout, 50);
        std::thread::sleep(Duration::from_millis(50));
        self.sequence += 1;
        // Keep opaque source PTS distinct from verified render completion.
        let pts = 9_007_199_254_740_993 + self.sequence;
        let color = match self.probe.color.load(Ordering::Acquire) {
            0 => [0, 0, 255, 255],
            1 => [0, 255, 0, 255],
            _ => [255, 0, 0, 255],
        };
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.copy_from_slice(&color);
        }
        let mut image = self.reader.read(
            capture::Metadata {
                api: 34,
                format: capture::RGBA_8888,
                data_space: capture::DATASPACE_SRGB,
                timestamp_ns: pts,
                storage: (64, 64),
                crop: (0, 0, 64, 64),
                row: 256,
                pixel: 4,
            },
            &rgba,
        )?;
        let now = Instant::now();
        let ns = i64::try_from(now.duration_since(self.anchor).as_nanos()).unwrap();
        image.ready = Some(self.clock.project(
            pts,
            MONO + ns,
            Reading {
                before: now,
                monotonic_ns: MONO + ns + 10,
                after: now + Duration::from_nanos(20),
            },
        )?);
        Ok(Some(image))
    }
}
impl Drop for Generated {
    fn drop(&mut self) {
        assert_eq!(self.thread, std::thread::current().id());
        self.probe.drops.fetch_add(1, Ordering::AcqRel);
    }
}
