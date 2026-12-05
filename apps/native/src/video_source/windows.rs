//! Asynchronous MF capture. Only a Camera obtained by explicit selection reaches
//! this module. No device enumeration, default-device fallback or rescaling.
use super::{Color, Control, DeviceClock, Error, Result, Settings, Timeline, Transfer};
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

/// Native subtypes in order of preference at the same size and cadence. NV12
/// is used directly. The reader decodes or converts YUY2 and MJPEG to NV12.
fn subtype_rank(subtype: ::windows::core::GUID) -> Option<usize> {
    [MFVideoFormat_NV12, MFVideoFormat_YUY2, MFVideoFormat_MJPG]
        .iter()
        .position(|s| *s == subtype)
}

#[derive(Clone, Copy)]
struct FrameRate {
    numerator: u32,
    denominator: u32,
}
impl FrameRate {
    const FPS_30: Self = Self {
        numerator: 30,
        denominator: 1,
    };
    const FPS_2997: Self = Self {
        numerator: 30_000,
        denominator: 1001,
    };

    fn new(numerator: u32, denominator: u32) -> Option<Self> {
        (numerator != 0 && denominator != 0).then_some(Self {
            numerator,
            denominator,
        })
    }

    fn read(media: &IMFMediaType) -> Option<Self> {
        let packed = unsafe { media.GetUINT64(&MF_MT_FRAME_RATE) }.ok()?;
        Self::new((packed >> 32) as u32, packed as u32)
    }

    fn packed(self) -> u64 {
        (u64::from(self.numerator) << 32) | u64::from(self.denominator)
    }

    fn same_ratio(self, other: Self) -> bool {
        u64::from(self.numerator) * u64::from(other.denominator)
            == u64::from(other.numerator) * u64::from(self.denominator)
    }

    fn preference(self, requested: Self) -> Option<RateMatch> {
        if self.same_ratio(requested) {
            Some(RateMatch::Exact)
        } else if requested.same_ratio(Self::FPS_30) && self.same_ratio(Self::FPS_2997) {
            Some(RateMatch::Ntsc)
        } else {
            None
        }
    }

    fn nominal_frame_us(self) -> u32 {
        (1_000_000 * u64::from(self.denominator) / u64::from(self.numerator)) as u32
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RateMatch {
    Exact,
    Ntsc,
}

struct NativeFormat {
    media: IMFMediaType,
    rate: FrameRate,
    preference: (RateMatch, usize),
}

fn frame_size(settings: Settings) -> u64 {
    (u64::from(settings.width) << 32) | u64::from(settings.height)
}

fn choose_format(
    formats: impl IntoIterator<Item = IMFMediaType>,
    settings: Settings,
) -> Option<NativeFormat> {
    let requested = FrameRate::new(settings.rate_num, settings.rate_den)?;
    let size = frame_size(settings);
    let mut found: Option<NativeFormat> = None;
    for media in formats {
        if unsafe { media.GetUINT64(&MF_MT_FRAME_SIZE) }.ok() != Some(size) {
            continue;
        }
        let Some(rate) = FrameRate::read(&media) else {
            continue;
        };
        let Some(cadence) = rate.preference(requested) else {
            continue;
        };
        let Some(subtype) = unsafe { media.GetGUID(&MF_MT_SUBTYPE) }
            .ok()
            .and_then(subtype_rank)
        else {
            continue;
        };
        // MJPEG types may omit the interlace mode. Explicit interlacing
        // stays unsupported, including on the fractional-rate fallback.
        let progressive = match unsafe { media.GetUINT32(&MF_MT_INTERLACE_MODE) }.ok() {
            Some(mode) => mode == MFVideoInterlace_Progressive.0 as u32,
            None => subtype == 2,
        };
        let preference = (cadence, subtype);
        if progressive
            && found
                .as_ref()
                .is_none_or(|best| preference < best.preference)
        {
            found = Some(NativeFormat {
                media,
                rate,
                preference,
            });
            if preference == (RateMatch::Exact, 0) {
                break;
            }
        }
    }
    found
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
fn nv12_output(settings: Settings, rate: FrameRate) -> Result<IMFMediaType> {
    let output = native("Kamera-Zielformat", unsafe { MFCreateMediaType() })?;
    native("Kamera-Zielformat", unsafe {
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
    })?;
    native("Kamera-Zielformat", unsafe {
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
    })?;
    for (attribute, value) in [
        (MF_MT_FRAME_SIZE, frame_size(settings)),
        (MF_MT_FRAME_RATE, rate.packed()),
    ] {
        native("Kamera-Zielformat", unsafe {
            output.SetUINT64(&attribute, value)
        })?;
    }
    native("Kamera-Zielformat", unsafe {
        output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
    })?;
    Ok(output)
}

fn validate_output(actual: &IMFMediaType, settings: Settings, rate: FrameRate) -> Result<()> {
    if unsafe { actual.GetUINT64(&MF_MT_FRAME_SIZE) }.ok() != Some(frame_size(settings))
        || FrameRate::read(actual).is_none_or(|actual_rate| !actual_rate.same_ratio(rate))
        || unsafe { actual.GetGUID(&MF_MT_SUBTYPE) }.ok() != Some(MFVideoFormat_NV12)
    {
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
    Ok(())
}

fn configure(reader: &IMFSourceReader, settings: Settings) -> Result<(Color, FrameRate)> {
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    // Webcams list several hundred native types (the BRIO 4K: 339, its NV12
    // 1080p30 at index 325); search all of them, bounded.
    let formats =
        (0..4096).map_while(|index| unsafe { reader.GetNativeMediaType(stream, index) }.ok());
    let selected = choose_format(formats, settings).ok_or(Error::Input)?;
    configure_selected_format(reader, stream, settings, selected)
}

fn configure_selected_format(
    reader: &IMFSourceReader,
    stream: u32,
    settings: Settings,
    selected: NativeFormat,
) -> Result<(Color, FrameRate)> {
    let NativeFormat {
        media,
        rate,
        preference: (_, rank),
    } = selected;
    native("Kamera-Streamwahl", unsafe {
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
    })?;
    native("Kamera-Videostream", unsafe {
        reader.SetStreamSelection(stream, true)
    })?;
    if rank == 0 {
        native("Kamera-Formatwahl", unsafe {
            reader.SetCurrentMediaType(stream, None, &media)
        })?;
    } else {
        // Fix the selected native mode first and ask for NV12 of the same
        // size and rate, including the fractional rate when selected.
        let ex = native(
            "Kamera-Leser (erweitert)",
            reader.cast::<IMFSourceReaderEx>(),
        )?;
        native("Kamera-Quellformat", unsafe {
            ex.SetNativeMediaType(stream, &media)
        })?;
        let output = nv12_output(settings, rate)?;
        native("Kamera-Formatwandlung", unsafe {
            reader.SetCurrentMediaType(stream, None, &output)
        })?;
    }
    let actual = native("Tatsächliches Kameraformat", unsafe {
        reader.GetCurrentMediaType(stream)
    })?;
    validate_output(&actual, settings, rate)?;
    let color = if rank == 0 {
        Color::from_media_type(&actual)
    } else {
        converted_color(&actual, &media, rank)
    };
    Ok((color, rate))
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
    let (color, rate) = configure(&reader, control.settings)?;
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
                    next.set_nominal_frame_duration(rate.nominal_frame_us());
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

    fn camera_settings() -> Settings {
        Settings {
            width: 320,
            height: 180,
            rate_num: 30,
            rate_den: 1,
            bitrate: 2_000_000,
        }
    }

    fn media_type(
        settings: Settings,
        subtype: ::windows::core::GUID,
        rate: FrameRate,
        interlace: Option<MFVideoInterlaceMode>,
    ) -> IMFMediaType {
        let media = unsafe { MFCreateMediaType() }.unwrap();
        unsafe {
            media
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .unwrap();
            media.SetGUID(&MF_MT_SUBTYPE, &subtype).unwrap();
            media
                .SetUINT64(&MF_MT_FRAME_SIZE, frame_size(settings))
                .unwrap();
            media.SetUINT64(&MF_MT_FRAME_RATE, rate.packed()).unwrap();
            if let Some(interlace) = interlace {
                media
                    .SetUINT32(&MF_MT_INTERLACE_MODE, interlace.0 as u32)
                    .unwrap();
            }
        }
        media
    }

    #[test]
    fn camera_frame_rate_admits_ntsc_mjpeg_at_the_requested_size() {
        let _runtime = Runtime::new().unwrap();
        let wanted = camera_settings();
        let mjpeg = media_type(wanted, MFVideoFormat_MJPG, FrameRate::FPS_2997, None);
        let selected = choose_format([mjpeg.clone()], wanted).unwrap();
        assert_eq!(selected.media, mjpeg);
        assert!(selected.rate.same_ratio(FrameRate::FPS_2997));
        assert_eq!(selected.rate.nominal_frame_us(), 33_366);
        let exact_requested = Settings {
            rate_num: 30_000,
            rate_den: 1001,
            ..wanted
        };
        assert!(choose_format([mjpeg], exact_requested).is_some());

        let wrong_size = media_type(
            Settings {
                width: wanted.width + 2,
                ..wanted
            },
            MFVideoFormat_MJPG,
            FrameRate::FPS_2997,
            None,
        );
        let interlaced = media_type(
            wanted,
            MFVideoFormat_MJPG,
            FrameRate::FPS_2997,
            Some(MFVideoInterlace_FieldInterleavedUpperFirst),
        );
        let mixed = media_type(
            wanted,
            MFVideoFormat_MJPG,
            FrameRate::FPS_2997,
            Some(MFVideoInterlace_MixedInterlaceOrProgressive),
        );
        let slower = media_type(
            wanted,
            MFVideoFormat_MJPG,
            FrameRate::new(25, 1).unwrap(),
            None,
        );
        let wrong_subtype = media_type(
            wanted,
            MFVideoFormat_RGB32,
            FrameRate::FPS_2997,
            Some(MFVideoInterlace_Progressive),
        );
        let invalid_rate = media_type(wanted, MFVideoFormat_MJPG, FrameRate::FPS_2997, None);
        unsafe { invalid_rate.SetUINT64(&MF_MT_FRAME_RATE, 30 << 32) }.unwrap();
        assert!(
            choose_format(
                [
                    wrong_size,
                    interlaced,
                    mixed,
                    slower,
                    wrong_subtype,
                    invalid_rate
                ],
                wanted,
            )
            .is_none()
        );
    }

    #[test]
    fn camera_frame_rate_prefers_exact_cadence_then_native_nv12() {
        let _runtime = Runtime::new().unwrap();
        let wanted = camera_settings();
        let progressive = Some(MFVideoInterlace_Progressive);
        let ntsc_mjpeg = media_type(wanted, MFVideoFormat_MJPG, FrameRate::FPS_2997, None);
        let ntsc_nv12 = media_type(wanted, MFVideoFormat_NV12, FrameRate::FPS_2997, progressive);
        let exact_mjpeg = media_type(wanted, MFVideoFormat_MJPG, FrameRate::FPS_30, None);
        let exact_nv12 = media_type(
            wanted,
            MFVideoFormat_NV12,
            FrameRate::new(60, 2).unwrap(),
            progressive,
        );
        let chosen = |formats| choose_format(formats, wanted).unwrap().media;
        assert_eq!(chosen([ntsc_mjpeg.clone(), ntsc_nv12.clone()]), ntsc_nv12);
        assert_eq!(chosen([ntsc_nv12, exact_mjpeg.clone()]), exact_mjpeg);
        assert_eq!(chosen([exact_mjpeg, exact_nv12.clone()]), exact_nv12);
    }

    #[test]
    fn camera_frame_rate_validates_the_decoded_nv12_at_the_selected_rate() {
        let _runtime = Runtime::new().unwrap();
        let wanted = camera_settings();
        let rate = FrameRate::FPS_2997;
        let output = nv12_output(wanted, rate).unwrap();
        assert_eq!(
            unsafe { output.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap(),
            rate.packed()
        );
        assert_eq!(validate_output(&output, wanted, rate), Ok(()));
        unsafe { output.SetUINT64(&MF_MT_FRAME_RATE, (60_000 << 32) | 2002) }.unwrap();
        assert_eq!(validate_output(&output, wanted, rate), Ok(()));
        unsafe { output.SetUINT64(&MF_MT_FRAME_RATE, FrameRate::FPS_30.packed()) }.unwrap();
        assert_eq!(validate_output(&output, wanted, rate), Err(Error::Input));
        unsafe {
            output.SetUINT64(&MF_MT_FRAME_RATE, rate.packed()).unwrap();
            output
                .SetUINT64(
                    &MF_MT_FRAME_SIZE,
                    frame_size(Settings {
                        height: wanted.height + 2,
                        ..wanted
                    }),
                )
                .unwrap();
        }
        assert_eq!(validate_output(&output, wanted, rate), Err(Error::Input));
    }

    #[test]
    #[ignore = "Needs LOCALTAKE_MF_MJPEG_2997_AVI pointing to a generated 320x180 MJPEG AVI"]
    fn camera_frame_rate_decodes_synthetic_mjpeg_through_the_real_source_reader() {
        use std::os::windows::ffi::OsStrExt;
        let _runtime = Runtime::new().unwrap();
        let path = std::env::var_os("LOCALTAKE_MF_MJPEG_2997_AVI").unwrap();
        let path = path.encode_wide().chain([0]).collect::<Vec<_>>();
        let attrs = attributes(1).unwrap();
        unsafe { attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1) }.unwrap();
        let reader = unsafe { MFCreateSourceReaderFromURL(PCWSTR(path.as_ptr()), &attrs) }.unwrap();
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let advertised = unsafe { reader.GetNativeMediaType(stream, 0) }.unwrap();
        assert_eq!(
            unsafe { advertised.GetGUID(&MF_MT_SUBTYPE) }.unwrap(),
            MFVideoFormat_MJPG
        );
        let wanted = camera_settings();
        let source_rate = FrameRate::read(&advertised).unwrap();
        assert!(source_rate.same_ratio(FrameRate::FPS_2997));
        // The AVI reader labels the generated clip as mixed interlacing.
        // Camera selection has its own progressive media-type tests.
        let selected = NativeFormat {
            media: advertised,
            rate: source_rate,
            preference: (RateMatch::Ntsc, subtype_rank(MFVideoFormat_MJPG).unwrap()),
        };
        let (_, rate) = configure_selected_format(&reader, stream, wanted, selected).unwrap();
        assert!(rate.same_ratio(FrameRate::FPS_2997));
        let mut timestamps = Vec::new();
        for _ in 0..8 {
            let (mut flags, mut timestamp, mut sample) = (0, 0, None);
            unsafe {
                reader.ReadSample(
                    stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
            }
            .unwrap();
            if let Some(sample) = sample {
                let bytes = unsafe {
                    sample
                        .ConvertToContiguousBuffer()
                        .unwrap()
                        .GetCurrentLength()
                }
                .unwrap();
                assert!(bytes as usize >= wanted.frame_bytes().unwrap());
                timestamps.push(timestamp);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        assert!(timestamps.len() >= 4, "{timestamps:?}");
        assert!(
            timestamps
                .windows(2)
                .all(|pair| (333_665..=333_669).contains(&(pair[1] - pair[0]))),
            "{timestamps:?}"
        );
        eprintln!(
            "Decoded NV12 at 30000/1001 with sample times {timestamps:?} in units of 100 ns."
        );
    }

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
