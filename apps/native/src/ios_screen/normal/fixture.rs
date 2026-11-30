//! Synthetic SDK callbacks through the real common capture owner and real
//! bounded pixel pool. Structural Apple codec only; no OS capture or codec.
use super::*;
use crate::ios_screen::{
    self, Backend, Callbacks, Consent,
    frames::{
        self, Chroma, Frames, Key, Meta, Orientation, Tag, Time,
        pixels::{Info, Pixel},
    },
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
pub(super) const PLAN: Plan = Plan {
    width: 16,
    height: 32,
};
pub(super) fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 10,
        rate_den: 1,
        bitrate: 750_000,
    }
}
#[derive(Default)]
pub(super) struct Control {
    callbacks: Mutex<Option<Callbacks>>,
    stop: Mutex<Option<Callbacks>>,
    pool: Mutex<Option<Arc<frames::Pool>>>,
    pub auto_start: AtomicBool,
    pub drops: AtomicUsize,
    pub opens: AtomicUsize,
}
struct BackendOwner(Arc<Control>);
impl Backend for BackendOwner {
    fn start(&mut self, c: Callbacks) -> Result<()> {
        *self.0.callbacks.lock().unwrap() = Some(c.clone());
        if self.0.auto_start.load(Ordering::SeqCst) {
            c.started(Ok(()));
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, c: Callbacks) {
        *self.0.stop.lock().unwrap() = Some(c);
    }
}
impl Drop for BackendOwner {
    fn drop(&mut self) {
        self.0.drops.fetch_add(1, Ordering::SeqCst);
    }
}
pub(super) struct FakeCapture(ios_screen::Owner<BackendOwner>);
impl Capture for FakeCapture {
    fn request_close(&self) {
        self.0.shared.close(None);
    }
    fn phase(&mut self) -> Phase {
        self.0.poll()
    }
}
impl Control {
    pub fn open(
        self: &Arc<Self>,
        consent: Consent,
        plan: Plan,
        fps: u32,
    ) -> Result<(FakeCapture, Frames)> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let capture = ios_screen::Owner::start(
            consent,
            Arc::new(AtomicBool::new(false)),
            BackendOwner(self.clone()),
            Arc::new(|| {}),
        )?;
        let pool = frames::Pool::live(plan, fps)?;
        *self.pool.lock().unwrap() = Some(pool.clone());
        let frames = Frames::bind(pool, capture.shared.clone());
        Ok((FakeCapture(capture), frames))
    }
    pub fn start_ack(&self) {
        self.callbacks
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .started(Ok(()));
    }
    pub fn stop_pending(&self) -> bool {
        self.stop.lock().unwrap().is_some()
    }
    pub fn stop_ack(&self) {
        self.stop.lock().unwrap().as_ref().unwrap().stopped(Ok(()));
    }
    pub fn frame(&self) -> bool {
        let callback = self.callbacks.lock().unwrap().clone().unwrap();
        let pool = self.pool.lock().unwrap().clone().unwrap();
        let mut copied = false;
        let accepted = callback.sample(0, false, || {
            copied = pool.submit(
                Meta {
                    pts: Time {
                        value: 8_000_000_000_000,
                        scale: 1_000_000,
                        flags: 1,
                        epoch: 0,
                    },
                    duration: Time::default(),
                    received: std::time::Instant::now(),
                    orientation: Orientation::Exif(1),
                },
                &Pixels(vec![128; PLAN.width * PLAN.height * 3 / 2]),
                || callback.0.active(),
            )?;
            Ok(())
        });
        accepted && copied
    }
}
struct Pixels(Vec<u8>);
// SAFETY: immutable owned packed NV12; both exact extents live through unlock.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        Info {
            format: frames::VIDEO,
            width: PLAN.width,
            height: PLAN.height,
            planes: 2,
            y_width: PLAN.width,
            y_height: PLAN.height,
            uv_width: PLAN.width / 2,
            uv_height: PLAN.height / 2,
            y_stride: PLAN.width,
            uv_stride: PLAN.width,
            bytes: self.0.len(),
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, i: usize) -> *const u8 {
        if i == 0 {
            self.0.as_ptr()
        } else {
            unsafe { self.0.as_ptr().add(PLAN.width * PLAN.height) }
        }
    }
    fn tag(&self, _: Key) -> Tag {
        Tag::Bt709
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
