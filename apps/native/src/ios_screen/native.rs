//! Main-only ReplayKit owner. SDK blocks capture Rust state and a synchronous
//! borrowed-video consumer, never a Send recorder or a retained media sample.
use super::*;
use block2::{Block, RcBlock};
use objc2::{
    Encoding, MainThreadMarker, RefEncode, extern_class, extern_methods,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, Bool, Sel},
};
use objc2_foundation::NSObject;
use std::{
    cell::RefCell,
    marker::PhantomData,
    ptr::NonNull,
    rc::Rc,
    time::{Duration, Instant},
};
pub(super) mod media;

#[repr(C)]
struct Sample {
    _private: [u8; 0],
}
unsafe impl RefEncode for Sample {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}
/// Valid only inside the synchronous admitted video callback. No native media
/// retain or Send owner escapes. Raw PTS still has no qualified room-clock map.
struct Borrowed<'sample> {
    sample: NonNull<Sample>,
    video: borrowed::Video<'sample>,
    received: Instant,
    _lifetime: PhantomData<&'sample Sample>,
    _callback_only: PhantomData<Rc<()>>,
}
type Video = Arc<dyn for<'sample> Fn(Borrowed<'sample>) -> Result<()> + Send + Sync>;
type Completion = dyn Fn(*mut AnyObject);
type Samples = dyn Fn(*mut Sample, isize, *mut AnyObject);
extern_class!(
    #[unsafe(super(NSObject))]
    struct RPScreenRecorder;
);
impl RPScreenRecorder {
    extern_methods!(
        #[unsafe(method(sharedRecorder))]
        #[unsafe(method_family=none)]
        unsafe fn shared() -> Retained<Self>;
        #[unsafe(method(isAvailable))]
        #[unsafe(method_family=none)]
        unsafe fn available(&self) -> Bool;
        #[unsafe(method(isRecording))]
        #[unsafe(method_family=none)]
        unsafe fn recording(&self) -> Bool;
        #[unsafe(method(isMicrophoneEnabled))]
        #[unsafe(method_family=none)]
        unsafe fn microphone(&self) -> Bool;
        #[unsafe(method(setMicrophoneEnabled:))]
        #[unsafe(method_family=none)]
        unsafe fn set_microphone(&self, value: Bool);
        #[unsafe(method(isCameraEnabled))]
        #[unsafe(method_family=none)]
        unsafe fn camera(&self) -> Bool;
        #[unsafe(method(setCameraEnabled:))]
        #[unsafe(method_family=none)]
        unsafe fn set_camera(&self, value: Bool);
        #[unsafe(method(delegate))]
        #[unsafe(method_family=none)]
        unsafe fn delegate(&self) -> *mut AnyObject;
        #[unsafe(method(startCaptureWithHandler:completionHandler:))]
        #[unsafe(method_family=none)]
        unsafe fn start(&self, samples: &Block<Samples>, completion: &Block<Completion>);
        #[unsafe(method(stopCaptureWithHandler:))]
        #[unsafe(method_family=none)]
        unsafe fn stop(&self, completion: &Block<Completion>);
    );
}
#[link(name = "ReplayKit", kind = "framework")]
unsafe extern "C" {}

struct Native {
    recorder: Retained<RPScreenRecorder>,
    video: Video,
    samples: Option<RcBlock<Samples>>,
    start: Option<RcBlock<Completion>>,
    stop: Option<RcBlock<Completion>>,
    _main: PhantomData<Rc<()>>,
}
impl Native {
    fn new(video: Video, permit: &Permit) -> Result<Self> {
        process::check_media(permit)?;
        MainThreadMarker::new().ok_or(Error::Thread)?;
        let class = AnyClass::get(c"RPScreenRecorder").ok_or(Error::Unavailable)?;
        for name in [
            c"isAvailable".as_ref(),
            c"isRecording",
            c"isMicrophoneEnabled",
            c"setMicrophoneEnabled:",
            c"isCameraEnabled",
            c"setCameraEnabled:",
            c"delegate",
            c"startCaptureWithHandler:completionHandler:",
            c"stopCaptureWithHandler:",
        ] {
            let present: Bool =
                unsafe { objc2::msg_send![class, instancesRespondToSelector: Sel::register(name)] };
            if !present.as_bool() {
                return Err(Error::Unavailable);
            }
        }
        let present: Bool = unsafe {
            objc2::msg_send![class, respondsToSelector: Sel::register(c"sharedRecorder")]
        };
        if !present.as_bool() {
            return Err(Error::Unavailable);
        }
        Ok(Self {
            recorder: unsafe { RPScreenRecorder::shared() },
            video,
            samples: None,
            start: None,
            stop: None,
            _main: PhantomData,
        })
    }
}
impl Backend for Native {
    fn start(&mut self, callbacks: Callbacks) -> Result<()> {
        MainThreadMarker::new().ok_or(Error::Thread)?;
        // No changes to an already-used recorder or another delegate's owner.
        unsafe {
            if self.recorder.recording().as_bool() || !self.recorder.delegate().is_null() {
                return Err(Error::Busy);
            }
            if !self.recorder.available().as_bool() {
                return Err(Error::Unavailable);
            }
            self.recorder.set_microphone(false.into());
            self.recorder.set_camera(false.into());
            if self.recorder.microphone().as_bool() || self.recorder.camera().as_bool() {
                return Err(Error::State);
            }
        }
        callbacks.0.consent.check()?;
        let sample_state = callbacks.clone();
        let video = self.video.clone();
        self.samples = Some(RcBlock::new(
            move |sample: *mut Sample, kind, error: *mut AnyObject| {
                // The Rust gate runs before touching the SDK sample pointer. Audio
                // samples, including app audio that ReplayKit may still deliver,
                // are discarded without inspecting or retaining their buffers.
                sample_state.replaykit_sample(kind, !error.is_null(), |scope| {
                    autoreleasepool(|_| {
                        let sample = NonNull::new(sample).ok_or(Error::Sample)?;
                        video(Borrowed {
                            sample,
                            video: scope,
                            received: Instant::now(),
                            _lifetime: PhantomData,
                            _callback_only: PhantomData,
                        })
                    })
                });
            },
        ));
        self.start = Some(RcBlock::new(move |error: *mut AnyObject| {
            callbacks.started(if error.is_null() {
                Ok(())
            } else {
                Err(Error::Platform)
            });
        }));
        unsafe {
            self.recorder.start(
                &**self.samples.as_ref().unwrap(),
                &**self.start.as_ref().unwrap(),
            );
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        MainThreadMarker::new().ok_or(Error::Thread)?;
        unsafe {
            if self.recorder.recording().as_bool()
                && !self.recorder.microphone().as_bool()
                && !self.recorder.camera().as_bool()
                && self.recorder.delegate().is_null()
            {
                Ok(())
            } else {
                Err(Error::Interrupted)
            }
        }
    }
    fn stop(&mut self, callbacks: Callbacks) {
        if MainThreadMarker::new().is_none() {
            callbacks.stopped(Err(Error::Thread));
            return;
        }
        self.stop = Some(RcBlock::new(move |error: *mut AnyObject| {
            callbacks.stopped(if error.is_null() {
                Ok(())
            } else {
                Err(Error::Platform)
            });
        }));
        unsafe { self.recorder.stop(&**self.stop.as_ref().unwrap()) };
    }
}

struct Entry {
    id: u64,
    owner: Rc<RefCell<Owner<Native>>>,
    timer: slint::Timer,
}
#[derive(Default)]
struct Registry {
    next: u64,
    entry: Option<Entry>,
}
thread_local! { static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default()); }
fn drive(id: u64) {
    let owner = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entry
            .as_ref()
            .filter(|entry| entry.id == id)
            .map(|entry| entry.owner.clone())
    });
    let Some(owner) = owner else {
        return;
    };
    let phase = autoreleasepool(|_| owner.borrow_mut().poll());
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        if !registry.entry.as_ref().is_some_and(|entry| entry.id == id) {
            return;
        }
        match phase {
            Phase::Ended(_) => {
                registry.entry.take();
            }
            Phase::Retained(_) => registry.entry.as_ref().unwrap().timer.stop(),
            _ => {}
        }
    });
}
/// A main-thread handle. The registry owns retirement even after this handle
/// is dropped. No pending SDK completion or timeout is turned into a join.
pub(crate) struct Capture {
    shared: Arc<Shared>,
    frames: Option<Arc<frames::Pool>>,
    _main: PhantomData<Rc<()>>,
}
impl Capture {
    /// Private route for one confirmed native extent. ReplayKit cannot be told
    /// to produce that extent; a different/changed extent fails closed.
    pub(super) fn start_frames(
        consent: Consent,
        plan: frames::Plan,
        permit: &Permit,
    ) -> Result<(Self, frames::Frames)> {
        process::check_media(permit)?;
        Self::start_pool(consent, frames::Pool::new(plan)?, permit)
    }
    /// Live-only loss policy; skip callbacks before locking/copying native pixels.
    /// Never reuse this lossy route as an original recording source.
    pub(super) fn start_live_frames(
        consent: Consent,
        plan: frames::Plan,
        fps: u32,
        permit: &Permit,
    ) -> Result<(Self, frames::Frames)> {
        process::check_media(permit)?;
        Self::start_pool(consent, frames::Pool::live(plan, fps)?, permit)
    }
    fn start_pool(
        consent: Consent,
        pool: Arc<frames::Pool>,
        permit: &Permit,
    ) -> Result<(Self, frames::Frames)> {
        MainThreadMarker::new().ok_or(Error::Thread)?;
        consent.check()?;
        let copy = pool.clone();
        let video: Video = Arc::new(move |sample| media::copy(&sample, &copy).map(|_| ()));
        let mut capture = Self::start(consent, video, permit)?;
        let reader = frames::Frames::bind(pool.clone(), capture.shared.clone());
        capture.frames = Some(pool);
        Ok((capture, reader))
    }
    fn start(consent: Consent, video: Video, permit: &Permit) -> Result<Self> {
        process::check_media(permit)?;
        MainThreadMarker::new().ok_or(Error::Thread)?;
        consent.check()?;
        let id = REGISTRY.with(|registry| {
            let mut registry = registry.borrow_mut();
            if registry.entry.is_some() {
                return Err(Error::Busy);
            }
            registry.next = registry.next.checked_add(1).ok_or(Error::State)?;
            Ok(registry.next)
        })?;
        let queued = Arc::new(AtomicBool::new(false));
        let wake: Wake = Arc::new(move || {
            if queued.swap(true, Ordering::AcqRel) {
                return;
            }
            let queued = queued.clone();
            dispatch2::DispatchQueue::main().exec_async(move || {
                queued.store(false, Ordering::Release);
                drive(id);
            });
        });
        let owner = Owner::start(consent, process::sdk(), Native::new(video, permit)?, wake)?;
        let shared = owner.shared.clone();
        let entry = Entry {
            id,
            owner: Rc::new(RefCell::new(owner)),
            timer: slint::Timer::default(),
        };
        // Active capture/start/retirement only, not an idle application timer.
        // Catches a lifecycle change even while ReplayKit delivers no samples.
        entry.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || drive(id),
        );
        REGISTRY.with(|registry| registry.borrow_mut().entry = Some(entry));
        (shared.wake)();
        Ok(Self {
            shared,
            frames: None,
            _main: PhantomData,
        })
    }
    pub(crate) fn close(&self) {
        if let Some(frames) = &self.frames {
            frames.close();
        }
        self.shared.close(None);
    }
    pub(crate) fn phase(&self) -> Phase {
        self.shared.check();
        self.shared.lock().phase()
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.close();
    }
}
