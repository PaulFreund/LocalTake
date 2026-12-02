#![allow(non_snake_case)]
//! DirectShow fallback for capture devices that Media Foundation cannot open
//! (for example capture cards registered only as KSCATEGORY_VIDEO, which fail
//! with MF_E_INVALIDMEDIATYPE). Same contract as the MF path: only the
//! explicitly selected device, exact NV12 size, the requested rate or an integer
//! multiple of it with every k-th frame kept, and device-paced timestamps. No
//! scaling, no other pixel format, no default-device fallback.
use super::{Color, Control, DeviceClock, Error, Result, Timeline, Transfer};
use ::windows::{
    Win32::{
        Media::{DirectShow::*, MediaFoundation::*},
        System::{
            Com::{StructuredStorage::IPropertyBag, *},
            Variant::{VARIANT, VariantClear},
        },
    },
    core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, implement, interface, w},
};
use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62BE5D10_60EB_11d0_BD3B_00A0C911CE86);
const CLSID_VIDEO_INPUT_CATEGORY: GUID = GUID::from_u128(0x860BB310_5D01_11d0_BD3B_00A0C911CE86);
const CLSID_FILTER_GRAPH: GUID = GUID::from_u128(0xE436EBB3_524F_11CE_9F53_0020AF0BA770);
const CLSID_CAPTURE_GRAPH_BUILDER2: GUID = GUID::from_u128(0xBF87B6E1_8C27_11d0_B3F0_00AA003761C5);
const CLSID_SAMPLE_GRABBER: GUID = GUID::from_u128(0xC1F400A0_3F08_11d3_9F0B_006008039E37);
const CLSID_NULL_RENDERER: GUID = GUID::from_u128(0xC1F400A4_3F08_11d3_9F0B_006008039E37);
const PIN_CATEGORY_CAPTURE: GUID = GUID::from_u128(0xfb6c4281_0353_11d1_905f_0000c0cc16ba);
/// Media Foundation cannot create the device source for this device.
pub(super) const MF_E_INVALIDMEDIATYPE: i32 = 0xC00D_36B4_u32 as i32;

// qedit.h interfaces (Sample Grabber); not part of the generated bindings.
#[interface("6B652FFF-11FE-4fce-92AD-0266B5D7C78F")]
unsafe trait ISampleGrabber: IUnknown {
    fn SetOneShot(&self, one_shot: i32) -> HRESULT;
    fn SetMediaType(&self, media: *const AM_MEDIA_TYPE) -> HRESULT;
    fn GetConnectedMediaType(&self, media: *mut AM_MEDIA_TYPE) -> HRESULT;
    fn SetBufferSamples(&self, buffer: i32) -> HRESULT;
    fn GetCurrentBuffer(&self, size: *mut i32, buffer: *mut i32) -> HRESULT;
    fn GetCurrentSample(&self, sample: *mut *mut c_void) -> HRESULT;
    fn SetCallback(&self, callback: *mut c_void, which: i32) -> HRESULT;
}
#[interface("0579154A-2B53-4994-B0D0-E773148EFF85")]
unsafe trait ISampleGrabberCB: IUnknown {
    fn SampleCB(&self, time: f64, sample: *mut c_void) -> HRESULT;
    fn BufferCB(&self, time: f64, buffer: *mut u8, length: i32) -> HRESULT;
}

fn native<T>(step: &'static str, value: ::windows::core::Result<T>) -> Result<T> {
    value.map_err(|e| Error::Platform(step, e.code().0))
}

struct Frames {
    queue: VecDeque<(u64, Vec<u8>)>,
    error: Option<Error>,
    accepting: bool,
    anchor: Option<(f64, i64)>,
    seen: u64,
}
struct State {
    frames: Mutex<Frames>,
    control: Control,
    bytes: usize,
    keep_every: u64,
}
#[implement(ISampleGrabberCB)]
struct Grabber(Arc<State>);
#[allow(non_snake_case)]
impl ISampleGrabberCB_Impl for Grabber_Impl {
    unsafe fn SampleCB(&self, _time: f64, _sample: *mut c_void) -> HRESULT {
        HRESULT(0)
    }
    unsafe fn BufferCB(&self, time: f64, buffer: *mut u8, length: i32) -> HRESULT {
        let mut frames = self.0.frames.lock().unwrap();
        if !frames.accepting || frames.error.is_some() {
            return HRESULT(0);
        }
        let index = frames.seen;
        frames.seen += 1;
        if index % self.0.keep_every != 0 {
            return HRESULT(0);
        }
        if buffer.is_null() || length < 0 || length as usize != self.0.bytes || !time.is_finite() {
            frames.error = Some(Error::Input);
        } else if frames.queue.len() >= 4 {
            // Never drop silently: a stalled consumer is a capture failure.
            frames.error = Some(Error::Input);
        } else {
            // Device-paced times anchored to the first arrival on the MF/QPC
            // system clock. 20 ms margin keeps later arrivals behind "now".
            let now = unsafe { MFGetSystemTime() };
            let (first, base) = *frames.anchor.get_or_insert((time, now - 200_000));
            let device = base + ((time - first) * 10_000_000.0).round() as i64;
            if device < 0 {
                frames.error = Some(Error::Timestamp);
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(buffer, self.0.bytes) }.to_vec();
                frames.queue.push_back((device as u64, bytes));
            }
        }
        drop(frames);
        self.0.control.wake();
        HRESULT(0)
    }
}

fn device_filter(id: &str) -> Result<IBaseFilter> {
    let devices: ICreateDevEnum = native("DirectShow-Geräteliste", unsafe {
        CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, None, CLSCTX_INPROC_SERVER)
    })?;
    let mut list = None;
    native("DirectShow-Kameraliste", unsafe {
        devices.CreateClassEnumerator(&CLSID_VIDEO_INPUT_CATEGORY, &mut list, 0)
    })?;
    let list = list.ok_or(Error::Unavailable)?;
    let wanted = id.to_ascii_lowercase();
    loop {
        let mut monikers = [None];
        let mut fetched = 0;
        if unsafe { list.Next(&mut monikers, Some(&mut fetched)) }.is_err() || fetched == 0 {
            return Err(Error::Unavailable);
        }
        let Some(moniker) = monikers[0].take() else {
            return Err(Error::Unavailable);
        };
        let bag: ::windows::core::Result<IPropertyBag> = unsafe { moniker.BindToStorage(None, None) };
        let Ok(bag) = bag else {
            continue;
        };
        let mut value = VARIANT::default();
        let path = unsafe { bag.Read(w!("DevicePath"), &mut value, None) }
            .ok()
            .map(|_| value.to_string().to_ascii_lowercase());
        let _ = unsafe { VariantClear(&mut value) };
        if path.as_deref() == Some(wanted.as_str()) {
            let filter: ::windows::core::Result<IBaseFilter> =
                unsafe { moniker.BindToObject(None, None) };
            return native("DirectShow-Kamera öffnen", filter);
        }
    }
}

/// NV12 at exactly the requested size and the requested interval or an
/// integer fraction of it. Returns the media type to set and the decimation.
fn choose(config: &IAMStreamConfig, control: &Control) -> Result<(*mut AM_MEDIA_TYPE, u64)> {
    let settings = control.settings;
    let target = 10_000_000i64 * i64::from(settings.rate_den) / i64::from(settings.rate_num);
    let (mut count, mut size) = (0, 0);
    native("DirectShow-Formate", unsafe {
        config.GetNumberOfCapabilities(&mut count, &mut size)
    })?;
    let mut best: Option<(*mut AM_MEDIA_TYPE, u64)> = None;
    for index in 0..count {
        let mut caps = vec![0u8; size.max(0) as usize];
        let mut media: *mut AM_MEDIA_TYPE = std::ptr::null_mut();
        if unsafe { config.GetStreamCaps(index, &mut media, caps.as_mut_ptr()) }.is_err()
            || media.is_null()
        {
            continue;
        }
        let m = unsafe { &*media };
        let mut keep = None;
        if m.subtype == MEDIASUBTYPE_NV12 && m.formattype == FORMAT_VideoInfo && !m.pbFormat.is_null()
        {
            let info = unsafe { &*(m.pbFormat as *const VIDEOINFOHEADER) };
            let range = unsafe { &*(caps.as_ptr() as *const VIDEO_STREAM_CONFIG_CAPS) };
            if info.bmiHeader.biWidth == settings.width as i32
                && info.bmiHeader.biHeight.unsigned_abs() == settings.height
            {
                keep = (1..=4u64).find(|k| {
                    let interval = target / *k as i64;
                    (target - interval * *k as i64).abs() <= *k as i64
                        && range.MinFrameInterval <= interval + 1
                        && interval <= range.MaxFrameInterval + 1
                });
                if let Some(k) = keep {
                    let info = unsafe { &mut *(m.pbFormat as *mut VIDEOINFOHEADER) };
                    info.AvgTimePerFrame = target / k as i64;
                }
            }
        }
        match keep {
            Some(k) if best.is_none_or(|(_, b)| k < b) => {
                if let Some((old, _)) = best.replace((media, k)) {
                    free(old);
                }
            }
            _ => free(media),
        }
    }
    best.ok_or(Error::Input)
}
fn free(media: *mut AM_MEDIA_TYPE) {
    if media.is_null() {
        return;
    }
    unsafe {
        if !(*media).pbFormat.is_null() {
            CoTaskMemFree(Some((*media).pbFormat as _));
        }
        CoTaskMemFree(Some(media as _));
    }
}

/// Runs with COM/MF already initialized by the caller on this thread.
pub(super) fn run(id: &str, control: Control) -> Result<()> {
    let source = device_filter(id)?;
    let graph: IGraphBuilder = native("DirectShow-Graph", unsafe {
        CoCreateInstance(&CLSID_FILTER_GRAPH, None, CLSCTX_INPROC_SERVER)
    })?;
    let builder: ICaptureGraphBuilder2 = native("DirectShow-Graphaufbau", unsafe {
        CoCreateInstance(&CLSID_CAPTURE_GRAPH_BUILDER2, None, CLSCTX_INPROC_SERVER)
    })?;
    native("DirectShow-Graph setzen", unsafe { builder.SetFiltergraph(&graph) })?;
    native("DirectShow-Quelle", unsafe { graph.AddFilter(&source, w!("Capture")) })?;
    let mut config: Option<IAMStreamConfig> = None;
    native("DirectShow-Aufnahmeausgang", unsafe {
        builder.FindInterface(
            Some(&PIN_CATEGORY_CAPTURE),
            Some(&MEDIATYPE_Video),
            &source,
            &IAMStreamConfig::IID,
            &mut config as *mut _ as *mut *mut c_void,
        )
    })?;
    let config = config.ok_or(Error::Input)?;
    let (media, keep_every) = choose(&config, &control)?;
    let set = native("DirectShow-Formatwahl", unsafe { config.SetFormat(media) });
    free(media);
    set?;
    let bytes = control.settings.frame_bytes().map_err(|_| Error::Input)?;
    let state = Arc::new(State {
        frames: Mutex::new(Frames {
            queue: VecDeque::new(),
            error: None,
            accepting: false,
            anchor: None,
            seen: 0,
        }),
        control: control.clone(),
        bytes,
        keep_every,
    });
    let grabber_filter: IBaseFilter = native("DirectShow-Bildabnahme", unsafe {
        CoCreateInstance(&CLSID_SAMPLE_GRABBER, None, CLSCTX_INPROC_SERVER)
    })?;
    let grabber: ISampleGrabber = native("DirectShow-Bildabnahme", grabber_filter.cast())?;
    let wanted = AM_MEDIA_TYPE {
        majortype: MEDIATYPE_Video,
        subtype: MEDIASUBTYPE_NV12,
        ..Default::default()
    };
    let callback: ISampleGrabberCB = Grabber(state.clone()).into();
    unsafe {
        native("DirectShow-Bildtyp", grabber.SetMediaType(&wanted).ok())?;
        native("DirectShow-Bildabnahme", grabber.SetOneShot(0).ok())?;
        native("DirectShow-Bildabnahme", grabber.SetBufferSamples(0).ok())?;
        native("DirectShow-Bildabnahme", grabber.SetCallback(callback.as_raw(), 1).ok())?;
    }
    let null: IBaseFilter = native("DirectShow-Ausgang", unsafe {
        CoCreateInstance(&CLSID_NULL_RENDERER, None, CLSCTX_INPROC_SERVER)
    })?;
    native("DirectShow-Bildabnahme", unsafe { graph.AddFilter(&grabber_filter, w!("Grabber")) })?;
    native("DirectShow-Ausgang", unsafe { graph.AddFilter(&null, w!("Null")) })?;
    native("DirectShow-Verbindung", unsafe {
        builder.RenderStream(
            Some(&PIN_CATEGORY_CAPTURE as *const GUID),
            &MEDIATYPE_Video,
            &source,
            &grabber_filter,
            &null,
        )
    })?;
    let mut connected = AM_MEDIA_TYPE::default();
    native("DirectShow-Bildtyp", unsafe { grabber.GetConnectedMediaType(&mut connected).ok() })?;
    let size_ok = connected.subtype == MEDIASUBTYPE_NV12
        && connected.formattype == FORMAT_VideoInfo
        && !connected.pbFormat.is_null()
        && {
            let info = unsafe { &*(connected.pbFormat as *const VIDEOINFOHEADER) };
            info.bmiHeader.biWidth == control.settings.width as i32
                && info.bmiHeader.biHeight.unsigned_abs() == control.settings.height
        };
    if !connected.pbFormat.is_null() {
        unsafe { CoTaskMemFree(Some(connected.pbFormat as _)) };
    }
    if !size_ok {
        return Err(Error::Input);
    }
    let media_control: IMediaControl = native("DirectShow-Steuerung", graph.cast())?;
    // HDMI capture without color tags: HD signals are BT.709 limited range.
    let color = if control.settings.height >= 720 {
        Color::Bt709Limited(Transfer::Bt709)
    } else {
        Color::Bt601Limited(Transfer::Bt709)
    };
    control.prepared();
    let result = (|| {
        // The graph runs from preparation on, so the device's start-up time is
        // not cut from the take (see the Media Foundation path, 30.11.);
        // pictures before the start are dropped by the Timeline.
        let before = Instant::now();
        let qpc = unsafe { MFGetSystemTime() };
        let clock = DeviceClock::new(control.plan.origin(), before, qpc, Instant::now())?;
        let mut timeline = None;
        state.frames.lock().unwrap().accepting = true;
        native("DirectShow-Start", unsafe { media_control.Run() })?;
        // Same stall rule as the Media Foundation path (capture cards).
        let mut recording = false;
        let mut last_picture: Option<Instant> = None;
        let opened = Instant::now();
        while !control.stopped() {
            if !recording {
                let stalled = match last_picture {
                    Some(at) => at.elapsed() > super::STALL_AFTER_PICTURE,
                    None => opened.elapsed() > super::STALL_BEFORE_PICTURE,
                };
                if stalled {
                    return Err(Error::Timeout);
                }
            }
            if timeline.is_none() {
                if let Some(start) = control.take_capture() {
                    let mut next = match start {
                        super::super::CaptureStart::Recording(start) => {
                            recording = true;
                            Timeline::new(&start, control.settings)?
                        }
                        super::super::CaptureStart::Live(start_us) => {
                            Timeline::live(start_us, control.settings)?
                        }
                    };
                    next.set_color(color);
                    timeline = Some(next);
                }
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let generation = control.generation();
                let next = {
                    let mut frames = state.frames.lock().unwrap();
                    if let Some(error) = frames.error.take() {
                        return Err(error);
                    }
                    frames.queue.pop_front()
                };
                if let Some((time, bytes)) = next {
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
    // Stop delivery first, then the graph; the callback holds only Arc state.
    state.frames.lock().unwrap().accepting = false;
    let _ = unsafe { media_control.Stop() };
    let _ = unsafe { grabber.SetCallback(std::ptr::null_mut(), 1) };
    result
}
