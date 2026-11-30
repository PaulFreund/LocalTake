//! Device/session objects remain on the source owner. Serial delegate copies
//! borrow sample/pixels and share retained read-only clocks, never the owner.
use super::{Callback, Color, Error, Layout, Registration, Result, Time, ffi::*};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFType};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use std::{cmp::Ordering, ptr, time::Instant};
const NV12: u32 = u32::from_be_bytes(*b"420v");

fn preflight() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::macos_microphone::camera_capture_preflight()
    }
    #[cfg(target_os = "ios")]
    {
        super::ios::authorized()
    }
}
fn authorized() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::macos_microphone::camera_capture_authorized()
    }
    #[cfg(target_os = "ios")]
    {
        super::ios::authorized()
    }
}
fn suspended(device: &AVCaptureDevice) -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { device.isSuspended() }.as_bool()
    }
    #[cfg(target_os = "ios")]
    {
        let _ = device;
        false
    }
}

struct Ivars {
    callback: Callback,
    layout: Layout,
    output: usize,
    clock: super::native_clock::Shared,
    connection: usize,
    #[cfg(target_os = "ios")]
    orientation: crate::video_source::ios::orientation::Orientation,
}
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LocalTakeCameraSampleDelegate"]
    #[ivars = Ivars]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Delegate {}
    impl Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        unsafe fn frame(&self, output: &AnyObject, sample: *mut Sample, connection: &AnyObject) {
            let ivars=self.ivars();
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| autoreleasepool(|_| {
                if ptr::from_ref(output) as usize != ivars.output || sample.is_null()
                    || (ivars.connection != 0 && ptr::from_ref(connection) as usize != ivars.connection) { return Err(Error::Changed); }
                #[cfg(target_os = "ios")]
                super::ios::check(unsafe { &*ptr::from_ref(connection).cast::<AVCaptureConnection>() }, ivars.orientation)?;
                let raw=sample.cast();
                if unsafe {CMSampleBufferDataIsReady(raw)}==0 || unsafe {CMSampleBufferGetNumSamples(raw)}!=1 {return Err(Error::Format);}
                let at=unsafe {CMSampleBufferGetPresentationTimeStamp(raw)};
                let Some(clock)=super::native_clock::read(&ivars.clock)? else {ivars.callback.dropped();return Ok(());};
                let stamp=clock.project(at)?;
                let copy = |out: &mut [u8]| {
                    let color = unsafe { copy_image(raw,ivars.layout,out) }?;
                    #[cfg(target_os = "ios")]
                    super::ios::check(unsafe { &*ptr::from_ref(connection).cast::<AVCaptureConnection>() }, ivars.orientation)?;
                    Ok(color)
                };
                if ivars.callback.original() {
                    let duration=unsafe {CMSampleBufferGetDuration(raw)};
                    ivars.callback.fill_original(stamp,duration,copy).map(|_|())
                } else {
                    ivars.callback.fill_timed(stamp,copy).map(|_|())
                }
            })));
            match result {Ok(Ok(()))=>{},Ok(Err(e))=>ivars.callback.fail(e),Err(_)=>ivars.callback.fail(Error::State)}
        }
        #[unsafe(method(captureOutput:didDropSampleBuffer:fromConnection:))]
        fn dropped(&self, output: &AnyObject, _sample: *mut Sample, connection: &AnyObject) {
            if ptr::from_ref(output) as usize != self.ivars().output
                || (self.ivars().connection != 0 && ptr::from_ref(connection) as usize != self.ivars().connection) {self.ivars().callback.fail(Error::Changed);}else{self.ivars().callback.dropped();}
        }
    }
);
impl Delegate {
    fn new(
        callback: Callback,
        layout: Layout,
        output: &AVCaptureVideoDataOutput,
        clock: super::native_clock::Shared,
        connection: usize,
        #[cfg(target_os = "ios")] orientation: crate::video_source::ios::orientation::Orientation,
    ) -> Retained<Self> {
        let object = Self::alloc().set_ivars(Ivars {
            callback,
            layout,
            output: ptr::from_ref(output) as usize,
            clock,
            connection,
            #[cfg(target_os = "ios")]
            orientation,
        });
        unsafe { msg_send![super(object), init] }
    }
}
fn uid(device: &AVCaptureDevice) -> Result<String> {
    let text = unsafe { device.uniqueID() }.ok_or(Error::Changed)?;
    if text.length() == 0 || text.length() > 4096 {
        return Err(Error::Changed);
    }
    let units = (0..text.length())
        .map(|i| text.characterAtIndex(i))
        .collect::<Vec<_>>();
    let value = String::from_utf16(&units).map_err(|_| Error::Changed)?;
    if !super::valid_id(&value) {
        return Err(Error::Changed);
    }
    Ok(value)
}
fn choose(device: &AVCaptureDevice, layout: Layout) -> Result<Retained<AVCaptureDeviceFormat>> {
    let formats = unsafe { device.formats() };
    if formats.count() == 0 || formats.count() > 128 {
        return Err(Error::Format);
    }
    for index in 0..formats.count() {
        let format = formats.objectAtIndex(index);
        let description = unsafe { format.formatDescription() };
        if description.is_null() {
            continue;
        }
        let description: Handle = description.cast();
        let dimensions = unsafe { CMVideoFormatDescriptionGetDimensions(description) };
        if dimensions.width != layout.width as i32
            || dimensions.height != layout.height as i32
            || unsafe { CMFormatDescriptionGetMediaSubType(description) } != NV12
        {
            continue;
        }
        let ranges = unsafe { format.videoSupportedFrameRateRanges() };
        if ranges.count() == 0 || ranges.count() > 128 {
            continue;
        }
        for r in 0..ranges.count() {
            let range = ranges.objectAtIndex(r);
            let (min, max) = unsafe { (range.minFrameDuration(), range.maxFrameDuration()) };
            if layout.supported_by(min, max) {
                return Ok(format);
            }
        }
    }
    Err(Error::Format)
}
#[derive(Default)]
pub(super) struct Native {
    session: Option<Retained<AVCaptureSession>>,
    device: Option<Retained<AVCaptureDevice>>,
    input: Option<Retained<AVCaptureDeviceInput>>,
    output: Option<Retained<AVCaptureVideoDataOutput>>,
    format: Option<Retained<AVCaptureDeviceFormat>>,
    delegate: Option<Retained<Delegate>>,
    dispatch: Option<DispatchRetained<DispatchQueue>>,
    layout: Option<Layout>,
    id: String,
    locked: bool,
    configuring: bool,
    started: bool,
    origin: Option<Instant>,
    clock: super::native_clock::Shared,
    #[cfg(target_os = "ios")]
    connection: Option<Retained<AVCaptureConnection>>,
    #[cfg(target_os = "ios")]
    orientation: crate::video_source::ios::orientation::Orientation,
}
impl Native {
    pub(super) fn new(origin: Instant) -> Self {
        Self {
            origin: Some(origin),
            ..Self::default()
        }
    }
    #[cfg(target_os = "ios")]
    pub(super) fn new_ios(
        origin: Instant,
        orientation: crate::video_source::ios::orientation::Orientation,
    ) -> Self {
        Self {
            orientation,
            ..Self::new(origin)
        }
    }
    fn prepare_inner(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        if !preflight() {
            return Err(Error::Permission);
        }
        let device = unsafe { AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)) }
            .ok_or(Error::Changed)?;
        if uid(&device)? != id
            || !unsafe { device.hasMediaType(AVMediaTypeVideo) }.as_bool()
            || !unsafe { device.isConnected() }.as_bool()
            || suspended(&device)
        {
            return Err(Error::Changed);
        }
        #[cfg(target_os = "ios")]
        if unsafe { device.hasMediaType(AVMediaTypeAudio) }.as_bool() {
            return Err(Error::Format);
        }
        #[cfg(target_os = "ios")]
        let sensor_layout = self.orientation.sensor_layout(layout);
        #[cfg(target_os = "macos")]
        let sensor_layout = layout;
        let format = choose(&device, sensor_layout)?;
        self.id = id.into();
        self.layout = Some(layout);
        self.format = Some(format);
        self.device = Some(device);
        // The permission check precedes DeviceInput, which otherwise can cause
        // an automatic TCC question. No default camera is ever substituted.
        if !preflight() {
            return Err(Error::Permission);
        }
        self.session = Some(AVCaptureSession::new());
        #[cfg(target_os = "ios")]
        super::super::ios::configure_session(&**self.session.as_ref().unwrap())?;
        self.input = unsafe {
            AVCaptureDeviceInput::deviceInputWithDevice(
                self.device.as_ref().unwrap(),
                ptr::null_mut(),
            )
        };
        if self.input.is_none() {
            return Err(Error::Format);
        }
        self.output = Some(AVCaptureVideoDataOutput::new());
        let session = self.session.as_ref().unwrap();
        unsafe {
            session.beginConfiguration();
        }
        self.configuring = true;
        // iOS already selected InputPriority; macOS does not support it.
        // Both retain the exact locked format/rate through actual retirement.
        let (input, output) = (self.input.as_ref().unwrap(), self.output.as_ref().unwrap());
        if !unsafe { session.canAddInput(input) }.as_bool() {
            return Err(Error::Format);
        }
        unsafe {
            session.addInput(input);
        }
        if !unsafe { session.canAddOutput(output) }.as_bool() {
            return Err(Error::Format);
        }
        unsafe {
            session.addOutput(output);
        }
        let number = CFNumber::new_i32(NV12 as i32);
        let value: &CFType = number.as_ref();
        let dictionary =
            CFDictionary::from_slices(&[unsafe { &*kCVPixelBufferPixelFormatTypeKey }], &[value]);
        // NSDictionary/CFDictionary and NSNumber/CFNumber are toll-free bridged.
        let object = unsafe { &*CFRetained::as_ptr(&dictionary).as_ptr().cast::<AnyObject>() };
        unsafe {
            output.setVideoSettings(object);
            // Keep the SDK's late-frame queue at one even for originals. In
            // ordered mode every reported drop is terminal, never a silent
            // substitution or an unbounded SDK backlog.
            output.setAlwaysDiscardsLateVideoFrames(true.into());
        }
        let device = self.device.as_ref().unwrap();
        if !unsafe { device.lockForConfiguration(ptr::null_mut()) }.as_bool() {
            return Err(Error::Busy);
        }
        self.locked = true;
        unsafe {
            device.setActiveFormat(self.format.as_ref().unwrap());
            device.setActiveVideoMinFrameDuration(layout.period);
            device.setActiveVideoMaxFrameDuration(layout.period);
        }
        #[cfg(target_os = "ios")]
        {
            let connection =
                unsafe { output.connectionWithMediaType(AVMediaTypeVideo) }.ok_or(Error::Format)?;
            super::ios::configure_connection(&connection, self.orientation)?;
            self.connection = Some(connection);
        }
        // Keep the configuration lock until after actual session retirement:
        // exact format/rate are required, including during macOS auto-config.
        self.dispatch = Some(DispatchQueue::new("dev.localtake.camera.samples", None));
        #[cfg(target_os = "ios")]
        let connection = self
            .connection
            .as_deref()
            .map_or(0, |c| ptr::from_ref(c) as usize);
        #[cfg(target_os = "macos")]
        let connection = 0;
        self.delegate = Some(Delegate::new(
            callback,
            layout,
            output,
            self.clock.clone(),
            connection,
            #[cfg(target_os = "ios")]
            self.orientation,
        ));
        // On supported Darwin targets dispatch_queue_t is an Objective-C
        // dispatch object. Borrow it with @ encoding for this SDK message;
        // dispatch2's optional objc2 feature is deliberately not enabled.
        let queue = self
            .dispatch
            .as_deref()
            .map(|queue| unsafe { &*ptr::from_ref(queue).cast::<AnyObject>() });
        unsafe {
            output.setSampleBufferDelegate(Some(&self.delegate.as_ref().unwrap()), queue);
            session.commitConfiguration();
        }
        self.configuring = false;
        self.check_inner()
    }
    fn check_inner(&self) -> Result<()> {
        if !authorized() {
            return Err(Error::Permission);
        }
        let device = self.device.as_ref().ok_or(Error::State)?;
        let expected = self.format.as_ref().ok_or(Error::State)?;
        let layout = self.layout.ok_or(Error::State)?;
        if uid(device)? != self.id
            || !unsafe { device.isConnected() }.as_bool()
            || suspended(device)
        {
            return Err(Error::Changed);
        }
        let active = unsafe { device.activeFormat() };
        if !ptr::eq(&*active, &**expected)
            || unsafe { device.activeVideoMinFrameDuration() }.compare(layout.period)
                != Ok(Ordering::Equal)
            || unsafe { device.activeVideoMaxFrameDuration() }.compare(layout.period)
                != Ok(Ordering::Equal)
        {
            return Err(Error::Changed);
        }
        let session = self.session.as_ref().ok_or(Error::State)?;
        #[cfg(target_os = "ios")]
        {
            super::super::ios::check_session(&**session)?;
            super::ios::check_connection(
                self.output.as_deref().ok_or(Error::State)?,
                self.connection.as_deref().ok_or(Error::State)?,
                self.orientation,
            )?;
        }
        if self.started {
            let clock = self
                .clock
                .lock()
                .map_err(|_| Error::State)?
                .clone()
                .ok_or(Error::Time)?;
            clock.check(session)?;
        }
        // iOS checks isInterrupted above; macOS checks device suspension.
        if self.started && !unsafe { session.isRunning() }.as_bool() {
            return Err(Error::Changed);
        }
        Ok(())
    }
}
impl Registration for Native {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        autoreleasepool(|_| self.prepare_inner(id, layout, callback))
    }
    fn check(&mut self) -> Result<()> {
        autoreleasepool(|_| self.check_inner())
    }
    fn start(&mut self) -> Result<()> {
        autoreleasepool(|_| {
            self.check_inner()?;
            self.started = true;
            unsafe {
                self.session.as_ref().ok_or(Error::State)?.startRunning();
            }
            let clock = super::native_clock::Clock::new(
                self.session.as_ref().ok_or(Error::State)?,
                self.origin.ok_or(Error::Time)?,
            )?;
            *self.clock.lock().map_err(|_| Error::State)? = Some(clock);
            self.check_inner()
        })
    }
    fn stop(&mut self) -> Result<()> {
        autoreleasepool(|_| {
            if let Some(session) = &self.session {
                if self.configuring {
                    unsafe {
                        session.commitConfiguration();
                    }
                    self.configuring = false;
                }
                // Public SDK method synchronously waits for the stopped session.
                unsafe {
                    session.stopRunning();
                }
                if unsafe { session.isRunning() }.as_bool() {
                    return Err(Error::State);
                }
            }
            Ok(())
        })
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        if let Some(output) = &self.output {
            unsafe {
                output.setSampleBufferDelegate(None, None);
            }
        }
        // Called only on the source owner, never on this serial callback queue.
        if let Some(dispatch) = &self.dispatch {
            dispatch.exec_sync(|| {});
        }
        if self.locked {
            unsafe {
                self.device
                    .as_ref()
                    .ok_or(Error::State)?
                    .unlockForConfiguration();
            }
            self.locked = false;
        }
        self.delegate.take();
        #[cfg(target_os = "ios")]
        self.connection.take();
        self.clock.lock().map_err(|_| Error::State)?.take();
        self.output.take();
        self.input.take();
        self.session.take();
        self.format.take();
        self.device.take();
        self.dispatch.take();
        Ok(())
    }
}

unsafe fn copy_image(sample: Handle, layout: Layout, out: &mut [u8]) -> Result<Color> {
    let pixel = unsafe { CMSampleBufferGetImageBuffer(sample) };
    if pixel.is_null()
        || unsafe { CVPixelBufferGetPixelFormatType(pixel) } != NV12
        || unsafe { CVPixelBufferGetPlaneCount(pixel) } != 2
        || unsafe { CVPixelBufferGetWidth(pixel) } != layout.width
        || unsafe { CVPixelBufferGetHeight(pixel) } != layout.height
        || unsafe { CVPixelBufferGetWidthOfPlane(pixel, 0) } != layout.width
        || unsafe { CVPixelBufferGetHeightOfPlane(pixel, 0) } != layout.height
        || unsafe { CVPixelBufferGetWidthOfPlane(pixel, 1) } != layout.width / 2
        || unsafe { CVPixelBufferGetHeightOfPlane(pixel, 1) } != layout.height / 2
    {
        return Err(Error::Format);
    }
    let code = unsafe { CVPixelBufferLockBaseAddress(pixel, 1) };
    if code != 0 {
        return Err(Error::Platform("Mac-Kamerabild sperren", code));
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
    let (size, ys, uvs, y, uv) = unsafe {
        (
            CVPixelBufferGetDataSize(pixel),
            CVPixelBufferGetBytesPerRowOfPlane(pixel, 0),
            CVPixelBufferGetBytesPerRowOfPlane(pixel, 1),
            CVPixelBufferGetBaseAddressOfPlane(pixel, 0).cast::<u8>(),
            CVPixelBufferGetBaseAddressOfPlane(pixel, 1).cast::<u8>(),
        )
    };
    let (yn, uvn) = layout.extents(size, ys, uvs)?;
    if y.is_null() || uv.is_null() {
        return Err(Error::Format);
    }
    unsafe {
        layout.copy(
            std::slice::from_raw_parts(y, yn),
            ys,
            std::slice::from_raw_parts(uv, uvn),
            uvs,
            out,
        )
    }?;
    // Read this exact pixel's attachments while its sample/lock are alive.
    // Only the copied enum leaves the callback, alongside these owned bytes.
    let color = unsafe { super::color::native(pixel) };
    let code = unsafe { CVPixelBufferUnlockBaseAddress(pixel, 1) };
    lock.active = false;
    if code != 0 {
        return Err(Error::Platform("Mac-Kamerabild entsperren", code));
    }
    Ok(color)
}
