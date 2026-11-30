//! All SDK owners stay on main. Stable delegate only owns Rust state/copies.
use super::ffi::*;
use super::{
    Action, Color, Error, Frame, Meta, Plan, Progress, Result, Shared, Time, frame, native_clock,
};
use crate::macos_screen::Selection;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Sel},
};
use objc2_core_foundation::{CFNumber, CFString, CFType};
use objc2_foundation::{NSObject, NSObjectProtocol};
use std::{
    cell::RefCell,
    ffi::CStr,
    marker::PhantomData,
    mem::ManuallyDrop,
    ptr,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Instant,
};
type Completion = dyn Fn(*mut AnyObject);
fn block(f: impl Fn(*mut AnyObject) + Send + Sync + 'static) -> RcBlock<Completion> {
    RcBlock::new(f)
}
fn responds(object: &AnyObject, name: &CStr) -> bool {
    let b: Bool = unsafe { msg_send![object,respondsToSelector:Sel::register(name)] };
    b.as_bool()
}
fn configure_opaque_output(configuration: &SCStreamConfiguration) -> Result<()> {
    for selector in [
        c"setBackgroundColor:",
        c"backgroundColor",
        c"setShouldBeOpaque:",
        c"shouldBeOpaque",
    ] {
        if !responds(configuration, selector) {
            return Err(Error::Unavailable);
        }
    }
    // SCK defaults to a clear output background. Aspect-fit padding and window
    // corners can therefore contain alpha even when the window itself is opaque.
    // The SDK backs translucent window areas with white; unused output is black.
    // This borrowed constant outlives the configuration's assign-only property.
    let black = unsafe { CGColorGetConstantColor(kCGColorBlack) };
    if black.is_null() || unsafe { CGColorGetAlpha(black) } != 1. {
        return Err(Error::Platform);
    }
    unsafe {
        let _: () = msg_send![configuration, setBackgroundColor: black];
        let _: () = msg_send![configuration, setShouldBeOpaque: Bool::YES];
        let background: *const ColorObject = msg_send![configuration, backgroundColor];
        let opaque: Bool = msg_send![configuration, shouldBeOpaque];
        if background != black || !opaque.as_bool() {
            return Err(Error::Changed);
        }
    }
    Ok(())
}
fn class(name: &CStr, selectors: &[&CStr]) -> Result<&'static AnyClass> {
    let class = AnyClass::get(name).ok_or(Error::Unavailable)?;
    for name in selectors {
        let b: Bool = unsafe { msg_send![class,instancesRespondToSelector:Sel::register(name)] };
        if !b.as_bool() {
            return Err(Error::Unavailable);
        }
    }
    Ok(class)
}
#[derive(Clone, Copy)]
struct Symbols {
    status: usize,
    display: usize,
}
impl Symbols {
    fn new() -> Result<Self> {
        let library = super::super::native::framework()?;
        let key = |name: &CStr| -> Result<usize> {
            let symbol = unsafe { dlsym(library as *mut _, name.as_ptr()) };
            if symbol.is_null() {
                return Err(Error::Unavailable);
            }
            let value = unsafe { *symbol.cast::<*const CFString>() };
            if value.is_null() {
                return Err(Error::Unavailable);
            }
            let text = unsafe { &*value };
            if !(1..=128).contains(&text.length()) {
                return Err(Error::Unavailable);
            }
            Ok(value as usize)
        };
        Ok(Self {
            status: key(c"SCStreamFrameInfoStatus")?,
            display: key(c"SCStreamFrameInfoDisplayTime")?,
        })
    }
}
struct Ivars {
    shared: Arc<Shared>,
    plan: Plan,
    symbols: Symbols,
    clock: native_clock::Slot,
}
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LocalTakeScreenStreamDelegate"]
    #[ivars=Ivars]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    // Register each callback under its SDK protocol so objc2 validates it there.
    unsafe impl SCStreamOutput for Delegate {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn sample(&self, stream: &AnyObject, sample: *mut Sample, kind: isize) {
            let v = self.ivars();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                autoreleasepool(|_| {
                    let Some(flight) = v.shared.enter(ptr::from_ref(stream) as usize, kind) else {
                        return Ok(());
                    };
                    if sample.is_null() {
                        return Err(Error::Format);
                    }
                    let sample = sample.cast();
                    let (status, display_time) = unsafe { attachments(sample, v.symbols) }?;
                    if !flight.frame_status(status) {
                        return Ok(());
                    }
                    if unsafe { CMSampleBufferDataIsReady(sample) } == 0
                        || unsafe { CMSampleBufferGetNumSamples(sample) } != 1
                    {
                        return Err(Error::Format);
                    }
                    let meta = Meta {
                        pts: unsafe { CMSampleBufferGetPresentationTimeStamp(sample) },
                        duration: unsafe { CMSampleBufferGetDuration(sample) },
                        display_time,
                        color: Color::Unknown,
                    };
                    let Some(clock) = native_clock::read(&v.clock)? else {
                        v.shared
                            .pool
                            .skip_for(super::loss::Reason::ClockUnavailable);
                        return Ok(());
                    };
                    let timing = clock.project(stream, meta.pts)?;
                    // Read exact pixel color before publishing. No mutable sample or SDK
                    // handle leaves the callback; copied bytes and raw times stay together.
                    let mut color = Color::Unknown;
                    let pixel = unsafe { CMSampleBufferGetImageBuffer(sample) };
                    if !pixel.is_null() {
                        color = unsafe { pixel_color(pixel) };
                    }
                    v.shared
                        .pool
                        .fill_timed(Meta { color, ..meta }, timing, |out| unsafe {
                            copy_pixel(pixel, v.plan, out)
                        })?;
                    Ok(())
                })
            }));
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => v.shared.fail(e),
                Err(_) => v.shared.fail(Error::State),
            }
            if let Some(error) = v.shared.pool.loss() {
                v.shared.fail(error);
            }
            notify(v.shared.clone());
        }
    }
    unsafe impl SCStreamDelegate for Delegate {
        #[unsafe(method(stream:didStopWithError:))]
        fn failed(&self, stream: &AnyObject, _error: &AnyObject) {
            let shared = &self.ivars().shared;
            {
                let mut life = shared.lock();
                if life.stream != ptr::from_ref(stream) as usize {
                    return;
                }
                life.fail(Error::Platform);
            }
            shared.pool.accept(false);
            notify(shared.clone());
        }
    }
);
#[cfg(test)]
mod protocol_tests {
    use super::*;
    use objc2::ClassType;

    #[test]
    fn stream_configuration_round_trips_opaque_sdr_output() {
        crate::macos_screen::protocol_test_sdk::load();
        super::super::super::native::framework().expect("load the real ScreenCaptureKit runtime");
        let class = AnyClass::get(c"SCStreamConfiguration").expect("SDK stream configuration");
        let configuration: Retained<SCStreamConfiguration> = unsafe { msg_send![class, new] };
        // No picker or media source: exercise the actual SDK's BOOL/CGColor ABI
        // and the production output configuration/readback against its defaults.
        let default_opaque: Bool = unsafe { msg_send![&configuration, shouldBeOpaque] };
        assert!(!default_opaque.as_bool());
        configure_opaque_output(&configuration).expect("explicit opaque SDR output");
    }

    #[test]
    fn stream_configuration_round_trips_sdk_frame_interval() {
        crate::macos_screen::protocol_test_sdk::load();
        super::super::super::native::framework().expect("load the real ScreenCaptureKit runtime");
        let class = AnyClass::get(c"SCStreamConfiguration").expect("SDK stream configuration");
        let configuration: Retained<SCStreamConfiguration> = unsafe { msg_send![class, new] };
        // Exercise objc2's runtime ABI checks against the real SDK getter and
        // setter. Configuration alone opens no picker, stream or input device.
        for fps in [5, 15, 30] {
            let period = Plan {
                width: 1280,
                height: 720,
                fps,
                cursor: false,
            }
            .period();
            unsafe {
                let _: () = msg_send![&configuration, setMinimumFrameInterval: period];
                let actual: Time = msg_send![&configuration, minimumFrameInterval];
                assert_eq!(actual, period);
            }
        }
    }

    #[test]
    fn stream_delegate_registers_system_output_and_stop_callbacks() {
        crate::macos_screen::protocol_test_sdk::load();
        super::super::super::native::framework().expect("load the real ScreenCaptureKit runtime");
        assert!(AnyProtocol::get(c"SCStreamOutput").is_some());
        assert!(AnyProtocol::get(c"SCStreamDelegate").is_some());
        // Exercise real protocol registration without opening a stream.
        let class = Delegate::class();
        for selector in [
            c"stream:didOutputSampleBuffer:ofType:",
            c"stream:didStopWithError:",
        ] {
            assert!(class.instance_method(Sel::register(selector)).is_some());
        }
    }
}
impl Delegate {
    fn new(
        shared: Arc<Shared>,
        plan: Plan,
        symbols: Symbols,
        clock: native_clock::Slot,
    ) -> Retained<Self> {
        let object = Self::alloc().set_ivars(Ivars {
            shared,
            plan,
            symbols,
            clock,
        });
        unsafe { msg_send![super(object), init] }
    }
}
thread_local! {static GUARDS:RefCell<Vec<ManuallyDrop<Retained<Delegate>>>>=const{RefCell::new(Vec::new())};}
struct Owner {
    stream: Retained<SCStream>,
    configuration: Retained<SCStreamConfiguration>,
    delegate: Retained<Delegate>,
    queue: DispatchRetained<DispatchQueue>,
    start_block: Option<RcBlock<Completion>>,
    stop_block: Option<RcBlock<Completion>>,
    shared: Arc<Shared>,
    clock: native_clock::Slot,
    origin: Instant,
    // Last: stream, delegate, configuration and queue retire before the active
    // picker/filter/process lease. Unknown completion keeps this entire owner.
    selection: Selection,
    _retired: super::Retired,
}
impl Owner {
    fn advance(&mut self) -> Progress {
        // The caller drives progress on main. Start completion leaves admission
        // closed until the actual stream clock was retained and type-checked.
        let needs_clock = self.shared.lock().needs_clock();
        if needs_clock {
            match native_clock::Clock::new(&self.stream, self.origin) {
                Ok(clock) => match self.clock.lock() {
                    Ok(mut slot) => {
                        *slot = Some(clock);
                        self.shared.bind_clock();
                    }
                    Err(_) => self.shared.fail(Error::State),
                },
                Err(error) => self.shared.fail(error),
            }
        }
        let running = self.shared.lock().running();
        if running {
            match native_clock::read(&self.clock) {
                Ok(Some(clock)) => {
                    if let Err(error) = clock.check(&self.stream) {
                        self.shared.fail(error);
                    }
                }
                Ok(None) => {}
                Err(error) => self.shared.fail(error),
            }
        }
        loop {
            let action = self.shared.lock().next();
            match action {
                Action::Wait => return self.shared.lock().progress(),
                Action::Stop => {
                    let shared = self.shared.clone();
                    let completion = block(move |error| {
                        shared.lock().stopped(if error.is_null() {
                            Ok(())
                        } else {
                            Err(Error::Platform)
                        });
                        notify(shared.clone());
                    });
                    self.stop_block = Some(completion);
                    unsafe {
                        let _: () = msg_send![&self.stream,stopCaptureWithCompletionHandler:&**self.stop_block.as_ref().unwrap()];
                    }
                }
                Action::Remove => {
                    let ok: Bool = unsafe {
                        msg_send![&self.stream,removeStreamOutput:&*self.delegate,type:0isize,error:ptr::null_mut::<*mut AnyObject>()]
                    };
                    self.shared.lock().removed(if ok.as_bool() {
                        Ok(())
                    } else {
                        Err(Error::Platform)
                    });
                }
                Action::Fence => {
                    let shared = self.shared.clone();
                    self.queue.exec_async(move || {
                        shared.lock().drained = true;
                        notify(shared);
                    });
                }
                Action::Done => {
                    self.shared.pool.close();
                    self.clock.lock().unwrap_or_else(|e| e.into_inner()).take();
                    return self.shared.lock().progress();
                }
            }
        }
    }
}
pub(crate) struct Capture {
    owner: Option<Box<Owner>>,
    ended: Option<Result<()>>,
    drops: u64,
    _main: PhantomData<Rc<()>>,
}
impl Capture {
    pub(crate) fn prepare(
        selection: Selection,
        plan: Plan,
        origin: Instant,
        _main: MainThreadMarker,
    ) -> Result<Self> {
        if Instant::now() < origin {
            return Err(Error::Time);
        }
        autoreleasepool(|_| Self::prepare_main(selection, plan.validate()?, origin))
    }
    fn prepare_main(selection: Selection, plan: Plan, origin: Instant) -> Result<Self> {
        let stream_class = class(
            c"SCStream",
            &[
                c"initWithFilter:configuration:delegate:",
                c"addStreamOutput:type:sampleHandlerQueue:error:",
                c"removeStreamOutput:type:error:",
                c"startCaptureWithCompletionHandler:",
                c"stopCaptureWithCompletionHandler:",
                c"synchronizationClock",
            ],
        )?;
        let config_class = class(
            c"SCStreamConfiguration",
            &[
                c"setWidth:",
                c"width",
                c"setHeight:",
                c"height",
                c"setPixelFormat:",
                c"pixelFormat",
                c"setMinimumFrameInterval:",
                c"minimumFrameInterval",
                c"setQueueDepth:",
                c"queueDepth",
                c"setCapturesAudio:",
                c"capturesAudio",
                c"setShowsCursor:",
                c"showsCursor",
                c"setScalesToFit:",
                c"scalesToFit",
                c"setPreservesAspectRatio:",
                c"preservesAspectRatio",
                c"setColorSpaceName:",
            ],
        )?;
        if AnyProtocol::get(c"SCStreamOutput").is_none()
            || AnyProtocol::get(c"SCStreamDelegate").is_none()
        {
            return Err(Error::Unavailable);
        }
        let symbols = Symbols::new()?;
        let configuration: Retained<SCStreamConfiguration> =
            unsafe { msg_send![config_class, new] };
        unsafe {
            let _: () = msg_send![&configuration,setWidth:plan.width];
            let _: () = msg_send![&configuration,setHeight:plan.height];
            let _: () = msg_send![&configuration,setPixelFormat:frame::BGRA];
            let _: () = msg_send![&configuration,setMinimumFrameInterval:plan.period()];
            let _: () = msg_send![&configuration,setQueueDepth:3isize];
            let _: () = msg_send![&configuration,setCapturesAudio:Bool::NO];
            let _: () = msg_send![&configuration,setShowsCursor:Bool::new(plan.cursor)];
            let _: () = msg_send![&configuration,setScalesToFit:Bool::YES];
            let _: () = msg_send![&configuration,setPreservesAspectRatio:Bool::YES];
            // Global CoreGraphics constant remains valid for this unretained property.
            let _: () = msg_send![&configuration,setColorSpaceName:&*kCGColorSpaceSRGB];
        }
        configure_opaque_output(&configuration)?;
        let microphone = responds(&configuration, c"captureMicrophone");
        if microphone {
            if !responds(&configuration, c"setCaptureMicrophone:") {
                return Err(Error::Unavailable);
            }
            unsafe {
                let _: () = msg_send![&configuration,setCaptureMicrophone:Bool::NO];
                let value: Bool = msg_send![&configuration, captureMicrophone];
                if value.as_bool() {
                    return Err(Error::Changed);
                }
            }
        }
        unsafe {
            let width: usize = msg_send![&configuration, width];
            let height: usize = msg_send![&configuration, height];
            let format: u32 = msg_send![&configuration, pixelFormat];
            let period: Time = msg_send![&configuration, minimumFrameInterval];
            let depth: isize = msg_send![&configuration, queueDepth];
            let audio: Bool = msg_send![&configuration, capturesAudio];
            let cursor: Bool = msg_send![&configuration, showsCursor];
            let fit: Bool = msg_send![&configuration, scalesToFit];
            let aspect: Bool = msg_send![&configuration, preservesAspectRatio];
            if width != plan.width
                || height != plan.height
                || format != frame::BGRA
                || period != plan.period()
                || depth != 3
                || audio.as_bool()
                || cursor.as_bool() != plan.cursor
                || !fit.as_bool()
                || !aspect.as_bool()
            {
                return Err(Error::Changed);
            }
        }
        let shared = Shared::timed_at(0, plan, origin);
        let clock: native_clock::Slot = Arc::new(Mutex::new(None));
        let delegate = Delegate::new(shared.clone(), plan, symbols, clock.clone());
        GUARDS.with(|guards| {
            let mut guards = guards.borrow_mut();
            if guards.len() >= super::super::MAX_GUARDS {
                return Err(Error::Limit);
            }
            guards.push(ManuallyDrop::new(delegate.clone()));
            Ok(())
        })?;
        let allocated: Allocated<SCStream> = unsafe { msg_send![stream_class, alloc] };
        let stream: Option<Retained<SCStream>> = unsafe {
            msg_send![allocated,initWithFilter:selection.filter(),configuration:&*configuration,delegate:&*delegate]
        };
        let Some(stream) = stream else {
            shared.pool.close();
            return Err(Error::Platform);
        };
        shared.lock().stream = ptr::from_ref(&*stream) as usize;
        let queue = DispatchQueue::new("dev.localtake.screen.samples", None);
        let owner = Box::new(Owner {
            _retired: super::Retired(shared.clone()),
            stream,
            configuration,
            delegate,
            queue,
            start_block: None,
            stop_block: None,
            shared,
            clock,
            origin,
            selection,
        });
        let capture = Self {
            owner: Some(owner),
            ended: None,
            drops: 0,
            _main: PhantomData,
        };
        let owner = capture.owner.as_ref().unwrap();
        // A failed registration may have a partial effect; attempt removal and
        // retain everything if its outcome cannot be confirmed.
        owner.shared.lock().registered = true;
        let queue = unsafe { &*ptr::from_ref(&*owner.queue).cast::<AnyObject>() };
        let ok: Bool = unsafe {
            msg_send![&owner.stream,addStreamOutput:&*owner.delegate,type:0isize,sampleHandlerQueue:queue,error:ptr::null_mut::<*mut AnyObject>()]
        };
        if !ok.as_bool() {
            owner.shared.fail(Error::Platform);
            return Err(Error::Platform);
        }
        Ok(capture)
    }
    pub(crate) fn start(&mut self) -> Result<()> {
        let owner = self.owner.as_mut().ok_or(Error::State)?;
        owner.shared.lock().start()?;
        owner.shared.changed();
        let shared = owner.shared.clone();
        let completion = block(move |error| {
            shared.started(if error.is_null() {
                Ok(())
            } else {
                Err(Error::Platform)
            });
            notify(shared.clone());
        });
        owner.start_block = Some(completion);
        unsafe {
            let _: () = msg_send![&owner.stream,startCaptureWithCompletionHandler:&**owner.start_block.as_ref().unwrap()];
        }
        Ok(())
    }
    pub(crate) fn progress(&mut self) -> Progress {
        if let Some(ended) = self.ended {
            return Progress::Ended(ended);
        }
        let owner = self.owner.as_mut().unwrap();
        let progress = owner.advance();
        if let Progress::Ended(result) = progress {
            self.drops = owner.shared.pool.dropped();
            self.owner.take();
            self.ended = Some(result);
        }
        progress
    }
    pub(crate) fn stop(&mut self) -> Progress {
        if let Some(owner) = &self.owner {
            owner.shared.close();
        }
        self.progress()
    }
    pub(crate) fn take(&self) -> Option<Frame> {
        let owner = self.owner.as_ref()?;
        owner.shared.take()
    }
    pub(crate) fn dropped(&self) -> u64 {
        self.owner
            .as_ref()
            .map_or(self.drops, |o| o.shared.pool.dropped())
    }
    pub(crate) fn reader(&self) -> Result<super::Reader> {
        Ok(super::Reader(
            self.owner.as_ref().ok_or(Error::State)?.shared.clone(),
        ))
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(mut owner) = self.owner.take() {
            owner.shared.close();
            if matches!(owner.advance(), Progress::Ended(_)) {
                return;
            }
            let shared = owner.shared.clone();
            let raw = Box::into_raw(owner) as usize;
            if shared.retirement.attach(raw).is_err() {
                return;
            }
            notify(shared);
        }
    }
}
pub(super) fn notify(shared: Arc<Shared>) {
    shared.changed();
    if !shared.retirement.schedule() {
        return;
    }
    DispatchQueue::main().exec_async(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            autoreleasepool(|_| {
                if MainThreadMarker::new().is_none() {
                    return;
                }
                let raw = shared.retirement.delivered();
                if raw == 0 {
                    return;
                }
                let owner = unsafe { &mut *(raw as *mut Owner) };
                if matches!(owner.advance(), Progress::Ended(_)) && shared.retirement.finish(raw) {
                    unsafe {
                        drop(Box::from_raw(raw as *mut Owner));
                    }
                }
            })
        }));
        if result.is_err() {
            shared.fail(Error::State);
        }
    });
}
unsafe fn integer(value: Handle) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    let value = unsafe { &*value.cast::<CFType>() };
    let number = value.downcast_ref::<CFNumber>()?;
    if number.is_float_type() {
        return None;
    }
    number.as_i64()
}
unsafe fn attachments(sample: Handle, symbols: Symbols) -> Result<(i64, Option<u64>)> {
    let array = unsafe { CMSampleBufferGetSampleAttachmentsArray(sample, 0) };
    if array.is_null()
        || unsafe { CFGetTypeID(array) } != unsafe { CFArrayGetTypeID() }
        || unsafe { CFArrayGetCount(array) } != 1
    {
        return Err(Error::Format);
    }
    let dictionary = unsafe { CFArrayGetValueAtIndex(array, 0) };
    if dictionary.is_null()
        || unsafe { CFGetTypeID(dictionary) } != unsafe { CFDictionaryGetTypeID() }
        || !(1..=32).contains(&unsafe { CFDictionaryGetCount(dictionary) })
    {
        return Err(Error::Format);
    }
    let status = unsafe { integer(CFDictionaryGetValue(dictionary, symbols.status as Handle)) }
        .ok_or(Error::Format)?;
    let display = unsafe { integer(CFDictionaryGetValue(dictionary, symbols.display as Handle)) }
        .and_then(|n| u64::try_from(n).ok());
    Ok((status, display))
}
struct OwnedCf(Handle);
impl Drop for OwnedCf {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}
unsafe fn pixel_color(pixel: Handle) -> Color {
    let attachment =
        unsafe { CVBufferCopyAttachment(pixel, kCVImageBufferCGColorSpaceKey, ptr::null_mut()) };
    if attachment.is_null() {
        return Color::Unknown;
    }
    let owned = OwnedCf(attachment.cast_mut().cast());
    if unsafe { CFGetTypeID(owned.0) } != unsafe { CGColorSpaceGetTypeID() } {
        return Color::Unknown;
    }
    let name = unsafe { CGColorSpaceCopyName(owned.0) };
    if name.is_null() {
        return Color::Unknown;
    }
    let _name = OwnedCf(name.cast_mut().cast());
    let text = unsafe { &*name };
    if (1..=128).contains(&text.length()) && text == unsafe { &*kCGColorSpaceSRGB } {
        Color::Srgb
    } else {
        Color::Unknown
    }
}
unsafe fn copy_pixel(pixel: Handle, plan: Plan, out: &mut [u8]) -> Result<()> {
    if pixel.is_null()
        || unsafe { CVPixelBufferGetPixelFormatType(pixel) } != frame::BGRA
        || unsafe { CVPixelBufferGetPlaneCount(pixel) } != 0
        || unsafe { CVPixelBufferGetWidth(pixel) } != plan.width
        || unsafe { CVPixelBufferGetHeight(pixel) } != plan.height
    {
        return Err(Error::Format);
    }
    if unsafe { CVPixelBufferLockBaseAddress(pixel, 1) } != 0 {
        return Err(Error::Platform);
    }
    struct Lock {
        pixel: Handle,
        active: bool,
    }
    impl Drop for Lock {
        fn drop(&mut self) {
            if self.active {
                let _ = unsafe { CVPixelBufferUnlockBaseAddress(self.pixel, 1) };
            }
        }
    }
    let mut lock = Lock {
        pixel,
        active: true,
    };
    let size = unsafe { CVPixelBufferGetDataSize(pixel) };
    let stride = unsafe { CVPixelBufferGetBytesPerRow(pixel) };
    let extent = plan.extent(size, stride)?;
    let base = unsafe { CVPixelBufferGetBaseAddress(pixel) };
    if base.is_null() {
        return Err(Error::Format);
    }
    plan.copy(
        unsafe { std::slice::from_raw_parts(base.cast::<u8>(), extent) },
        stride,
        out,
    )?;
    let code = unsafe { CVPixelBufferUnlockBaseAddress(pixel, 1) };
    lock.active = false;
    if code != 0 {
        return Err(Error::Platform);
    }
    Ok(())
}
