//! Isolated synthetic SDK/planes, real common owners and structural codec worker.
//! Uses the actual process gates; tests serialize and release every own worker.
use crate::ios_screen::frames::{
    self, Chroma, Frames, Key, Meta, Orientation, Plan, Tag, Time,
    pixels::{Info, Pixel},
};
use crate::ios_screen::original::{owner::Owner as Original, scope::Scope, worker::Consumer};
use crate::ios_screen::room::{self, Lease};
use crate::ios_screen::{self, Backend, Callbacks, Error, Permit, Phase, Result};
pub(in crate::ios_screen) use crate::video_encoder::macos::ios_screen::fixture::Gate;
use crate::video_encoder::{Settings, macos::ios_screen::fixture::Factory};
use localtake_native_core::{Lifecycle, live::Screen};
use std::{
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

pub(in crate::ios_screen) static SERIAL: Mutex<()> = Mutex::new(());
pub(in crate::ios_screen) const PLAN: Plan = Plan {
    width: 16,
    height: 32,
};
pub(in crate::ios_screen) fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 10,
        rate_den: 1,
        bitrate: 750_000,
    }
}
pub(in crate::ios_screen) fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "process gate fixture deadline");
        thread::sleep(Duration::from_millis(1));
    }
}
pub(in crate::ios_screen) fn free() {
    assert!(!super::media().load(Ordering::Acquire));
    assert!(!super::sdk().load(Ordering::Acquire));
}
pub(in crate::ios_screen) fn room() -> Lease {
    let screen = Screen::default();
    screen.set_enabled(true);
    Lease::new(
        screen,
        Instant::now() - Duration::from_secs(1),
        Lifecycle::default(),
    )
}
#[derive(Default)]
pub(in crate::ios_screen) struct Control {
    callbacks: Mutex<Option<Callbacks>>,
    stop: Mutex<Option<Callbacks>>,
    pool: Mutex<Option<Arc<frames::Pool>>>,
    main: Mutex<Option<ThreadId>>,
    pub factories: AtomicUsize,
    pub opens: AtomicUsize,
    pub drops: AtomicUsize,
    pub pending_start: AtomicBool,
    pub preflight_error: AtomicBool,
}
pub(in crate::ios_screen) struct Fake(pub Arc<Control>);
impl Backend for Fake {
    fn start(&mut self, callbacks: Callbacks) -> Result<()> {
        self.0.opens.fetch_add(1, Ordering::AcqRel);
        *self.0.main.lock().unwrap() = Some(thread::current().id());
        if self.0.preflight_error.load(Ordering::Acquire) {
            return Err(Error::Unavailable);
        }
        *self.0.callbacks.lock().unwrap() = Some(callbacks.clone());
        if !self.0.pending_start.load(Ordering::Acquire) {
            callbacks.started(Ok(()));
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, callbacks: Callbacks) {
        assert_eq!(*self.0.main.lock().unwrap(), Some(thread::current().id()));
        *self.0.stop.lock().unwrap() = Some(callbacks);
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        if self.0.opens.load(Ordering::Acquire) > 0 {
            assert_eq!(*self.0.main.lock().unwrap(), Some(thread::current().id()));
        }
        self.0.drops.fetch_add(1, Ordering::AcqRel);
    }
}
pub(in crate::ios_screen) struct Capture(ios_screen::Owner<Fake>);
impl room::Capture for Capture {
    fn request_close(&self) {
        self.0.shared.close(None);
    }
    fn phase(&mut self) -> Phase {
        self.0.poll()
    }
}
impl Control {
    pub fn cb(&self) -> Callbacks {
        self.callbacks.lock().unwrap().as_ref().unwrap().clone()
    }
    pub fn stop_pending(&self) -> bool {
        self.stop.lock().unwrap().is_some()
    }
    pub fn stop_ack(&self) {
        self.stop.lock().unwrap().as_ref().unwrap().stopped(Ok(()));
    }
    pub fn backend(self: &Arc<Self>, permit: &Permit) -> Result<Fake> {
        super::check_media(permit)?;
        self.factories.fetch_add(1, Ordering::AcqRel);
        Ok(Fake(self.clone()))
    }
    pub fn live(self: &Arc<Self>, room: &Lease, factory: Factory) -> Result<room::Owner<Capture>> {
        let control = self.clone();
        room::Owner::start_in_process(
            room,
            PLAN,
            settings(),
            move |consent, plan, fps, permit| {
                let backend = control.backend(permit)?;
                let capture =
                    ios_screen::Owner::start(consent, super::sdk(), backend, Arc::new(|| {}))?;
                let pool = frames::Pool::live(plan, fps)?;
                *control.pool.lock().unwrap() = Some(pool.clone());
                let frames = Frames::bind(pool, capture.shared.clone());
                Ok((Capture(capture), frames))
            },
            factory,
        )
    }
    pub fn original(self: &Arc<Self>, scope: &Scope, probe: Arc<Probe>) -> Result<Original<Fake>> {
        let control = self.clone();
        Original::start_bound_in_process(
            scope,
            PLAN,
            move |permit| control.backend(permit),
            Arc::new(|| {}),
            move || {
                probe.created.fetch_add(1, Ordering::AcqRel);
                probe.calls.lock().unwrap().push(thread::current().id());
                Ok(Synthetic {
                    probe,
                    _local: Rc::new(()),
                })
            },
        )
    }
    pub fn frame(&self, original: bool) -> bool {
        let callback = self.cb();
        callback.borrowed(0, false, |video| {
            let read = || Ok((meta(), Pixels(vec![64; PLAN.width * PLAN.height * 3 / 2])));
            if original {
                video.copy_original(read)
            } else {
                video
                    .copy_live(self.pool.lock().unwrap().as_ref().unwrap(), read)
                    .map(|_| ())
            }
        })
    }
}
fn meta() -> Meta {
    Meta {
        pts: Time {
            value: 8_000_000_000_000,
            scale: 1_000_000,
            flags: 1,
            epoch: 0,
        },
        duration: Time::default(),
        received: Instant::now(),
        orientation: Orientation::Exif(1),
    }
}
struct Pixels(Vec<u8>);
// SAFETY: Fixed owned packed NV12 planes live unchanged through read-only unlock.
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
    unsafe fn plane(&self, index: usize) -> *const u8 {
        unsafe {
            self.0.as_ptr().add(if index == 0 {
                0
            } else {
                PLAN.width * PLAN.height
            })
        }
    }
    fn tag(&self, _: Key) -> Tag {
        Tag::Bt709
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
#[derive(Default)]
pub(in crate::ios_screen) struct Probe {
    pub created: AtomicUsize,
    pub frames: AtomicUsize,
    pub drops: AtomicUsize,
    pub hold: AtomicBool,
    pub gate: Gate,
    pub calls: Mutex<Vec<ThreadId>>,
}
impl Probe {
    pub fn joined(&self, frames: usize) {
        assert_eq!(self.created.load(Ordering::Acquire), 1);
        assert_eq!(self.frames.load(Ordering::Acquire), frames);
        assert_eq!(self.drops.load(Ordering::Acquire), 1);
        let calls = self.calls.lock().unwrap();
        assert!(!calls.is_empty());
        assert_ne!(calls[0], thread::current().id());
        assert!(calls.iter().all(|id| *id == calls[0]));
    }
}
struct Synthetic {
    probe: Arc<Probe>,
    _local: Rc<()>,
}
impl Consumer for Synthetic {
    fn frame(&mut self, frame: &frames::ordered::Frame) -> Result<()> {
        assert_eq!(frame.bytes(), &[64; 768]);
        assert_eq!(frame.sequence(), 1);
        self.probe
            .calls
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.probe.frames.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        input
    }
}
impl Drop for Synthetic {
    fn drop(&mut self) {
        if self.probe.hold.load(Ordering::Acquire) {
            // Use a local condition variable instead of retaining SDK media.
            let mut state = self.probe.gate.0.lock().unwrap();
            state.0 = true;
            self.probe.gate.1.notify_all();
            let (state, _) = self
                .probe
                .gate
                .1
                .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
                .unwrap();
            assert!(state.1, "held process consumer destructor deadline");
        }
        self.probe
            .calls
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.probe.drops.fetch_add(1, Ordering::AcqRel);
    }
}
pub(in crate::ios_screen) fn finish_live(owner: &mut room::Owner<Capture>, control: &Control) {
    owner.request_close();
    wait(|| {
        owner.poll();
        control.stop_pending()
    });
    control.stop_ack();
    wait(|| owner.poll() == Phase::Ended(Ok(())));
    assert_eq!(control.drops.load(Ordering::Acquire), 1);
}
