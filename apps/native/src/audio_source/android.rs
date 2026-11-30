//! API26+ AAudio input, one owner thread from open through close. No default
//! device, callbacks, exclusive stream, automatic reconnect or background service.
use super::super::{
    android_audio_contract::{input_buffer_frames, input_id, sample_time_ns},
    android_platform,
};
use super::{
    CaptureStart, Control, Correlation, Error, Format, LiveTimeline, Packet, Result, Settings,
    Timeline, audio_worker,
};
use ndk_sys::*;
use std::{
    ptr,
    time::{Duration, Instant},
};

#[cfg(debug_assertions)]
#[path = "android/startup.rs"]
mod startup;

fn native(step: &'static str, result: i32) -> Result<()> {
    if result < 0 {
        Err(Error::Platform(step, result))
    } else {
        Ok(())
    }
}
fn permission(epoch: i64) -> Result<()> {
    if epoch > 0 && android_platform::microphone_capture_epoch() == epoch {
        Ok(())
    } else {
        Err(Error::Permission)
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
struct Stream {
    raw: *mut AAudioStream,
    started: bool,
}
impl Stream {
    fn route(&self, id: i32) -> Result<()> {
        if unsafe { AAudioStream_getDeviceId(self.raw) } == id {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }
    fn wait_state(&self, target: i32, control: Option<&Control>) -> Result<bool> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if control.is_some_and(Control::stopped) {
                return Ok(false);
            }
            let state = unsafe { AAudioStream_getState(self.raw) };
            if state == target {
                return Ok(true);
            }
            if state == AAUDIO_STREAM_STATE_DISCONNECTED as i32 {
                return Err(Error::Unavailable);
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            let mut next = state;
            let result =
                unsafe { AAudioStream_waitForStateChange(self.raw, state, &mut next, 20_000_000) };
            if result != AAUDIO_ERROR_TIMEOUT {
                native("Android-Audiozustand", result)?;
            }
        }
    }
    fn stop(&mut self) -> Result<()> {
        if !self.started {
            return Ok(());
        }
        self.started = false;
        native("Android-Mikrofon stoppen", unsafe {
            AAudioStream_requestStop(self.raw)
        })?;
        self.wait_state(AAUDIO_STREAM_STATE_STOPPED as i32, None)
            .map(|_| ())
    }
    fn close(&mut self) -> Result<()> {
        let raw = std::mem::replace(&mut self.raw, ptr::null_mut());
        if raw.is_null() {
            return Ok(());
        }
        native("Android-Mikrofon schließen", unsafe {
            AAudioStream_close(raw)
        })
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            let _ = self.stop();
            let _ = self.close();
        }
    }
}
fn open(id: i32, epoch: i64) -> Result<(Stream, Format, u32)> {
    let (mut stream, format, capacity) = open_with_buffer(id, epoch, None)?;
    let requested = input_buffer_frames(format.settings())?;
    if capacity >= requested {
        android_platform::audio_diagnostic(&format!(
            "input capacity frames={capacity} requested={requested} reopened=false"
        ));
        return Ok((stream, format, capacity));
    }
    // No frames have started, and no writer has been prepared yet. Keep the
    // actual negotiated format; only request enough bounded input capacity.
    stream.close()?;
    let (stream, actual, capacity) = open_with_buffer(id, epoch, Some((format, requested)))?;
    if actual != format || capacity < requested {
        return Err(Error::Input);
    }
    android_platform::audio_diagnostic(&format!(
        "input capacity frames={capacity} requested={requested} reopened=true"
    ));
    Ok((stream, actual, capacity))
}
fn open_with_buffer(
    id: i32,
    epoch: i64,
    request: Option<(Format, u32)>,
) -> Result<(Stream, Format, u32)> {
    permission(epoch)?;
    let mut builder = ptr::null_mut();
    native("Android-Audiokonfiguration", unsafe {
        AAudio_createStreamBuilder(&mut builder)
    })?;
    if builder.is_null() {
        return Err(Error::Unavailable);
    }
    let builder = Builder(builder);
    unsafe {
        AAudioStreamBuilder_setDirection(builder.0, AAUDIO_DIRECTION_INPUT as i32);
        AAudioStreamBuilder_setSharingMode(builder.0, AAUDIO_SHARING_MODE_SHARED as i32);
        AAudioStreamBuilder_setFormat(builder.0, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setDeviceId(builder.0, id);
        if let Some((format, frames)) = request {
            let settings = format.settings();
            AAudioStreamBuilder_setSampleRate(builder.0, settings.sample_rate as i32);
            AAudioStreamBuilder_setChannelCount(builder.0, i32::from(settings.channels));
            AAudioStreamBuilder_setBufferCapacityInFrames(builder.0, frames as i32);
        }
        // Initially leave rate/channels unspecified; any second open preserves
        // that negotiated application format, not a raw-hardware-format claim.
    }
    let mut raw = ptr::null_mut();
    native("Gewählten Android-Eingang öffnen", unsafe {
        AAudioStreamBuilder_openStream(builder.0, &mut raw)
    })?;
    if raw.is_null() {
        return Err(Error::Unavailable);
    }
    let stream = Stream {
        raw,
        started: false,
    };
    stream.route(id)?;
    if unsafe { AAudioStream_getDirection(raw) } != AAUDIO_DIRECTION_INPUT as i32
        || unsafe { AAudioStream_getFormat(raw) } != AAUDIO_FORMAT_PCM_FLOAT
    {
        return Err(Error::Input);
    }
    let rate = unsafe { AAudioStream_getSampleRate(raw) };
    let channels = unsafe { AAudioStream_getChannelCount(raw) };
    let settings = Settings {
        sample_rate: u32::try_from(rate).map_err(|_| Error::Input)?,
        channels: u16::try_from(channels).map_err(|_| Error::Input)?,
    };
    let format = Format::float(settings)?;
    let capacity = u32::try_from(unsafe { AAudioStream_getBufferCapacityInFrames(raw) })
        .map_err(|_| Error::Input)?;
    format.packet_bytes(capacity)?;
    if let Some((expected, _)) = request {
        if format != expected {
            return Err(Error::Input);
        }
    }
    permission(epoch)?;
    Ok((stream, format, capacity))
}
fn correlation(origin: Instant) -> Result<Correlation> {
    let before = Instant::now();
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) } != 0 {
        return Err(Error::Timestamp);
    }
    let after = Instant::now();
    let ns = i128::from(time.tv_sec) * 1_000_000_000 + i128::from(time.tv_nsec);
    let hns = u64::try_from(ns / 100).map_err(|_| Error::Timestamp)?;
    Correlation::new(origin, before, hns, after)
}
#[derive(Clone, Copy)]
struct Stamp {
    frame: i64,
    ns: i64,
}
fn stamp(stream: &Stream) -> Result<Option<Stamp>> {
    let mut value = Stamp { frame: 0, ns: 0 };
    let result = unsafe {
        AAudioStream_getTimestamp(
            stream.raw,
            libc::CLOCK_MONOTONIC,
            &mut value.frame,
            &mut value.ns,
        )
    };
    if result == AAUDIO_ERROR_INVALID_STATE {
        return Ok(None);
    }
    native("Android-Samplezeit", result)?;
    if value.frame < 0 || value.ns <= 0 {
        return Err(Error::Timestamp);
    }
    Ok(Some(value))
}
enum Feed {
    Recording(Timeline, audio_worker::Input),
    Live(LiveTimeline),
}
impl Feed {
    fn push(&mut self, packet: Packet<'_>) -> Result<()> {
        let now = Instant::now();
        #[cfg(debug_assertions)]
        let (qpc_hns, flags) = (packet.qpc_hns, packet.flags);
        let result = match self {
            Self::Recording(timeline, samples) => timeline.push(samples, packet, now),
            Self::Live(timeline) => timeline.push(packet, now),
        };
        #[cfg(debug_assertions)]
        if result.is_err() {
            let clock = match self {
                Self::Recording(timeline, _) => timeline.clock_snapshot(qpc_hns, now),
                Self::Live(timeline) => timeline.clock_snapshot(qpc_hns, now),
            };
            android_platform::audio_diagnostic(&format!("packet clock flags={flags} {clock:?}"));
        }
        result
    }
}
fn read(
    stream: &Stream,
    epoch: i64,
    format: Format,
    buffer: &mut [f32],
    timeout: i64,
    stamp: Stamp,
    feed: &mut Feed,
) -> Result<u32> {
    permission(epoch)?;
    let channels = usize::from(format.settings().channels);
    let frames = i32::try_from(buffer.len() / channels).map_err(|_| Error::Input)?;
    let count =
        unsafe { AAudioStream_read(stream.raw, buffer.as_mut_ptr().cast(), frames, timeout) };
    native("Android-Audiopakete lesen", count)?;
    if count == 0 {
        return Ok(0);
    }
    if count > frames {
        return Err(Error::Input);
    }
    let after = unsafe { AAudioStream_getFramesRead(stream.raw) };
    let position = u64::try_from(after - i64::from(count)).map_err(|_| Error::Timestamp)?;
    let qpc_hns = sample_time_ns(
        position,
        stamp.frame,
        stamp.ns,
        format.settings().sample_rate,
    )? / 100;
    let bytes = format.packet_bytes(count as u32)?;
    let values = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), bytes) };
    if position == 0 {
        android_platform::audio_diagnostic(&format!(
            "initial frames={count} rate={} position={position} time100ns={qpc_hns} stampFrame={} stampNs={}",
            format.settings().sample_rate,
            stamp.frame,
            stamp.ns
        ));
    }
    permission(epoch)?;
    let result = feed.push(Packet {
        position,
        qpc_hns,
        frames: count as u32,
        flags: 0,
        bytes: Some(values),
    });
    if let Err(error) = result {
        android_platform::audio_diagnostic(&format!(
            "packet rejected: {error}; frames={count} position={position} time100ns={qpc_hns} stampFrame={} stampNs={}",
            stamp.frame, stamp.ns
        ));
        return Err(error);
    }
    Ok(count as u32)
}
pub(super) fn run(id: &str, control: Control) -> Result<()> {
    #[cfg(debug_assertions)]
    let mut startup = startup::Trace::new(matches!(control.plan, super::Capture::Recording(_)));
    let id = input_id(id)?;
    if control.stopped() {
        return Ok(());
    }
    let epoch = android_platform::microphone_capture_epoch();
    let (mut stream, format, capacity) = open(id, epoch)?;
    #[cfg(debug_assertions)]
    startup.mark(|p| &mut p.opened);
    if !control.prepared(format)? {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    startup.mark(|p| &mut p.prepared);
    let Some(start) = control.wait_capture() else {
        return Ok(());
    };
    #[cfg(debug_assertions)]
    startup.mark(|p| &mut p.commanded);
    if let CaptureStart::Recording(start) = &start {
        if !control.wait_until(
            control.plan.origin() + Duration::from_secs_f64(start.take.local_start_ms() / 1000.),
        ) {
            return Ok(());
        }
    }
    #[cfg(debug_assertions)]
    startup.mark(|p| &mut p.scheduled);
    let result = (|| {
        if control.stopped() {
            return Ok(());
        }
        permission(epoch)?;
        stream.route(id)?;
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.validated);
        let correlation = correlation(control.plan.origin())?;
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.correlated);
        let mut feed = match &start {
            CaptureStart::Recording(start) => {
                let mut timeline = Timeline::new(start.take.clone(), format, correlation)?;
                timeline.observe(start.observer.clone());
                Feed::Recording(timeline, start.samples.clone())
            }
            CaptureStart::Live(observer) => Feed::Live(LiveTimeline::new(
                control.plan.origin(),
                format,
                correlation,
                observer.clone(),
            )?),
        };
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.fed);
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.requesting);
        native("Android-Mikrofon starten", unsafe {
            AAudioStream_requestStart(stream.raw)
        })?;
        stream.started = true;
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.requested);
        if !stream.wait_state(AAUDIO_STREAM_STATE_STARTED as i32, Some(&control))? {
            return Ok(());
        }
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.started);
        // Initial timestamps become valid asynchronously. Do not invent a
        // read-arrival timestamp or discard audio while waiting for the clock.
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut last_stamp = loop {
            if let Some(stamp) = stamp(&stream)? {
                break stamp;
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            if !control.wait_until(Instant::now() + Duration::from_millis(10)) {
                return Ok(());
            }
        };
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.stamped);
        if !control.running()? {
            return Ok(());
        }
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.running);
        let mut buffer = vec![0f32; 1024 * usize::from(format.settings().channels)];
        #[cfg(debug_assertions)]
        startup.mark(|p| &mut p.buffered);
        let mut last_data = Instant::now();
        while !control.stopped() {
            stream.route(id)?;
            let xruns = unsafe { AAudioStream_getXRunCount(stream.raw) };
            if xruns < 0 {
                return Err(Error::Platform("Android-Audiopuffer", xruns));
            }
            if xruns > 0 {
                android_platform::audio_diagnostic(&format!("input overrun count={xruns}"));
                return Err(Error::Timestamp);
            }
            last_stamp = stamp(&stream)?.ok_or(Error::Timestamp)?;
            #[cfg(debug_assertions)]
            if startup.phases.reading.is_none() {
                startup.mark(|p| &mut p.reading);
            }
            let count = read(
                &stream,
                epoch,
                format,
                &mut buffer,
                20_000_000,
                last_stamp,
                &mut feed,
            );
            #[cfg(debug_assertions)]
            if startup.phases.read.is_none() {
                startup.mark(|p| &mut p.read);
            }
            if count? > 0 {
                last_data = Instant::now();
            } else if last_data.elapsed() > Duration::from_secs(2) {
                return Err(Error::Timeout);
            }
        }
        stream.stop()?;
        // Preserve already captured tail for a normal recording stop. Bound the
        // total drain to the negotiated buffer; a never-empty driver is invalid.
        if matches!(feed, Feed::Recording(..)) {
            let mut total = 0;
            loop {
                let n = read(
                    &stream,
                    epoch,
                    format,
                    &mut buffer,
                    0,
                    last_stamp,
                    &mut feed,
                )?;
                if n == 0 {
                    break;
                }
                total += n;
                if total > capacity {
                    return Err(Error::Input);
                }
            }
        }
        Ok(())
    })();
    let stopped = stream.stop();
    let closed = stream.close();
    let result = result.and(stopped).and(closed);
    if result.is_err() {
        if let CaptureStart::Recording(start) = &start {
            start.samples.fail(audio_worker::Error::Interrupted);
        }
    }
    result
}
