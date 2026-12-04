//! Asynchronous MF capture. Only a Camera obtained by explicit selection reaches
//! this module. No device enumeration, default-device fallback or rescaling.
use super::{Color, Control, DeviceClock, Error, Result, Timeline, Transfer};
use ::windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{HRESULT, Interface, PCWSTR, Ref, implement},
};
use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

#[path = "windows_dshow.rs"]
mod dshow;

/// Outside a take: no picture for this long ends the capture for a reopen.
const STALL_AFTER_PICTURE: Duration = Duration::from_secs(4);
/// A webcam needs up to about a second to its first picture; be generous.
const STALL_BEFORE_PICTURE: Duration = Duration::from_secs(10);

fn native<T>(step: &'static str, value: ::windows::core::Result<T>) -> Result<T> {
    value.map_err(|e| Error::Platform(step, e.code().0))
}
struct Runtime {
    mf: bool,
    _owner: PhantomData<Rc<()>>,
}
impl Runtime {
    fn new() -> Result<Self> {
        native(
            "Kamera-COM",
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok(),
        )?;
        let mut runtime = Self {
            mf: false,
            _owner: PhantomData,
        };
        native("Kamera-Media-Foundation", unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)
        })?;
        runtime.mf = true;
        Ok(runtime)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        if self.mf {
            let _ = unsafe { MFShutdown() };
        }
        unsafe { CoUninitialize() };
    }
}
struct Device(IMFMediaSource);
impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Shutdown() };
    }
}
struct Slot {
    // Ok(None): the startup stream tick without a picture; request again.
    value: Option<Result<Option<(u64, Vec<u8>)>>>,
    accepting: bool,
    flushed: bool,
    samples: u64,
}
struct CallbackState {
    slot: Mutex<Slot>,
    flushed: Condvar,
    control: Control,
    bytes: usize,
    width: u32,
}
#[implement(IMFSourceReaderCallback)]
struct Callback(Arc<CallbackState>);

fn copy(sample: &IMFSample, bytes: usize, width: u32, first: bool) -> Result<(u64, Vec<u8>)> {
    let time = native("Kamera-Gerätezeit", unsafe {
        sample.GetUINT64(&MFSampleExtension_DeviceTimestamp)
    })?;
    if !first && unsafe { sample.GetUINT32(&MFSampleExtension_Discontinuity) }.unwrap_or(0) != 0 {
        return Err(Error::Timestamp);
    }
    // Avoid ConvertToContiguousBuffer's potentially large implicit allocation.
    if native("Kamera-Bildpufferanzahl", unsafe {
        sample.GetBufferCount()
    })? != 1
    {
        return Err(Error::Input);
    }
    let buffer = native("Kamera-Bildpuffer", unsafe { sample.GetBufferByIndex(0) })?;
    let mut output = vec![0; bytes];
    if let Ok(planar) = buffer.cast::<IMF2DBuffer>() {
        if native("Kamera-Bildlänge", unsafe { planar.GetContiguousLength() })? as usize != bytes {
            return Err(Error::Input);
        }
        native("Kamera-NV12-Kopie", unsafe {
            planar.ContiguousCopyTo(&mut output)
        })?;
    } else {
        // A plain buffer must be exactly tight NV12. Padding/negative strides
        // require IMF2DBuffer's specified contiguous conversion.
        let length = native("Kamera-Bildlänge", unsafe { buffer.GetCurrentLength() })?;
        if length as usize != bytes || width == 0 {
            return Err(Error::Input);
        }
        let mut pointer = std::ptr::null_mut();
        let mut current = 0;
        native("Kamera-Bild sperren", unsafe {
            buffer.Lock(&mut pointer, None, Some(&mut current))
        })?;
        struct Unlock<'a>(&'a IMFMediaBuffer);
        impl Drop for Unlock<'_> {
            fn drop(&mut self) {
                let _ = unsafe { self.0.Unlock() };
            }
        }
        let _unlock = Unlock(&buffer);
        if pointer.is_null() || current as usize != bytes {
            return Err(Error::Input);
        }
        output.copy_from_slice(unsafe { std::slice::from_raw_parts(pointer, bytes) });
    }
    Ok((time, output))
}
#[allow(non_snake_case)]
impl IMFSourceReaderCallback_Impl for Callback_Impl {
    fn OnReadSample(
        &self,
        status: HRESULT,
        _stream: u32,
        flags: u32,
        _time: i64,
        sample: Ref<IMFSample>,
    ) -> ::windows::core::Result<()> {
        let mut slot = self.0.slot.lock().unwrap();
        if !slot.accepting {
            return Ok(());
        }
        let tick = flags == MF_SOURCE_READERF_STREAMTICK.0 as u32 && sample.as_ref().is_none();
        let result = if status.is_err() {
            Err(Error::Platform("Kamera-Bild", status.0))
        } else if tick && slot.samples == 0 {
            // Webcams such as the Logitech BRIO announce the stream start with
            // a tick before the first picture. A later gap stays an error.
            Ok(None)
        } else if flags != 0 {
            Err(Error::Timestamp)
        } else {
            sample
                .as_ref()
                .ok_or(Error::Input)
                .and_then(|s| copy(s, self.0.bytes, self.0.width, slot.samples == 0))
                .map(Some)
        };
        // One ReadSample outstanding, one callback result; never overwrite an
        // unconsumed frame or accumulate an unbounded callback queue.
        slot.value = Some(if slot.value.is_some() {
            Err(Error::Input)
        } else {
            result
        });
        if !tick {
            slot.samples += 1;
        }
        drop(slot);
        self.0.control.wake();
        Ok(())
    }
    fn OnFlush(&self, _stream: u32) -> ::windows::core::Result<()> {
        self.0.slot.lock().unwrap().flushed = true;
        self.0.flushed.notify_all();
        self.0.control.wake();
        Ok(())
    }
    fn OnEvent(&self, _stream: u32, event: Ref<IMFMediaEvent>) -> ::windows::core::Result<()> {
        if let Some(event) = event.as_ref() {
            if let Ok(status) = unsafe { event.GetStatus() } {
                if status.is_err() {
                    let mut slot = self.0.slot.lock().unwrap();
                    if slot.accepting {
                        slot.value = Some(Err(Error::Platform("Kameraereignis", status.0)));
                    }
                    drop(slot);
                    self.0.control.wake();
                }
            }
        }
        Ok(())
    }
}
fn attributes(count: u32) -> Result<IMFAttributes> {
    let mut attributes = None;
    native("Kameraattribute", unsafe {
        MFCreateAttributes(&mut attributes, count)
    })?;
    attributes.ok_or(Error::Input)
}
impl Color {
    /// Both capture and decoded display use exactly the same contract. Matrix
    /// and range must be stated. Primaries and transfer must be BT.709/sRGB;
    /// when a driver leaves them unset or "unknown" (UVC webcams such as the
    /// Logitech BRIO state only matrix and range), the SDR webcam standard
    /// BT.709 is assumed. Explicit other values (BT.2020, HDR, ...) stay unsupported.
    pub(crate) fn from_media_type(format: &IMFMediaType) -> Self {
        match unsafe { format.GetUINT32(&MF_MT_VIDEO_PRIMARIES) }.ok() {
            None => {}
            Some(p) if p == MFVideoPrimaries_BT709.0 as u32 || p == MFVideoPrimaries_Unknown.0 as u32 => {}
            Some(_) => return Self::Unknown,
        }
        let transfer = match unsafe { format.GetUINT32(&MF_MT_TRANSFER_FUNCTION) }.ok() {
            None => Transfer::Bt709,
            Some(t) if t == MFVideoTransFunc_Unknown.0 as u32 => Transfer::Bt709,
            Some(t) if t == MFVideoTransFunc_709.0 as u32 => Transfer::Bt709,
            Some(t) if t == MFVideoTransFunc_sRGB.0 as u32 => Transfer::Srgb,
            _ => return Self::Unknown,
        };
        let matrix = unsafe { format.GetUINT32(&MF_MT_YUV_MATRIX) }.ok();
        let range = unsafe { format.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE) }.ok();
        match (matrix, range) {
            (Some(m), Some(r))
                if m == MFVideoTransferMatrix_BT601.0 as u32
                    && r == MFNominalRange_16_235.0 as u32 =>
            {
                Self::Bt601Limited(transfer)
            }
            (Some(m), Some(r))
                if m == MFVideoTransferMatrix_BT601.0 as u32
                    && r == MFNominalRange_0_255.0 as u32 =>
            {
                Self::Bt601Full(transfer)
            }
            (Some(m), Some(r))
                if m == MFVideoTransferMatrix_BT709.0 as u32
                    && r == MFNominalRange_16_235.0 as u32 =>
            {
                Self::Bt709Limited(transfer)
            }
            (Some(m), Some(r))
                if m == MFVideoTransferMatrix_BT709.0 as u32
                    && r == MFNominalRange_0_255.0 as u32 =>
            {
                Self::Bt709Full(transfer)
            }
            _ => Self::Unknown,
        }
    }
}

/// Native subtypes in order of preference for an exact size/rate. NV12 is used
/// directly; YUY2 and MJPEG (most webcams offer 1080p30 only as MJPEG over
/// USB 2) are decoded/converted to NV12 by the source reader, never rescaled.
fn subtype_rank(subtype: ::windows::core::GUID) -> Option<usize> {
    [MFVideoFormat_NV12, MFVideoFormat_YUY2, MFVideoFormat_MJPG]
        .iter()
        .position(|s| *s == subtype)
}
/// Color of a converted NV12 output. The converter usually states it; else
/// the native type's statement; else the format's convention (JPEG is full
/// range BT.601, YUY2 webcams are limited range BT.601).
fn converted_color(actual: &IMFMediaType, native: &IMFMediaType, rank: usize) -> Color {
    match Color::from_media_type(actual) {
        Color::Unknown => match Color::from_media_type(native) {
            Color::Unknown if rank == 2 => Color::Bt601Full(Transfer::Bt709),
            Color::Unknown => Color::Bt601Limited(Transfer::Bt709),
            color => color,
        },
        color => color,
    }
}
fn configure(reader: &IMFSourceReader, control: &Control) -> Result<Color> {
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let settings = control.settings;
    let size = (u64::from(settings.width) << 32) | u64::from(settings.height);
    let mut found: Option<(usize, IMFMediaType)> = None;
    // Webcams list several hundred native types (the BRIO 4K: 339, its NV12
    // 1080p30 at index 325); search all of them, bounded.
    for index in 0..4096 {
        let Ok(format) = (unsafe { reader.GetNativeMediaType(stream, index) }) else {
            break;
        };
        let rate = unsafe { format.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap_or(0);
        let num = rate >> 32;
        let den = rate as u32;
        let Some(rank) = unsafe { format.GetGUID(&MF_MT_SUBTYPE) }
            .ok()
            .and_then(subtype_rank)
        else {
            continue;
        };
        // MJPEG types often leave the interlace mode unset; treat that as progressive.
        let progressive = match unsafe { format.GetUINT32(&MF_MT_INTERLACE_MODE) }.ok() {
            Some(mode) => mode == MFVideoInterlace_Progressive.0 as u32,
            None => rank == 2,
        };
        if unsafe { format.GetUINT64(&MF_MT_FRAME_SIZE) }.ok() == Some(size)
            && den != 0
            && num * u64::from(settings.rate_den) == u64::from(settings.rate_num) * u64::from(den)
            && progressive
            && found.as_ref().is_none_or(|(best, _)| rank < *best)
        {
            found = Some((rank, format));
            if rank == 0 {
                break;
            }
        }
    }
    let (rank, format) = found.ok_or(Error::Input)?;
    native("Kamera-Streamwahl", unsafe {
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
    })?;
    native("Kamera-Videostream", unsafe {
        reader.SetStreamSelection(stream, true)
    })?;
    if rank == 0 {
        native("Kamera-Formatwahl", unsafe {
            reader.SetCurrentMediaType(stream, None, &format)
        })?;
    } else {
        // Fix the exact native mode first, then ask the reader for NV12 of
        // the same size and rate; it inserts only the decoder/converter.
        let ex = native("Kamera-Leser (erweitert)", reader.cast::<IMFSourceReaderEx>())?;
        native("Kamera-Quellformat", unsafe {
            ex.SetNativeMediaType(stream, &format)
        })?;
        let output = native("Kamera-Zielformat", unsafe { MFCreateMediaType() })?;
        native("Kamera-Zielformat", unsafe {
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
        })?;
        native("Kamera-Zielformat", unsafe {
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
        })?;
        for key in [MF_MT_FRAME_SIZE, MF_MT_FRAME_RATE] {
            let value = native("Kamera-Zielformat", unsafe { format.GetUINT64(&key) })?;
            native("Kamera-Zielformat", unsafe { output.SetUINT64(&key, value) })?;
        }
        native("Kamera-Zielformat", unsafe {
            output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
        })?;
        native("Kamera-Formatwandlung", unsafe {
            reader.SetCurrentMediaType(stream, None, &output)
        })?;
    }
    let actual = native("Tatsächliches Kameraformat", unsafe {
        reader.GetCurrentMediaType(stream)
    })?;
    for key in [MF_MT_FRAME_SIZE, MF_MT_FRAME_RATE] {
        if unsafe { actual.GetUINT64(&key) }.ok() != unsafe { format.GetUINT64(&key) }.ok() {
            return Err(Error::Input);
        }
    }
    if unsafe { actual.GetGUID(&MF_MT_SUBTYPE) }.ok() != Some(MFVideoFormat_NV12) {
        return Err(Error::Input);
    }
    // Plain buffers are accepted only for this exact default row width. A
    // driver with other packing must expose IMF2DBuffer (checked per sample).
    if unsafe { actual.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
        .ok()
        .is_some_and(|s| s != settings.width)
    {
        return Err(Error::Input);
    }
    Ok(if rank == 0 {
        Color::from_media_type(&actual)
    } else {
        converted_color(&actual, &format, rank)
    })
}
pub(super) fn run(id: &str, control: Control) -> Result<()> {
    let _runtime = Runtime::new()?;
    if control.stopped() {
        return Ok(());
    }
    let device_attributes = attributes(2)?;
    let device_id = id;
    let id = id.encode_utf16().chain([0]).collect::<Vec<_>>();
    native("Kamera-Quellenart", unsafe {
        device_attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )
    })?;
    native("Kameraauswahl", unsafe {
        device_attributes.SetString(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            PCWSTR(id.as_ptr()),
        )
    })?;
    let source = match unsafe { MFCreateDeviceSource(&device_attributes) } {
        Ok(source) => Device(source),
        // Capture cards registered only as video capture devices: Media
        // Foundation cannot describe them; DirectShow can (same contract).
        Err(e) if e.code().0 == dshow::MF_E_INVALIDMEDIATYPE => {
            return dshow::run(device_id, control);
        }
        Err(e) => return Err(Error::Platform("Freigegebene Kamera öffnen", e.code().0)),
    };
    let callback = Arc::new(CallbackState {
        slot: Mutex::new(Slot {
            value: None,
            accepting: true,
            flushed: false,
            samples: 0,
        }),
        flushed: Condvar::new(),
        control: control.clone(),
        bytes: control.settings.frame_bytes().map_err(|_| Error::Input)?,
        width: control.settings.width,
    });
    let callback_interface: IMFSourceReaderCallback = Callback(callback.clone()).into();
    let reader_attributes = attributes(2)?;
    native("Asynchroner Kameraleser", unsafe {
        reader_attributes.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback_interface)
    })?;
    // A direct NV12 mode passes through untouched. Cameras without one get
    // only the MJPEG/YUY2 → NV12 decoder/converter (configure); no rescaling.
    native("Kamera-Formatwandlung", unsafe {
        reader_attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)
    })?;
    let reader = native("Kameraleser", unsafe {
        MFCreateSourceReaderFromMediaSource(&source.0, &reader_attributes)
    })?;
    let color = configure(&reader, &control)?;
    control.prepared();
    let result = (|| {
        // Stream from preparation on. Media Foundation starts the device only
        // with the first ReadSample, and a webcam needs up to about a second
        // to its first picture: started at the shared start time, the first
        // second of every take was missing and the track partial (Brio,
        // TASK-0218 30.11.). Pictures before the start are read and dropped;
        // the Timeline ignores everything before the start time.
        let before = Instant::now();
        let qpc = unsafe { MFGetSystemTime() };
        let clock = DeviceClock::new(control.plan.origin(), before, qpc, Instant::now())?;
        let mut timeline = None;
        // Outside a take a capture that stops delivering (capture card signal
        // blip, driver stall) ends with a timeout, so the room owner reopens
        // it like "Kamera aus/an" (Paul, 02.12.: AMBOSS stayed without a
        // picture until toggled). A take keeps its own strict gap rules.
        let mut recording = false;
        let mut last_picture: Option<Instant> = None;
        let opened = Instant::now();
        while !control.stopped() {
            if !recording {
                let stalled = match last_picture {
                    Some(at) => at.elapsed() > STALL_AFTER_PICTURE,
                    None => opened.elapsed() > STALL_BEFORE_PICTURE,
                };
                if stalled {
                    return Err(Error::Timeout);
                }
            }
            if timeline.is_none() {
                if let Some(start) = control.take_capture() {
                    let mut next = match start {
                        super::CaptureStart::Recording(start) => {
                            recording = true;
                            Timeline::new(&start, control.settings)?
                        }
                        super::CaptureStart::Live(start_us) => {
                            Timeline::live(start_us, control.settings)?
                        }
                    };
                    next.set_color(color);
                    timeline = Some(next);
                }
            }
            native("Kamera-Bild anfordern", unsafe {
                reader.ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    None,
                    None,
                    None,
                    None,
                )
            })?;
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let generation = control.generation();
                if let Some(value) = callback.slot.lock().unwrap().value.take() {
                    let Some((time, bytes)) = value? else {
                        break;
                    };
                    last_picture = Some(Instant::now());
                    if let Some(timeline) = timeline.as_mut() {
                        let now_us = u64::try_from(control.plan.origin().elapsed().as_micros())
                            .map_err(|_| Error::Timestamp)?;
                        timeline.push(&control, clock.local_us(time, now_us)?, bytes)?;
                    }
                    break;
                }
                if !control.wait_event(generation, deadline)? {
                    break;
                }
            }
        }
        timeline.map_or(Ok(()), |mut t| t.finish(&control))
    })();
    // Synchronize with a callback already copying, suppress all later data, then
    // cancel pending requests. Device::Drop always calls Shutdown, including
    // errors during configure; no source is detached from its owner thread.
    {
        let mut slot = callback.slot.lock().unwrap();
        slot.accepting = false;
        slot.value.take();
    }
    let flushed = native("Kameraanforderungen abbrechen", unsafe {
        reader.Flush(MF_SOURCE_READER_ALL_STREAMS.0 as u32)
    })
    .and_then(|_| {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut slot = callback.slot.lock().unwrap();
        while !slot.flushed {
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Timeout);
            }
            slot = callback
                .flushed
                .wait_timeout(slot, deadline - now)
                .unwrap()
                .0;
        }
        Ok(())
    });
    drop(reader);
    drop(source);
    result.and(flushed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_color_requires_explicit_supported_matrix_range_primaries_and_transfer() {
        let _runtime = Runtime::new().unwrap();
        let media = unsafe { MFCreateMediaType() }.unwrap();
        assert_eq!(Color::from_media_type(&media), Color::Unknown);
        unsafe { media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32) }
            .unwrap();
        assert_eq!(Color::from_media_type(&media), Color::Unknown);
        unsafe { media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32) }
            .unwrap();
        // Matrix and range stated, primaries/transfer unset: SDR webcam default.
        assert_eq!(Color::from_media_type(&media), Color::Bt709Limited(Transfer::Bt709));
        unsafe { media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_Unknown.0 as u32) }
            .unwrap();
        unsafe { media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_Unknown.0 as u32) }
            .unwrap();
        assert_eq!(Color::from_media_type(&media), Color::Bt709Limited(Transfer::Bt709));
        unsafe { media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32) }
            .unwrap();
        unsafe { media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32) }
            .unwrap();
        assert_eq!(
            Color::from_media_type(&media),
            Color::Bt709Limited(Transfer::Bt709)
        );
        unsafe { media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_0_255.0 as u32) }
            .unwrap();
        assert_eq!(
            Color::from_media_type(&media),
            Color::Bt709Full(Transfer::Bt709)
        );
        unsafe { media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601.0 as u32) }
            .unwrap();
        assert_eq!(
            Color::from_media_type(&media),
            Color::Bt601Full(Transfer::Bt709)
        );
        unsafe { media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32) }
            .unwrap();
        assert_eq!(
            Color::from_media_type(&media),
            Color::Bt601Limited(Transfer::Bt709)
        );
        unsafe { media.SetUINT32(&MF_MT_YUV_MATRIX, 999) }.unwrap();
        assert_eq!(Color::from_media_type(&media), Color::Unknown);
        unsafe { media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32) }
            .unwrap();
        for t in [
            MFVideoTransFunc_2084,
            MFVideoTransFunc_HLG,
            MFVideoTransFunc_10,
            MFVideoTransFunc_22,
        ] {
            unsafe { media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, t.0 as u32) }.unwrap();
            assert_eq!(Color::from_media_type(&media), Color::Unknown);
        }
        unsafe { media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_sRGB.0 as u32) }
            .unwrap();
        assert_eq!(
            Color::from_media_type(&media),
            Color::Bt709Limited(Transfer::Srgb)
        );
        for p in [
            MFVideoPrimaries_BT2020,
            MFVideoPrimaries_SMPTE170M,
            MFVideoPrimaries_BT470_2_SysBG,
        ] {
            unsafe { media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, p.0 as u32) }.unwrap();
            assert_eq!(Color::from_media_type(&media), Color::Unknown);
        }
        unsafe { media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32) }
            .unwrap();
        unsafe { media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, 999) }.unwrap();
        assert_eq!(Color::from_media_type(&media), Color::Unknown);
    }
    fn sample(bytes: u32, time: Option<u64>) -> IMFSample {
        let sample = unsafe { MFCreateSample() }.unwrap();
        let buffer = unsafe { MFCreateMemoryBuffer(bytes) }.unwrap();
        // MF allocates uninitialized storage. Populate the synthetic frame
        // before claiming a current length or reading it in the callback test.
        let mut pointer = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut pointer, None, None) }.unwrap();
        assert!(!pointer.is_null());
        unsafe { std::slice::from_raw_parts_mut(pointer, bytes as usize) }.fill(128);
        unsafe { buffer.Unlock() }.unwrap();
        unsafe { buffer.SetCurrentLength(bytes) }.unwrap();
        unsafe { sample.AddBuffer(&buffer) }.unwrap();
        if let Some(time) = time {
            unsafe { sample.SetUINT64(&MFSampleExtension_DeviceTimestamp, time) }.unwrap();
        }
        sample
    }
    #[test]
    fn actual_mf_sample_requires_driver_time_and_exact_nv12_bounds() {
        let _runtime = Runtime::new().unwrap();
        let frame = sample(384, Some(123_456_789));
        let (time, bytes) = copy(&frame, 384, 16, true).unwrap();
        assert_eq!(time, 123_456_789);
        assert_eq!(bytes.len(), 384);
        assert!(bytes.iter().all(|byte| *byte == 128));
        assert_eq!(copy(&frame, 383, 16, true), Err(Error::Input));
        assert!(matches!(
            copy(&sample(384, None), 384, 16, true),
            Err(Error::Platform("Kamera-Gerätezeit", _))
        ));
        let extra = unsafe { MFCreateMemoryBuffer(384) }.unwrap();
        unsafe { frame.AddBuffer(&extra) }.unwrap();
        assert_eq!(copy(&frame, 384, 16, true), Err(Error::Input));
    }
    #[test]
    fn initial_discontinuity_is_expected_but_a_later_one_fails() {
        let _runtime = Runtime::new().unwrap();
        let frame = sample(384, Some(123));
        unsafe { frame.SetUINT32(&MFSampleExtension_Discontinuity, 1) }.unwrap();
        assert!(copy(&frame, 384, 16, true).is_ok());
        assert_eq!(copy(&frame, 384, 16, false), Err(Error::Timestamp));
    }
}
