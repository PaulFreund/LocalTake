//! Runtime-only iOS27 SCK calls. One main owner survives handle cancellation.
//! Immutable retained CMClocks and Rust state may cross to the serial callback;
//! picker, filter, stream and borrowed samples never become Send owners.
use super::{Action, Error, Phase, Result, State};
use crate::ios_screen::frames::{Orientation, Plan, ordered::Port};
use crate::ios_screen::{Consent, Permit, process};
use crate::video_source::macos::{Stamp, SyncClock, SyncClockObject, Time};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{
    AnyThread, DefinedClass, Encode, Encoding, MainThreadMarker, RefEncode, define_class,
    extern_class, extern_protocol, msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Sel},
};
mod media;
use objc2_foundation::{NSObject, NSObjectProtocol};
use std::{
    cell::RefCell,
    ffi::{CStr, c_void},
    marker::PhantomData,
    mem::ManuallyDrop,
    ptr::{self, NonNull},
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

extern_class!(
    #[unsafe(super(NSObject))]
    struct SCStream;
);
extern_class!(
    #[unsafe(super(NSObject))]
    struct SCContentFilter;
);
extern_protocol!(
    unsafe trait SCContentSharingPickerObserver: NSObjectProtocol {}
);
extern_protocol!(
    unsafe trait SCStreamOutput: NSObjectProtocol {}
);
extern_protocol!(
    unsafe trait SCStreamDelegate: NSObjectProtocol {}
);
#[repr(C)]
struct Sample {
    _private: [u8; 0],
}
unsafe impl RefEncode for Sample {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}
#[repr(C)]
struct Version {
    major: isize,
    minor: isize,
    patch: isize,
}
unsafe impl Encode for Version {
    const ENCODING: Encoding =
        Encoding::Struct("?", &[isize::ENCODING, isize::ENCODING, isize::ENCODING]);
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetPresentationTimeStamp(sample: *mut c_void) -> Time;
}

/// No retain or public raw pointer escapes this synchronous callback. This
/// stamp is an SDK-clock observation, not a qualified original codec interval.
pub(crate) struct Borrowed<'callback> {
    sample: NonNull<Sample>,
    stamp: Stamp,
    received: Instant,
    orientation: Orientation,
    _borrow: PhantomData<&'callback Sample>,
    _callback_only: PhantomData<Rc<()>>,
}
impl Borrowed<'_> {
    pub(crate) fn stamp(&self) -> Stamp {
        self.stamp
    }
}
pub(crate) type Video = Arc<dyn for<'callback> Fn(Borrowed<'callback>) -> Result<()> + Send + Sync>;
#[derive(Clone)]
enum Sink {
    Borrowed(Video),
    Ordered { port: Arc<Port>, plan: Plan },
}
type Completion = dyn Fn(*mut AnyObject);
struct Shared {
    retired: std::sync::atomic::AtomicBool,
    consent: Consent,
    state: Mutex<State>,
    clock: Mutex<Option<Arc<SyncClock>>>,
    sink: Mutex<Option<Sink>>,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(s) => s,
            Err(e) => {
                let mut s = e.into_inner();
                s.fail(Error::State);
                s
            }
        }
    }
    fn check(&self) {
        if let Err(e) = self.consent.check() {
            self.fail(e);
        }
        if let Some(port) = self.ordered() {
            if port.room_is_closing() {
                self.lock().close();
            }
            if let Some(e) = port.failure() {
                self.lock().fail(e);
            }
            let fault = self.lock().fault;
            if let Some(e) = fault {
                Self::fail_port(&port, e);
            }
        }
    }
    fn fail(&self, e: Error) {
        self.lock().fail(e);
        if let Some(port) = self.ordered() {
            Self::fail_port(&port, e);
        }
    }
    fn fail_port(port: &Port, error: Error) {
        if error == Error::Loss {
            port.reported_loss();
        } else {
            port.abort(error);
        }
    }
    fn ordered(&self) -> Option<Arc<Port>> {
        match self.sink.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            Some(Sink::Ordered { port, .. }) => Some(port.clone()),
            _ => None,
        }
    }
    fn requested_plan(&self) -> Result<Option<Plan>> {
        let sink = self.sink.lock().map_err(|_| Error::State)?;
        Ok(match sink.as_ref() {
            Some(Sink::Ordered { plan, .. }) => Some(*plan),
            _ => None,
        })
    }
    fn output_drained(&self) -> bool {
        let Some(port) = self.ordered() else {
            return true;
        };
        let can_stop = self.lock().may_close_output();
        // A callback admitted before close can still be reading metadata and
        // not yet own a port buffer. Only its return closes port reservation.
        if can_stop {
            port.stop();
        }
        match port.completion() {
            Ok(done) => done,
            Err(e) => {
                self.lock().fail(e);
                true
            }
        }
    }
}
fn responds(object: &AnyObject, name: &CStr) -> bool {
    let yes: Bool = unsafe { msg_send![object,respondsToSelector:Sel::register(name)] };
    yes.as_bool()
}
fn class(name: &CStr, selectors: &[&CStr]) -> Result<&'static AnyClass> {
    let class = AnyClass::get(name).ok_or(Error::Unavailable)?;
    for name in selectors {
        let yes: Bool = unsafe { msg_send![class,instancesRespondToSelector:Sel::register(name)] };
        if !yes.as_bool() {
            return Err(Error::Unavailable);
        }
    }
    Ok(class)
}
fn framework() -> Result<usize> {
    let cls = AnyClass::get(c"NSProcessInfo").ok_or(Error::Unavailable)?;
    let info: Retained<AnyObject> = unsafe { msg_send![cls, processInfo] };
    let modern: Bool = unsafe {
        msg_send![&info,isOperatingSystemAtLeastVersion:Version{major:27,minor:0,patch:0}]
    };
    if !modern.as_bool() {
        return Err(Error::Unavailable);
    }
    static LOADED: OnceLock<usize> = OnceLock::new();
    let library = *LOADED.get_or_init(|| unsafe {
        libc::dlopen(
            c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit".as_ptr(),
            libc::RTLD_LAZY | libc::RTLD_LOCAL,
        ) as usize
    });
    if library == 0 {
        return Err(Error::Unavailable);
    }
    // Never unload ObjC classes/protocols while permanent guards may exist.
    Ok(library)
}
fn stream_clock(stream: &AnyObject) -> *mut SyncClockObject {
    unsafe { msg_send![stream, synchronizationClock] }
}

struct ObserverIvars {
    shared: Arc<Shared>,
    // Only main reads/writes this slot. The observer itself is a stable guard.
    selected: RefCell<Option<Retained<SCContentFilter>>>,
}
define_class!(
    #[unsafe(super(NSObject))] #[name="LocalTakeIosSckPickerObserver"]
    #[ivars=ObserverIvars] struct Observer;
    unsafe impl NSObjectProtocol for Observer {}
    unsafe impl SCContentSharingPickerObserver for Observer {}
    impl Observer {
        #[unsafe(method(contentSharingPicker:didUpdateWithFilter:forStream:))]
        unsafe fn selected(&self,picker:&AnyObject,filter:*mut SCContentFilter,stream:*mut AnyObject) {
            let shared=self.ivars().shared.clone();
            if !shared.lock().offer(ptr::from_ref(picker) as usize,stream as usize){return;}
            // One accepted offer only. Its +1 filter moves to main, and the
            // counted delivery blocks retirement until that main release.
            let raw=unsafe{Retained::retain(filter)}.map_or(0,|f|Retained::into_raw(f) as usize);
            let observer=ptr::from_ref(self) as usize;
            DispatchQueue::main().exec_async(move||{
                let delivered=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||autoreleasepool(|_|{
                    let filter=unsafe{Retained::from_raw(raw as *mut SCContentFilter)};
                    shared.check();
                    let accepted=filter.is_some()&&!shared.lock().closing;
                    if accepted {
                        let this=unsafe{&*(observer as *const Observer)};
                        *this.ivars().selected.borrow_mut()=filter;
                    }
                    accepted
                })));
                let accepted=match delivered {Ok(accepted)=>accepted,Err(_)=>{shared.fail(Error::State);false}};
                shared.lock().delivered(accepted);
            });
        }
        #[unsafe(method(contentSharingPicker:didCancelForStream:))]
        fn cancelled(&self,picker:&AnyObject,stream:*mut AnyObject) {
            self.ivars().shared.lock().cancel(ptr::from_ref(picker) as usize,stream as usize);
        }
        #[unsafe(method(contentSharingPickerStartDidFailWithError:))]
        fn failed(&self,_error:*mut AnyObject){self.ivars().shared.fail(Error::Platform);}
    }
);
impl Observer {
    fn new(shared: Arc<Shared>) -> Retained<Self> {
        let allocated = Self::alloc().set_ivars(ObserverIvars {
            shared,
            selected: RefCell::new(None),
        });
        unsafe { msg_send![super(allocated), init] }
    }
}
struct DelegateIvars {
    shared: Arc<Shared>,
}
struct Flight(Arc<Shared>);
impl Drop for Flight {
    fn drop(&mut self) {
        self.0.lock().leave();
    }
}
define_class!(
    #[unsafe(super(NSObject))] #[name="LocalTakeIosSckStreamOutput"]
    #[ivars=DelegateIvars] struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl SCStreamOutput for Delegate {}
    unsafe impl SCStreamDelegate for Delegate {}
    impl Delegate {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn sample(&self,stream:&AnyObject,sample:*mut Sample,kind:isize) {
            let shared=&self.ivars().shared;
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||autoreleasepool(|_|{
                shared.check();
                if !shared.lock().enter(ptr::from_ref(stream) as usize,kind){return Ok(());}
                let _flight=Flight(shared.clone());
                let sample=NonNull::new(sample).ok_or(Error::Sample)?;
                let raw=sample.as_ptr().cast();
                let received=Instant::now();
                let Some(orientation)=unsafe{media::orientation(raw)}? else{return Ok(());};
                use crate::video_encoder::macos::ffi::{CMSampleBufferDataIsReady,CMSampleBufferGetNumSamples};
                if unsafe{CMSampleBufferDataIsReady(raw)}==0||unsafe{CMSampleBufferGetNumSamples(raw)}!=1 {return Err(Error::Sample);}
                let clock=shared.clock.lock().map_err(|_|Error::State)?.clone().ok_or(Error::Time)?;
                clock.check_sync_clock(stream_clock(stream)).map_err(|_|Error::Time)?;
                let pts=unsafe{CMSampleBufferGetPresentationTimeStamp(raw)};
                let stamp=clock.project(pts).map_err(|_|Error::Time)?;
                clock.check_sync_clock(stream_clock(stream)).map_err(|_|Error::Time)?;
                shared.consent.check()?;
                let borrowed=Borrowed{sample,stamp,received,orientation,_borrow:PhantomData,_callback_only:PhantomData};
                let sink=shared.sink.lock().map_err(|_|Error::State)?.clone().ok_or(Error::State)?;
                match sink {
                    Sink::Borrowed(video)=>video(borrowed),
                    Sink::Ordered{port,..}=>media::copy(&borrowed,&port,||{
                        shared.consent.check()?;
                        clock.check_sync_clock(stream_clock(stream)).map_err(|_|Error::Time)?;
                        if let Some(error)=shared.lock().fault {
                            if error!=Error::Loss {return Err(error);}
                        }
                        Ok(())
                    }),
                }
            })));
            match result {Ok(Ok(()))=>{},Ok(Err(e))=>shared.fail(e),Err(_)=>shared.fail(Error::State)}
            shared.check();
        }
        #[unsafe(method(stream:didStopWithError:))]
        fn failed(&self,stream:&AnyObject,_error:*mut AnyObject) {
            let mut state=self.ivars().shared.lock();
            if state.stream==ptr::from_ref(stream) as usize {state.fail(Error::Platform);}
        }
    }
);
impl Delegate {
    fn new(shared: Arc<Shared>) -> Retained<Self> {
        let allocated = Self::alloc().set_ivars(DelegateIvars { shared });
        unsafe { msg_send![super(allocated), init] }
    }
}
// SDK observer removal is not a callback join. These 64 request guards never
// move, free or bind to a new request, including during thread-local teardown.
type Guard = (
    ManuallyDrop<Retained<Observer>>,
    Option<ManuallyDrop<Retained<Delegate>>>,
);
thread_local! {static GUARDS:RefCell<Vec<Guard>>=const{RefCell::new(Vec::new())};}
struct Picker {
    object: Retained<AnyObject>,
    previous: Retained<AnyObject>,
    installed: Retained<AnyObject>,
    observer: Retained<Observer>,
    shared: Arc<Shared>,
    configured: bool,
    registered: bool,
    activated: bool,
}
impl Picker {
    fn new(
        object: Retained<AnyObject>,
        observer: Retained<Observer>,
        shared: Arc<Shared>,
    ) -> Result<Self> {
        let previous: Retained<AnyObject> = unsafe { msg_send![&object, defaultConfiguration] };
        let config: Retained<AnyObject> = unsafe { msg_send![&previous, copy] };
        for name in [
            c"setShowsMicrophoneControl:".as_ref(),
            c"showsMicrophoneControl",
            c"setShowsCameraControl:",
            c"showsCameraControl",
        ] {
            if !responds(&config, name) {
                return Err(Error::Unavailable);
            }
        }
        unsafe {
            let _: () = msg_send![&config,setShowsMicrophoneControl:Bool::NO];
            let _: () = msg_send![&config,setShowsCameraControl:Bool::NO];
            let mic: Bool = msg_send![&config, showsMicrophoneControl];
            let camera: Bool = msg_send![&config, showsCameraControl];
            if mic.as_bool() || camera.as_bool() {
                return Err(Error::State);
            }
        }
        Ok(Self {
            object,
            previous,
            installed: config,
            observer,
            shared,
            configured: false,
            registered: false,
            activated: false,
        })
    }
    fn present(&mut self) {
        unsafe {
            let _: () = msg_send![&self.object,setDefaultConfiguration:&*self.installed];
            self.configured = true;
            self.installed = msg_send![&self.object, defaultConfiguration];
            self.registered = true;
            let _: () = msg_send![&self.object,addObserver:&*self.observer];
            self.activated = true;
            let _: () = msg_send![&self.object,setActive:Bool::YES];
            let _: () = msg_send![&self.object, presentPickerForCurrentApplication];
        }
    }
}
impl Drop for Picker {
    fn drop(&mut self) {
        self.shared.lock().close();
        unsafe {
            if self.registered {
                let _: () = msg_send![&self.object,removeObserver:&*self.observer];
            }
            if self.activated {
                let _: () = msg_send![&self.object,setActive:Bool::NO];
            }
            if self.configured {
                let current: Retained<AnyObject> = msg_send![&self.object, defaultConfiguration];
                if ptr::eq(&*current, &*self.installed) {
                    let _: () = msg_send![&self.object,setDefaultConfiguration:&*self.previous];
                }
            }
        }
        self.observer.ivars().selected.borrow_mut().take();
    }
}
struct Resources {
    stream: Option<Retained<SCStream>>,
    config: Option<Retained<AnyObject>>,
    delegate: Option<Retained<Delegate>>,
    queue: DispatchRetained<DispatchQueue>,
    start: Option<RcBlock<Completion>>,
    stop: Option<RcBlock<Completion>>,
    filter: Option<Retained<SCContentFilter>>,
    picker: Picker,
    _sdk: Option<Permit>,
}
struct Owner {
    resources: ManuallyDrop<Resources>,
    shared: Arc<Shared>,
    origin: Instant,
    guard: usize,
}
impl Owner {
    fn open_stream(&mut self) -> Result<()> {
        let filter = self
            .resources
            .picker
            .observer
            .ivars()
            .selected
            .borrow_mut()
            .take()
            .ok_or(Error::State)?;
        for name in [c"isMicrophoneEnabled".as_ref(), c"isCameraEnabled"] {
            if !responds(&filter, name) {
                return Err(Error::Unavailable);
            }
        }
        unsafe {
            let mic: Bool = msg_send![&filter, isMicrophoneEnabled];
            let cam: Bool = msg_send![&filter, isCameraEnabled];
            if mic.as_bool() || cam.as_bool() {
                return Err(Error::State);
            }
        }
        let stream_class = class(
            c"SCStream",
            &[
                c"initWithFilter:configuration:delegate:",
                c"addStreamOutput:type:sampleHandlerQueue:error:",
                c"removeStreamOutput:type:error:",
                c"startCaptureWithCompletionHandler:",
                c"stopCaptureWithCompletionHandler:",
                c"synchronizationClock",
                c"isCapturing",
            ],
        )?;
        let config_class = class(
            c"SCStreamConfiguration",
            &[c"setCapturesAudio:", c"capturesAudio"],
        )?;
        let config: Retained<AnyObject> = unsafe { msg_send![config_class, new] };
        unsafe {
            let _: () = msg_send![&config,setCapturesAudio:Bool::NO];
            let audio: Bool = msg_send![&config, capturesAudio];
            if audio.as_bool() {
                return Err(Error::State);
            }
        }
        if let Some(plan) = self.shared.requested_plan()? {
            for name in [c"setWidth:".as_ref(), c"setHeight:", c"width", c"height"] {
                if !responds(&config, name) {
                    return Err(Error::Unavailable);
                }
            }
            // iOS27 exposes these size_t properties. Use the exact validated
            // plan that allocated this port; never resize buffers or lower the
            // selected quality to accommodate a differing SDK result.
            unsafe {
                let _: () = msg_send![&config, setWidth: plan.width];
                let _: () = msg_send![&config, setHeight: plan.height];
                let width: usize = msg_send![&config, width];
                let height: usize = msg_send![&config, height];
                if (width, height) != (plan.width, plan.height) {
                    return Err(Error::Format);
                }
            }
        }
        // iOS does not expose Mac pixel/rate/queue-depth setters. The source
        // remains unqualified until actual sample format/cadence is inspected.
        // Config readback is only the request: iOS can cap output to native
        // content size. Every delivered sample still has to match the plan in
        // the existing checked pixel copy, before any pixel lock or slice.
        let delegate = Delegate::new(self.shared.clone());
        GUARDS.with(|g| g.borrow_mut()[self.guard].1 = Some(ManuallyDrop::new(delegate.clone())));
        let allocated: Allocated<SCStream> = unsafe { msg_send![stream_class, alloc] };
        let stream: Option<Retained<SCStream>> = unsafe {
            msg_send![allocated,initWithFilter:&*filter,configuration:&*config,delegate:&*delegate]
        };
        let stream = stream.ok_or(Error::Platform)?;
        self.shared.lock().bind(ptr::from_ref(&*stream) as usize)?;
        self.resources.filter = Some(filter);
        self.resources.config = Some(config);
        self.resources.delegate = Some(delegate);
        self.resources.stream = Some(stream);
        let r = &self.resources;
        let queue = unsafe { &*ptr::from_ref(&*r.queue).cast::<AnyObject>() };
        let ok: Bool = unsafe {
            msg_send![r.stream.as_ref().unwrap(),addStreamOutput:&**r.delegate.as_ref().unwrap(),type:0isize,sampleHandlerQueue:queue,error:ptr::null_mut::<*mut AnyObject>()]
        };
        if !ok.as_bool() {
            return Err(Error::Platform);
        }
        self.shared.consent.check()?;
        self.shared.lock().starting()?;
        let shared = self.shared.clone();
        self.resources.start = Some(RcBlock::new(move |error: *mut AnyObject| {
            shared.lock().started(if error.is_null() {
                Ok(())
            } else {
                Err(Error::Platform)
            });
        }));
        let r = &self.resources;
        unsafe {
            let _: () = msg_send![r.stream.as_ref().unwrap(),startCaptureWithCompletionHandler:&**r.start.as_ref().unwrap()];
        }
        Ok(())
    }
    fn poll(&mut self) -> Phase {
        self.shared.check();
        let open = {
            let s = self.shared.lock();
            s.selected && !s.closing && s.stream == 0
        };
        if open {
            if let Err(e) = self.open_stream() {
                self.shared.fail(e);
            }
        }
        let needs_clock = self.shared.lock().needs_clock();
        if needs_clock {
            let stream = self.resources.stream.as_ref().unwrap();
            // SAFETY: The retained actual SCStream owns its borrowed clock.
            match unsafe { SyncClock::from_sync_clock(stream_clock(stream), self.origin) } {
                Ok(clock) => {
                    *self.shared.clock.lock().unwrap_or_else(|e| e.into_inner()) = Some(clock);
                    let result = self.shared.lock().bind_clock();
                    if let Err(e) = result {
                        self.shared.fail(e);
                    }
                }
                Err(_) => self.shared.fail(Error::Time),
            }
        }
        if self.shared.lock().phase() == Phase::Running {
            let r = &self.resources;
            let stream = r.stream.as_ref().unwrap();
            let clock = self
                .shared
                .clock
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if clock.is_none_or(|c| c.check_sync_clock(stream_clock(stream)).is_err()) {
                self.shared.fail(Error::Time);
            }
            let capturing: Bool = unsafe { msg_send![stream, isCapturing] };
            let mic: Bool = unsafe { msg_send![r.filter.as_ref().unwrap(), isMicrophoneEnabled] };
            let cam: Bool = unsafe { msg_send![r.filter.as_ref().unwrap(), isCameraEnabled] };
            if !capturing.as_bool() || mic.as_bool() || cam.as_bool() {
                self.shared.fail(Error::Interrupted);
            }
        }
        loop {
            let output_drained = self.shared.output_drained();
            let action = self.shared.lock().next_when(output_drained);
            match action {
                Action::Wait => return self.shared.lock().phase(),
                Action::Stop => {
                    let shared = self.shared.clone();
                    self.resources.stop = Some(RcBlock::new(move |error: *mut AnyObject| {
                        shared.lock().stopped(if error.is_null() {
                            Ok(())
                        } else {
                            Err(Error::Platform)
                        });
                    }));
                    let r = &self.resources;
                    unsafe {
                        let _: () = msg_send![r.stream.as_ref().unwrap(),stopCaptureWithCompletionHandler:&**r.stop.as_ref().unwrap()];
                    }
                }
                Action::Remove => {
                    let r = &self.resources;
                    let ok: Bool = unsafe {
                        msg_send![r.stream.as_ref().unwrap(),removeStreamOutput:&**r.delegate.as_ref().unwrap(),type:0isize,error:ptr::null_mut::<*mut AnyObject>()]
                    };
                    self.shared.lock().removed(if ok.as_bool() {
                        Ok(())
                    } else {
                        Err(Error::Platform)
                    });
                }
                Action::Fence => {
                    let shared = self.shared.clone();
                    self.resources
                        .queue
                        .exec_async(move || shared.lock().drained = true);
                }
                Action::Done => {
                    self.shared
                        .clock
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take();
                    // Permanent callback guards keep Shared alive; completed
                    // ports and user closures must not accumulate there.
                    self.shared
                        .sink
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take();
                    return self.shared.lock().phase();
                }
            }
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        // Exceptional UI/TLS shutdown is not a join. Leak this exact resource
        // owner and occupied SDK permit rather than permit a competing capture.
        let ended = self.shared.lock().ended;
        if ended {
            unsafe {
                ManuallyDrop::drop(&mut self.resources);
            }
            self.shared
                .retired
                .store(true, std::sync::atomic::Ordering::Release);
        }
    }
}
struct Entry {
    owner: Rc<RefCell<Owner>>,
    timer: slint::Timer,
}
thread_local! {static REGISTRY:RefCell<Option<Entry>>=const{RefCell::new(None)};}
fn drive() {
    let owner = REGISTRY.with(|r| r.borrow().as_ref().map(|e| e.owner.clone()));
    let Some(owner) = owner else {
        return;
    };
    // A system picker can run a nested main loop. Its timer must not borrow
    // the same owner reentrantly while presentation or an SDK call is active.
    let phase = {
        let Ok(mut owner) = owner.try_borrow_mut() else {
            return;
        };
        autoreleasepool(|_| owner.poll())
    };
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        if matches!(phase, Phase::Ended(_)) {
            r.take();
        } else if matches!(phase, Phase::Retained(_)) {
            if let Some(entry) = r.as_ref() {
                entry.timer.stop();
            }
        }
    });
}
pub(in crate::ios_screen) struct Capture {
    shared: Arc<Shared>,
    _main: PhantomData<Rc<()>>,
}
impl Capture {
    /// The joint recorder already bound this exact port and owns both process
    /// permits. SCK borrows that SDK permission, retaining no duplicate gate.
    pub(in crate::ios_screen) fn present_existing(
        scope: &crate::ios_screen::original::scope::Scope,
        prepared: &localtake_native_core::PreparedTake,
        media: &Permit,
        sdk: &Permit,
        port: Arc<Port>,
    ) -> Result<Self> {
        process::check_sdk(sdk)?;
        let consent = scope.capture_consent(prepared)?;
        Self::check_request(&consent, scope.origin(), media)?;
        if !port.is_bound() || !port.bound_to(prepared) || !port.accepting() {
            return Err(Error::State);
        }
        let plan = port.plan().validate()?;
        Self::present_sink_with_sdk(
            consent,
            scope.origin(),
            media,
            Sink::Ordered { port, plan },
            Some(sdk),
        )
    }
    /// Private room/take-bound SDK route. Source clock projection and the fixed
    /// port both use the actual Scope/PreparedTake origin, never a fresh epoch.
    /// A caller still owns higher-media and finalizer retirement; no UI wiring.
    pub(in crate::ios_screen) fn present_for_take(
        scope: &crate::ios_screen::original::scope::Scope,
        prepared: &localtake_native_core::PreparedTake,
        permit: &Permit,
        plan: Plan,
        storage: crate::ios_screen::frames::bgra::Storage,
    ) -> Result<(Self, Arc<Port>)> {
        let consent = scope.capture_consent(prepared)?;
        let origin = scope.origin();
        Self::check_request(&consent, origin, permit)?;
        let plan = plan.validate()?;
        let port = Port::for_take(plan, storage, scope, prepared)?;
        port.bind_once()?;
        scope.capture_consent(prepared)?;
        let capture = Self::present_sink(
            consent,
            origin,
            permit,
            Sink::Ordered {
                port: port.clone(),
                plan,
            },
        )?;
        Ok((capture, port))
    }
    /// A future explicit UI action may call this with its actual higher media
    /// permit. No startup/resume/factory calls it while qualification is absent.
    pub(in crate::ios_screen) fn present(
        consent: Consent,
        origin: Instant,
        permit: &Permit,
        video: Video,
    ) -> Result<Self> {
        Self::present_sink(consent, origin, permit, Sink::Borrowed(video))
    }
    /// Private bounded SDK pixel/stamp route. The caller must still own the
    /// higher media lease through drain and bind the actual room/take origin.
    pub(in crate::ios_screen) fn present_ordered(
        consent: Consent,
        origin: Instant,
        permit: &Permit,
        plan: Plan,
    ) -> Result<(Self, Arc<Port>)> {
        Self::present_ordered_format(consent, origin, permit, plan, false)
    }
    /// Selects a fixed raw BGRA8/sRGB contract without forcing an unavailable
    /// iOS pixelFormat setter. The actual sample must satisfy it on every copy.
    pub(in crate::ios_screen) fn present_ordered_bgra(
        consent: Consent,
        origin: Instant,
        permit: &Permit,
        plan: Plan,
    ) -> Result<(Self, Arc<Port>)> {
        Self::present_ordered_format(consent, origin, permit, plan, true)
    }
    fn present_ordered_format(
        consent: Consent,
        origin: Instant,
        permit: &Permit,
        plan: Plan,
        bgra: bool,
    ) -> Result<(Self, Arc<Port>)> {
        Self::check_request(&consent, origin, permit)?;
        let plan = plan.validate()?;
        let port = if bgra {
            Port::timed_bgra(plan)?
        } else {
            Port::timed(plan)?
        };
        port.bind_once()?;
        let capture = Self::present_sink(
            consent,
            origin,
            permit,
            Sink::Ordered {
                port: port.clone(),
                plan,
            },
        )?;
        Ok((capture, port))
    }
    fn check_request(consent: &Consent, origin: Instant, permit: &Permit) -> Result<()> {
        MainThreadMarker::new().ok_or(Error::Thread)?;
        process::check_media(permit)?;
        consent.check()?;
        if Instant::now() < origin {
            return Err(Error::Time);
        }
        Ok(())
    }
    fn present_sink(
        consent: Consent,
        origin: Instant,
        permit: &Permit,
        sink: Sink,
    ) -> Result<Self> {
        Self::present_sink_with_sdk(consent, origin, permit, sink, None)
    }
    fn present_sink_with_sdk(
        consent: Consent,
        origin: Instant,
        permit: &Permit,
        sink: Sink,
        sdk: Option<&Permit>,
    ) -> Result<Self> {
        Self::check_request(&consent, origin, permit)?;
        if REGISTRY.with(|r| r.borrow().is_some()) {
            return Err(Error::Busy);
        }
        framework()?;
        media::keys()?;
        for name in [
            c"SCContentSharingPickerObserver".as_ref(),
            c"SCStreamOutput",
            c"SCStreamDelegate",
        ] {
            if AnyProtocol::get(name).is_none() {
                return Err(Error::Unavailable);
            }
        }
        let cls = class(
            c"SCContentSharingPicker",
            &[
                c"isAvailable",
                c"isActive",
                c"setActive:",
                c"defaultConfiguration",
                c"setDefaultConfiguration:",
                c"addObserver:",
                c"removeObserver:",
                c"presentPickerForCurrentApplication",
            ],
        )?;
        let yes: Bool = unsafe { msg_send![cls,respondsToSelector:Sel::register(c"sharedPicker")] };
        if !yes.as_bool() {
            return Err(Error::Unavailable);
        }
        let object: Retained<AnyObject> = unsafe { msg_send![cls, sharedPicker] };
        let active: Bool = unsafe { msg_send![&object, isActive] };
        let available: Bool = unsafe { msg_send![&object, isAvailable] };
        if active.as_bool() {
            return Err(Error::Busy);
        }
        if !available.as_bool() {
            return Err(Error::Unavailable);
        }
        let sdk = match sdk {
            Some(permit) => {
                process::check_sdk(permit)?;
                None
            }
            None => Some(Permit::acquire(process::sdk())?),
        };
        let shared = Arc::new(Shared {
            retired: std::sync::atomic::AtomicBool::new(false),
            consent,
            state: Mutex::new(State::new(ptr::from_ref(&*object) as usize)?),
            clock: Mutex::new(None),
            sink: Mutex::new(Some(sink)),
        });
        let observer = Observer::new(shared.clone());
        let picker = Picker::new(object, observer.clone(), shared.clone())?;
        let guard = GUARDS.with(|g| {
            let mut g = g.borrow_mut();
            if g.len() >= 64 {
                return Err(Error::Busy);
            }
            let id = g.len();
            g.push((ManuallyDrop::new(observer), None));
            Ok(id)
        })?;
        let resources = Resources {
            stream: None,
            config: None,
            delegate: None,
            queue: DispatchQueue::new("dev.localtake.ios-screen.samples", None),
            start: None,
            stop: None,
            filter: None,
            picker,
            _sdk: sdk,
        };
        let owner = Rc::new(RefCell::new(Owner {
            resources: ManuallyDrop::new(resources),
            shared: shared.clone(),
            origin,
            guard,
        }));
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), drive);
        REGISTRY.with(|r| {
            *r.borrow_mut() = Some(Entry {
                owner: owner.clone(),
                timer,
            })
        });
        owner.borrow_mut().resources.picker.present();
        Ok(Self {
            shared,
            _main: PhantomData,
        })
    }
    pub(crate) fn phase(&self) -> Phase {
        let phase = self.shared.lock().phase();
        if matches!(phase, Phase::Ended(_))
            && !self
                .shared
                .retired
                .load(std::sync::atomic::Ordering::Acquire)
        {
            Phase::Closing
        } else {
            phase
        }
    }
    pub(crate) fn request_close(&self) {
        self.shared.lock().close();
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.request_close();
    }
}
