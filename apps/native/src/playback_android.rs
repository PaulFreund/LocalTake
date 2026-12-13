//! API26 shared media output with an explicitly chosen or initially pinned route.
//! All stream calls, stop and close belong
//! to the playback worker. Cancellation never closes a stream from another thread.
use super::route::{Choice, Pinned};
use super::{Output, PCM, Position, RATE, Result, Signal, android_contract as contract};
use ndk_sys::*;
use std::{
    ptr,
    sync::Arc,
    time::{Duration, Instant},
};
fn native(code: i32) -> Result<()> {
    if code < 0 {
        Err(
            "Android-Audioausgabe nicht verfügbar. Gewählten Ausgang prüfen und bewusst erneut einschalten.",
        )
    } else {
        Ok(())
    }
}
struct Builder(*mut AAudioStreamBuilder);
impl Drop for Builder {
    fn drop(&mut self) {
        unsafe {
            AAudioStreamBuilder_delete(self.0);
        }
    }
}
#[derive(Default, Debug)]
struct Counts {
    writes: u64,
    short: u64,
    zero: u64,
    full_frames: u64,
    nonzero_frames: u64,
    xruns: i32,
}
struct Render {
    raw: *mut AAudioStream,
    signal: Arc<Signal>,
    quantum: usize,
    buffer: usize,
    submitted: u64,
    position: Option<Position>,
    counts: Counts,
    _focus: super::focus::Focus,
    route: Option<Pinned>,
    get_devices: Option<GetDevices>,
}
type GetDevices = unsafe extern "C" fn(*mut AAudioStream, *mut i32, *mut i32) -> i32;
fn device_reader() -> Result<Option<GetDevices>> {
    // API36 supports multiple simultaneous routes. Resolve optionally so the
    // package retains API26 loadability; no new strong API36 import.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"AAudioStream_getDeviceIds".as_ptr()) };
    if symbol.is_null() {
        let api = super::super::android_platform::api_level()
            .ok_or("Android-Version für Routenprüfung nicht lesbar.")?;
        if api >= 36 {
            return Err("Android-Mehrfachroutenprüfung nicht verfügbar. Ausgabe bleibt stumm.");
        }
        Ok(None)
    } else {
        Ok(Some(unsafe {
            std::mem::transmute::<*mut libc::c_void, GetDevices>(symbol)
        }))
    }
}
fn devices(raw: *mut AAudioStream, get: Option<GetDevices>) -> Result<([i32; 16], usize)> {
    let mut ids = [0; 16];
    let count = if let Some(get) = get {
        let mut count = ids.len() as i32;
        let code = unsafe { get(raw, ids.as_mut_ptr(), &mut count) };
        if code < 0 || !(1..=16).contains(&count) {
            return Err("Android-Audioroute nicht lesbar. Ausgang prüfen und erneut einschalten.");
        }
        count as usize
    } else {
        ids[0] = unsafe { AAudioStream_getDeviceId(raw) };
        1
    };
    Ok((ids, count))
}
fn check_route(raw: *mut AAudioStream, get: Option<GetDevices>, route: Pinned) -> Result<()> {
    let (ids, count) = devices(raw, get)?;
    route.check(&ids[..count])
}
pub(super) fn open(signal: Arc<Signal>, choice: Choice) -> Result<Box<dyn Output>> {
    if signal.stopped() {
        return Err("Android-Audioausgabe abgebrochen.");
    }
    let get_devices = device_reader()?;
    let focus = super::focus::Focus::acquire(&signal)?;
    let mut builder = ptr::null_mut();
    native(unsafe { AAudio_createStreamBuilder(&mut builder) })?;
    if builder.is_null() {
        return Err("Android-Audiokonfiguration fehlt.");
    }
    let builder = Builder(builder);
    unsafe {
        AAudioStreamBuilder_setDirection(builder.0, AAUDIO_DIRECTION_OUTPUT as i32);
        if let Some(id) = choice.requested() {
            AAudioStreamBuilder_setDeviceId(builder.0, id);
        }
        AAudioStreamBuilder_setSharingMode(builder.0, AAUDIO_SHARING_MODE_SHARED as i32);
        AAudioStreamBuilder_setFormat(builder.0, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setSampleRate(builder.0, RATE as i32);
        AAudioStreamBuilder_setChannelCount(builder.0, 2);
        AAudioStreamBuilder_setBufferCapacityInFrames(builder.0, 1920);
        // Capacity stays 40 ms; the used buffer size below is 30 ms.
        AAudioStreamBuilder_setPerformanceMode(
            builder.0,
            AAUDIO_PERFORMANCE_MODE_LOW_LATENCY as i32,
        );
        // API26 default usage is MEDIA. No API28+ symbol or microphone permission.
    }
    let mut raw = ptr::null_mut();
    native(unsafe { AAudioStreamBuilder_openStream(builder.0, &mut raw) })?;
    if raw.is_null() {
        return Err("Android-Audioausgabe fehlt.");
    }
    let mut render = Render {
        raw,
        signal,
        quantum: 0,
        buffer: 0,
        submitted: 0,
        position: None,
        counts: Counts::default(),
        _focus: focus,
        route: None,
        get_devices,
    };
    let (ids, count) = devices(raw, render.get_devices)?;
    let pinned = choice.pin(&ids[..count])?;
    render.route = Some(pinned);
    if unsafe { AAudioStream_getDirection(raw) } != AAUDIO_DIRECTION_OUTPUT as i32
        || unsafe { AAudioStream_getSharingMode(raw) } != AAUDIO_SHARING_MODE_SHARED as i32
        || unsafe { AAudioStream_getFormat(raw) } != AAUDIO_FORMAT_PCM_FLOAT
        || unsafe { AAudioStream_getSampleRate(raw) } != RATE as i32
        || unsafe { AAudioStream_getChannelCount(raw) } != 2
    {
        return Err("Android-Ausgabe unterstützt das Liveformat nicht.");
    }
    // Live audio before video (Paul, 04.12.): 30 ms used buffer refilled in
    // half-buffer writes keeps 15-30 ms queued (was 20-40 ms with 20 ms writes
    // into 40 ms). Blocking writes still wake on every half.
    let size = unsafe { AAudioStream_setBufferSizeInFrames(raw, 1440) };
    if size <= 0 || size as usize > PCM {
        return Err("Android-Audioausgabepuffer außerhalb des Livebudgets.");
    }
    render.buffer = size as usize;
    render.quantum = (render.buffer / 2).clamp(1, contract::QUANTUM);
    let silence = [0f32; contract::QUANTUM * 2];
    let prime =
        unsafe { AAudioStream_write(raw, silence.as_ptr().cast(), render.quantum as i32, 0) };
    if prime < 0 || prime as usize > render.quantum {
        return Err("Android-Audioausgabe konnte nicht vorbereitet werden.");
    }
    render.submitted = prime as u64;
    if render.signal.stopped() {
        return Err("Android-Audioausgabe abgebrochen.");
    }
    native(unsafe { AAudioStream_requestStart(raw) })?;
    let began = Instant::now();
    loop {
        if render.signal.stopped() {
            return Err("Android-Audioausgabe abgebrochen.");
        }
        let state = unsafe { AAudioStream_getState(raw) };
        if state == AAUDIO_STREAM_STATE_STARTED as i32 {
            break;
        }
        if began.elapsed() >= Duration::from_secs(2) {
            return Err("Android-Audioausgabe startet nicht.");
        }
        if state != AAUDIO_STREAM_STATE_STARTING as i32 {
            return Err("Android-Audioausgabe vorzeitig beendet.");
        }
        let mut next = state;
        let code =
            unsafe { AAudioStream_waitForStateChange(raw, state, &mut next, contract::WAIT_NS) };
        if code != AAUDIO_ERROR_TIMEOUT {
            native(code)?;
        }
    }
    check_route(raw, render.get_devices, pinned)?;
    render.counts.xruns = unsafe { AAudioStream_getXRunCount(raw) };
    super::super::android_platform::audio_diagnostic(&format!(
        "output opened rate={RATE} channels=2 buffer={} quantum={} primed={} xruns={} route={} verified=true multiple_routes_checked={}",
        render.buffer,
        render.quantum,
        prime,
        render.counts.xruns,
        if choice.requested().is_some() {
            "selected"
        } else {
            "system"
        },
        render.get_devices.is_some()
    ));
    Ok(Box::new(render))
}
impl Output for Render {
    fn capacity(&mut self) -> Result<Option<usize>> {
        if self.signal.stopped() {
            return Ok(None);
        }
        if unsafe { AAudioStream_getState(self.raw) } != AAUDIO_STREAM_STATE_STARTED as i32 {
            return Err("Android-Audioausgabe unterbrochen.");
        }
        check_route(
            self.raw,
            self.get_devices,
            self.route.ok_or("Android-Audioroute fehlt.")?,
        )?;
        let began = Instant::now();
        let written = unsafe { AAudioStream_getFramesWritten(self.raw) };
        let read = unsafe { AAudioStream_getFramesRead(self.raw) };
        let xrun = unsafe { AAudioStream_getXRunCount(self.raw) };
        let observed = Instant::now();
        self.position = contract::position(
            self.submitted,
            written,
            read,
            self.buffer,
            observed,
            observed.duration_since(began),
            xrun < 0 || xrun != self.counts.xruns,
        );
        if let Some(position) = &mut self.position {
            position.device = device_position(self.raw);
        }
        self.counts.xruns = xrun;
        Ok(Some(self.quantum))
    }
    fn write(&mut self, mono: &[f32]) -> Result<()> {
        let raw = self.raw;
        let get = self.get_devices;
        let route = self.route.ok_or("Android-Audioroute fehlt.")?;
        check_route(raw, get, route)?;
        let counts = &mut self.counts;
        contract::write_all(mono, &mut self.submitted, &self.signal, |stereo, wait| {
            if check_route(raw, get, route).is_err() {
                return AAUDIO_ERROR_DISCONNECTED;
            }
            counts.writes = counts.writes.saturating_add(1);
            let want = stereo.len() / 2;
            let got = unsafe { AAudioStream_write(raw, stereo.as_ptr().cast(), want as i32, wait) };
            if got == 0 {
                counts.zero = counts.zero.saturating_add(1);
            }
            if got >= 0 && (got as usize) < want {
                counts.short = counts.short.saturating_add(1);
            }
            got
        })?;
        check_route(raw, get, route)?;
        counts.full_frames = counts.full_frames.saturating_add(mono.len() as u64);
        counts.nonzero_frames = counts
            .nonzero_frames
            .saturating_add(mono.iter().filter(|v| **v != 0.).count() as u64);
        Ok(())
    }
    fn position(&self) -> Option<Position> {
        self.position
    }
}
fn device_position(raw: *mut AAudioStream) -> Option<super::port::DevicePosition> {
    let begin = Instant::now();
    let (mut frame, mut timestamp_ns) = (0, 0);
    if unsafe {
        AAudioStream_getTimestamp(raw, libc::CLOCK_MONOTONIC, &mut frame, &mut timestamp_ns)
    } != 0
    {
        return None;
    }
    let mut time = std::mem::MaybeUninit::<libc::timespec>::uninit();
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, time.as_mut_ptr()) } != 0 {
        return None;
    }
    let time = unsafe { time.assume_init() };
    let now = Instant::now();
    let native_now = u64::try_from(time.tv_sec)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_add(u64::try_from(time.tv_nsec).ok()?)?;
    let timestamp_ns = u64::try_from(timestamp_ns).ok()?;
    let age = Duration::from_nanos(native_now.checked_sub(timestamp_ns)?);
    let position = super::port::DevicePosition {
        ticks: u64::try_from(frame).ok()?,
        frequency: u64::from(RATE),
        qpc: timestamp_ns / 100,
        observed: now.checked_sub(age)?,
        uncertainty: now.duration_since(begin),
    };
    position.fresh(now).then_some(position)
}
impl Drop for Render {
    fn drop(&mut self) {
        self.counts.xruns = unsafe { AAudioStream_getXRunCount(self.raw) };
        let stop = unsafe { AAudioStream_requestStop(self.raw) };
        let close = unsafe { AAudioStream_close(self.raw) };
        super::super::android_platform::audio_diagnostic(&format!(
            "output closed stop={stop} close={close} submitted={} counts={:?}",
            self.submitted, self.counts
        ));
    }
}
