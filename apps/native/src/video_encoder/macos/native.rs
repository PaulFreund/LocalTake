use super::{
    Codec, Encoded, Error, MAX_PACKET, MediaTime, Result, Session, Settings, Time, copy_nv12,
    delivery, ffi::*,
};
use block2::RcBlock;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use std::{
    marker::PhantomData,
    ptr::{self, NonNull},
    rc::Rc,
};

pub(crate) type Encoder = Codec<Native>;
// block2 0.6.2 constructs plain dyn Fn blocks. Enforce safe cross-thread
// captures on the closure before erasing those auto traits in its block type.
fn output_block(f: impl Fn(i32, u32, Handle) + Send + Sync + 'static) -> RcBlock<Handler> {
    RcBlock::new(f)
}
const NV12: u32 = u32::from_be_bytes(*b"420v");
const AVC: u32 = u32::from_be_bytes(*b"avc1");
fn status(step: &'static str, value: i32) -> Result<()> {
    if value == 0 {
        Ok(())
    } else {
        Err(Error::Platform(step, value))
    }
}
pub(crate) struct Retained(NonNull<std::ffi::c_void>);
impl Retained {
    /// Adopt the API's already-owned +1 output, including a partial failure.
    pub(crate) unsafe fn adopt(value: Handle) -> Option<Self> {
        NonNull::new(value).map(Self)
    }
    pub(crate) fn raw(&self) -> Handle {
        self.0.as_ptr()
    }
}
impl Drop for Retained {
    fn drop(&mut self) {
        unsafe { CFRelease(self.raw()) };
    }
}
struct SessionHandle(Retained);
impl Drop for SessionHandle {
    fn drop(&mut self) {
        unsafe { VTCompressionSessionInvalidate(self.0.raw()) };
    }
}
/// Only a retained, immutable VT output sample crosses from its callback to
/// this owner. It is never modified and is released exactly once by RAII.
struct Sample(Retained);
// SAFETY: CoreMedia's retained VT output is used immutably on one consuming
// owner after delivery; neither a Rust borrow nor a mutable buffer is shared.
unsafe impl Send for Sample {}

pub(crate) fn dictionary(
    pairs: &[(&CFString, &CFType)],
) -> CFRetained<CFDictionary<CFString, CFType>> {
    CFDictionary::from_slices(
        &pairs.iter().map(|p| p.0).collect::<Vec<_>>(),
        &pairs.iter().map(|p| p.1).collect::<Vec<_>>(),
    )
}
pub(crate) fn dict_ptr(value: &CFRetained<CFDictionary<CFString, CFType>>) -> *const CFDictionary {
    CFRetained::as_ptr(value).as_ptr().cast()
}

pub(crate) struct Native {
    session: Option<SessionHandle>,
    settings: Settings,
    screen: bool,
    live: bool,
    _owner: PhantomData<Rc<()>>,
}
impl Native {
    fn raw(&self) -> Result<Handle> {
        self.session.as_ref().map(|s| s.0.raw()).ok_or(Error::State)
    }
    fn create(settings: Settings) -> Result<Self> {
        Self::create_for(settings, false, false)
    }
    /// Room live: Constrained Baseline, as negotiated (profile-level-id 42e0xx)
    /// and required by the live core. Plain Baseline (`42 00 xx`, VideoToolbox's
    /// Baseline_AutoLevel) was refused, so the Mac sent no picture (27.11.).
    /// Originals keep their own profile.
    fn create_live(settings: Settings) -> Result<Self> {
        Self::create_for(settings, false, true)
    }
    #[cfg(target_os = "macos")]
    pub(super) fn create_screen(settings: Settings) -> Result<Self> {
        super::screen::validate(settings)?;
        Self::create_for(settings, true, false)
    }
    #[cfg(target_os = "macos")]
    pub(super) fn create_screen_live(settings: Settings) -> Result<Self> {
        super::screen::validate(settings)?;
        Self::create_for(settings, true, true)
    }
    #[cfg(target_os = "ios")]
    pub(super) fn create_ios_screen(settings: Settings) -> Result<Self> {
        super::ios_screen::validate(settings)?;
        Self::create_for(settings, true, false)
    }
    fn create_for(settings: Settings, screen: bool, live: bool) -> Result<Self> {
        settings.frame_bytes()?;
        #[cfg(target_os = "macos")]
        let (require_hardware, using_hardware) = unsafe {
            (
                kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
                kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
            )
        };
        // Fail before allocating or creating a session; hardware is mandatory.
        #[cfg(target_os = "ios")]
        let (require_hardware, using_hardware) = ios_hardware_encoder_keys().ok_or(Error::State)?;
        let pixel = CFNumber::new_i32(NV12 as i32);
        let width = CFNumber::new_i32(settings.width as i32);
        let height = CFNumber::new_i32(settings.height as i32);
        let spec = dictionary(&[(unsafe { &*require_hardware }, CFBoolean::new(true).as_ref())]);
        let attrs = dictionary(&[
            (
                unsafe { &*kCVPixelBufferPixelFormatTypeKey },
                pixel.as_ref(),
            ),
            (unsafe { &*kCVPixelBufferWidthKey }, width.as_ref()),
            (unsafe { &*kCVPixelBufferHeightKey }, height.as_ref()),
        ]);
        let mut raw = ptr::null_mut();
        let code = unsafe {
            VTCompressionSessionCreate(
                ptr::null(),
                settings.width as i32,
                settings.height as i32,
                AVC,
                dict_ptr(&spec),
                dict_ptr(&attrs),
                ptr::null(),
                None,
                ptr::null_mut(),
                &mut raw,
            )
        };
        let mut owner = Self {
            session: unsafe { Retained::adopt(raw) }.map(SessionHandle),
            settings,
            screen,
            live,
            _owner: PhantomData,
        };
        // This RAII owner already includes any nonnull partial session before
        // checking constructor status, property configuration or preparation.
        status("VideoToolbox-Session", code)?;
        owner.raw()?;
        let bitrate = CFNumber::new_i32(settings.bitrate as i32);
        let rate = CFNumber::new_f64(f64::from(settings.rate_num) / f64::from(settings.rate_den));
        let interval = CFNumber::new_i32(settings.rate_num.div_ceil(settings.rate_den) as i32);
        let seconds = CFNumber::new_f64(1.0);
        unsafe {
            owner.set(
                kVTCompressionPropertyKey_ProfileLevel,
                (&*if live {
                    kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel
                } else {
                    kVTProfileLevel_H264_Baseline_AutoLevel
                })
                    .as_ref(),
            )?;
            owner.set(
                kVTCompressionPropertyKey_AllowFrameReordering,
                CFBoolean::new(false).as_ref(),
            )?;
            owner.set(
                kVTCompressionPropertyKey_RealTime,
                CFBoolean::new(true).as_ref(),
            )?;
            owner.set(kVTCompressionPropertyKey_AverageBitRate, bitrate.as_ref())?;
            owner.set(kVTCompressionPropertyKey_ExpectedFrameRate, rate.as_ref())?;
            owner.set(
                kVTCompressionPropertyKey_MaxKeyFrameInterval,
                interval.as_ref(),
            )?;
            owner.set(
                kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
                seconds.as_ref(),
            )?;
            owner.set(
                kVTCompressionPropertyKey_ColorPrimaries,
                (&*kCVImageBufferColorPrimaries_ITU_R_709_2).as_ref(),
            )?;
            owner.set(
                kVTCompressionPropertyKey_TransferFunction,
                (&*kCVImageBufferTransferFunction_ITU_R_709_2).as_ref(),
            )?;
            owner.set(
                kVTCompressionPropertyKey_YCbCrMatrix,
                (&*kCVImageBufferYCbCrMatrix_ITU_R_709_2).as_ref(),
            )?;
        }
        status("VideoToolbox vorbereiten", unsafe {
            VTCompressionSessionPrepareToEncodeFrames(owner.raw()?)
        })?;
        let mut value = ptr::null();
        let copied =
            unsafe { VTSessionCopyProperty(owner.raw()?, using_hardware, ptr::null(), &mut value) };
        let value = unsafe { Retained::adopt(value.cast_mut().cast()) };
        status("VideoToolbox-Hardwarebeleg", copied)?;
        let hardware = value.as_ref().is_some_and(|value| {
            unsafe { &*value.raw().cast::<CFType>() }
                .downcast_ref::<CFBoolean>()
                .is_some_and(CFBoolean::as_bool)
        });
        if !hardware {
            return Err(Error::State);
        }
        Ok(owner)
    }
    fn set(&mut self, key: *const CFString, value: &CFType) -> Result<()> {
        status("VideoToolbox-Eigenschaft", unsafe {
            VTSessionSetProperty(self.raw()?, key, value)
        })
    }
    fn pixel(&self, bytes: &[u8]) -> Result<Retained> {
        let pool = unsafe { VTCompressionSessionGetPixelBufferPool(self.raw()?) };
        if pool.is_null() {
            return Err(Error::State);
        }
        let threshold = CFNumber::new_i32(3);
        let attrs = dictionary(&[(
            unsafe { &*kCVPixelBufferPoolAllocationThresholdKey },
            threshold.as_ref(),
        )]);
        let mut raw = ptr::null_mut();
        let code = unsafe {
            CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(
                ptr::null(),
                pool,
                dict_ptr(&attrs),
                &mut raw,
            )
        };
        let pixel = unsafe { Retained::adopt(raw) };
        status("VideoToolbox-NV12-Pool", code)?;
        let pixel = pixel.ok_or(Error::State)?;
        let (width, height) = (self.settings.width as usize, self.settings.height as usize);
        unsafe {
            if CVPixelBufferGetWidth(raw) != width
                || CVPixelBufferGetHeight(raw) != height
                || CVPixelBufferGetPixelFormatType(raw) != NV12
                || CVPixelBufferGetPlaneCount(raw) != 2
                || CVPixelBufferGetWidthOfPlane(raw, 0) != width
                || CVPixelBufferGetHeightOfPlane(raw, 0) != height
                || CVPixelBufferGetWidthOfPlane(raw, 1) != width / 2
                || CVPixelBufferGetHeightOfPlane(raw, 1) != height / 2
            {
                return Err(Error::Input);
            }
        }
        status("VideoToolbox-NV12 sperren", unsafe {
            CVPixelBufferLockBaseAddress(raw, 0)
        })?;
        struct Lock<'a> {
            pixel: &'a Retained,
            active: bool,
        }
        impl Drop for Lock<'_> {
            fn drop(&mut self) {
                if self.active {
                    let _ = unsafe { CVPixelBufferUnlockBaseAddress(self.pixel.raw(), 0) };
                }
            }
        }
        let mut lock = Lock {
            pixel: &pixel,
            active: true,
        };
        let (data_size, ys, uvs, y, uv) = unsafe {
            (
                CVPixelBufferGetDataSize(raw),
                CVPixelBufferGetBytesPerRowOfPlane(raw, 0),
                CVPixelBufferGetBytesPerRowOfPlane(raw, 1),
                CVPixelBufferGetBaseAddressOfPlane(raw, 0).cast::<u8>(),
                CVPixelBufferGetBaseAddressOfPlane(raw, 1).cast::<u8>(),
            )
        };
        let span = |stride: usize, rows: usize| stride.checked_mul(rows - 1)?.checked_add(width);
        let (yn, uvn) = (
            span(ys, height).ok_or(Error::Limit)?,
            span(uvs, height / 2).ok_or(Error::Limit)?,
        );
        if y.is_null()
            || uv.is_null()
            || data_size > 2 * MAX_PACKET
            || yn > data_size
            || uvn > data_size
            || ys < width
            || uvs < width
            || ys > width + 4096
            || uvs > width + 4096
        {
            return Err(Error::Input);
        }
        let (ye, uve) = (
            (y as usize).checked_add(yn).ok_or(Error::Limit)?,
            (uv as usize).checked_add(uvn).ok_or(Error::Limit)?,
        );
        if !(ye <= uv as usize || uve <= y as usize) {
            return Err(Error::Input);
        }
        unsafe {
            // SDK plane regions are exclusively owned and locked. Initialize
            // padding before creating Rust byte slices; never read stale data.
            ptr::write_bytes(y, 0, yn);
            ptr::write_bytes(uv, 0, uvn);
            copy_nv12(
                self.settings,
                bytes,
                std::slice::from_raw_parts_mut(y, yn),
                ys,
                std::slice::from_raw_parts_mut(uv, uvn),
                uvs,
            )?;
        }
        lock.active = false;
        status("VideoToolbox-NV12 entsperren", unsafe {
            CVPixelBufferUnlockBaseAddress(raw, 0)
        })?;
        drop(lock);
        unsafe {
            CVBufferSetAttachment(
                raw,
                kCVImageBufferColorPrimariesKey,
                (&*kCVImageBufferColorPrimaries_ITU_R_709_2).as_ref(),
                1,
            );
            CVBufferSetAttachment(
                raw,
                kCVImageBufferTransferFunctionKey,
                (&*kCVImageBufferTransferFunction_ITU_R_709_2).as_ref(),
                1,
            );
            CVBufferSetAttachment(
                raw,
                kCVImageBufferYCbCrMatrixKey,
                (&*kCVImageBufferYCbCrMatrix_ITU_R_709_2).as_ref(),
                1,
            );
        }
        if self.screen {
            // Progressive NV12 uses TopFieldKey. Copying each attachment gives
            // a +1 object, held until its equality and propagation are checked.
            unsafe {
                CVBufferSetAttachment(
                    raw,
                    kCVImageBufferChromaLocationTopFieldKey,
                    (&*kCVImageBufferChromaLocation_Center).as_ref(),
                    1,
                );
                for (key, expected) in [
                    (
                        kCVImageBufferColorPrimariesKey,
                        kCVImageBufferColorPrimaries_ITU_R_709_2,
                    ),
                    (
                        kCVImageBufferTransferFunctionKey,
                        kCVImageBufferTransferFunction_ITU_R_709_2,
                    ),
                    (
                        kCVImageBufferYCbCrMatrixKey,
                        kCVImageBufferYCbCrMatrix_ITU_R_709_2,
                    ),
                    (
                        kCVImageBufferChromaLocationTopFieldKey,
                        kCVImageBufferChromaLocation_Center,
                    ),
                ] {
                    let mut mode = u32::MAX;
                    let copied = Retained::adopt(
                        CVBufferCopyAttachment(raw, key, &mut mode)
                            .cast_mut()
                            .cast(),
                    )
                    .ok_or(Error::Input)?;
                    if mode != 1 || CFEqual(copied.raw(), expected.cast()) == 0 {
                        return Err(Error::Input);
                    }
                }
            }
        }
        Ok(pixel)
    }
}
impl Codec<Native> {
    pub(crate) fn new(settings: Settings) -> Result<Self> {
        Self::with_session(settings, Native::create(settings)?)
    }
    /// Room live camera (Constrained Baseline, see Native::create_live).
    pub(crate) fn new_live(settings: Settings) -> Result<Self> {
        Self::with_session(settings, Native::create_live(settings)?)
    }
    /// Live only: follow the room's rate estimate while encoding. VideoToolbox
    /// takes a new average bit rate between frames; a session reset keeps it.
    pub(crate) fn set_bitrate(&mut self, bitrate: u32) -> Result<()> {
        if self.failed || self.drained {
            return Err(Error::State);
        }
        let session = self.session.as_mut().ok_or(Error::State)?;
        let value = CFNumber::new_i32(bitrate as i32);
        unsafe { session.set(kVTCompressionPropertyKey_AverageBitRate, value.as_ref()) }?;
        session.settings.bitrate = bitrate;
        self.settings.bitrate = bitrate;
        Ok(())
    }
}
impl Session for Native {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> Result<Encoded> {
        let pixel = self.pixel(bytes)?;
        let (callback, returned) = delivery();
        let block = output_block(move |code: i32, flags: u32, raw: Handle| {
            callback.complete(code, flags, || {
                if raw.is_null() {
                    return Err(Error::Bitstream);
                }
                // The borrowed callback sample is valid only during this block.
                // Retain before returning it; extraction runs on the owner.
                let held = unsafe { CFRetain(raw) }.cast_mut();
                unsafe { Retained::adopt(held) }
                    .map(Sample)
                    .ok_or(Error::Bitstream)
            });
        });
        let properties = dictionary(&[(
            unsafe { &*kVTEncodeFrameOptionKey_ForceKeyFrame },
            CFBoolean::new(key).as_ref(),
        )]);
        let mut flags = 0;
        status("VideoToolbox-Bild", unsafe {
            VTCompressionSessionEncodeFrameWithOutputHandler(
                self.raw()?,
                pixel.raw(),
                MediaTime::from_us(time.timestamp_us),
                MediaTime::from_us(u64::from(time.duration_us)),
                dict_ptr(&properties),
                &mut flags,
                RcBlock::as_ptr(&block),
            )
        })?;
        if flags & !1 != 0 {
            return Err(Error::Bitstream);
        }
        // One frame in flight: this may block in the OS, never on the UI or
        // storage thread. Failure closes this per-frame delivery by RAII.
        status("VideoToolbox-Bild abschließen", unsafe {
            VTCompressionSessionCompleteFrames(self.raw()?, MediaTime::from_us(time.timestamp_us))
        })?;
        returned.take()?.extract()
    }
    fn complete(&mut self) -> Result<()> {
        status("VideoToolbox leeren", unsafe {
            VTCompressionSessionCompleteFrames(self.raw()?, MediaTime::default())
        })
    }
    fn reset(&mut self) -> Result<()> {
        drop(self.session.take());
        // The warm-up reset keeps the live profile (Constrained Baseline).
        *self = Self::create_for(self.settings, self.screen, self.live)?;
        Ok(())
    }
}
impl Sample {
    fn extract(self) -> Result<Encoded> {
        let sample = self.0.raw();
        if unsafe { CMSampleBufferDataIsReady(sample) } == 0
            || unsafe { CMSampleBufferGetNumSamples(sample) } != 1
        {
            return Err(Error::Bitstream);
        }
        let format = unsafe { CMSampleBufferGetFormatDescription(sample) };
        if format.is_null() || unsafe { CMFormatDescriptionGetMediaSubType(format) } != AVC {
            return Err(Error::Bitstream);
        }
        let dimensions = unsafe { CMVideoFormatDescriptionGetDimensions(format) };
        let mut parameters = Vec::with_capacity(2);
        let mut nal_width = 0;
        for index in 0..2 {
            let (mut raw, mut size, mut count) = (ptr::null(), 0usize, 0usize);
            status("VideoToolbox-SPS/PPS", unsafe {
                CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    format,
                    index,
                    &mut raw,
                    &mut size,
                    &mut count,
                    &mut nal_width,
                )
            })?;
            if raw.is_null() || size == 0 || size > 65535 || count != 2 || nal_width != 4 {
                return Err(Error::Bitstream);
            }
            // Borrowed parameter bytes remain valid under this retained sample's
            // format description. Copy now, never keep these pointers.
            parameters.push(unsafe { std::slice::from_raw_parts(raw, size) }.to_vec());
        }
        let buffer = unsafe { CMSampleBufferGetDataBuffer(sample) };
        if buffer.is_null() {
            return Err(Error::Bitstream);
        }
        let size = unsafe { CMBlockBufferGetDataLength(buffer) };
        if size == 0 || size > MAX_PACKET {
            return Err(Error::Limit);
        }
        let mut avc = vec![0; size];
        // Block buffers may be fragmented; never assume a contiguous data ptr.
        status("VideoToolbox-Ausgabekopie", unsafe {
            CMBlockBufferCopyDataBytes(buffer, 0, size, avc.as_mut_ptr().cast())
        })?;
        let pps = parameters.pop().ok_or(Error::Bitstream)?;
        let sps = parameters.pop().ok_or(Error::Bitstream)?;
        Ok(Encoded {
            pts: unsafe { CMSampleBufferGetPresentationTimeStamp(sample) },
            duration: unsafe { CMSampleBufferGetDuration(sample) },
            dts: unsafe { CMSampleBufferGetDecodeTimeStamp(sample) },
            width: dimensions.width.try_into().map_err(|_| Error::Input)?,
            height: dimensions.height.try_into().map_err(|_| Error::Input)?,
            sps,
            pps,
            nal_width,
            avc,
        })
    }
}
