//! Bounded encoder mechanics shared by separately typed Camera and Screen owners. The source tap keeps
//! one replaceable small NV12 image; original pixels/writers are independent.
use super::{
    video_encoder::{self, Settings},
    video_source::{Color, Observer},
};
use localtake_native_core::live::{Camera, Screen, Stop, Video};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Live camera pictures per second. 15 made remote cameras visibly choppier
/// than a browser participant's (Paul, 02.12.); cameras deliver 30.
const RATE: u32 = 30;
/// Shared screens stay at 15: a 4K BT.709 conversion alone takes ~74 ms.
const SCREEN_RATE: u32 = 15;
fn live_rate(screen: bool) -> u32 {
    if screen { SCREEN_RATE } else { RATE }
}
const BITRATE: u32 = 750_000;
/// Shared screens carry text: 720p live at least (Paul, 24.11.: 640x360 was
/// unreadable), stepping up to the source, at most 4K (Paul, 25.11.).
const SCREEN_BITRATE: u32 = 2_500_000;
/// Adaptive live (Paul, 25.11.): the encoder follows its share of the link
/// estimate within the band of its current size step, and steps up to the
/// source quality when the link carries it. Without an estimate (no peer
/// yet) the base step and its profile rate apply unchanged.
/// (width, height, min rate, max rate, share to step up into, share below
/// which the step is left). Step up after `UP_CHECKS` steady seconds, down at
/// once. Sizes are capped by the source; equal sizes collapse.
type StepRow = (u32, u32, u32, u32, u64, u64);
const CAMERA_STEPS: [StepRow; 3] = [
    (640, 360, 150_000, 1_200_000, 0, 0),
    (1280, 720, 600_000, 2_500_000, 1_500_000, 1_000_000),
    (1920, 1080, 1_200_000, 5_000_000, 3_000_000, 2_000_000),
];
const SCREEN_STEPS: [StepRow; 4] = [
    (1280, 720, 300_000, 4_000_000, 0, 0),
    (1920, 1080, 1_000_000, 6_000_000, 2_500_000, 1_600_000),
    (2560, 1440, 2_000_000, 9_000_000, 4_500_000, 3_000_000),
    (3840, 2160, 4_000_000, 16_000_000, 8_000_000, 5_500_000),
];
const UP_CHECKS: u32 = 5;
/// One live size step with its rate band and switch thresholds.
#[derive(Clone, Copy, PartialEq)]
struct Step {
    output: Settings,
    min: u32,
    max: u32,
    up: u64,
    down: u64,
}
/// Largest size within `max_w` x `max_h` with the source's aspect ratio, never
/// enlarged, even dimensions.
fn fit(input: Settings, max_w: u32, max_h: u32) -> (u32, u32) {
    let (w, h) = (u64::from(input.width), u64::from(input.height));
    let (mw, mh) = (u64::from(max_w), u64::from(max_h));
    if w <= mw && h <= mh {
        (input.width, input.height)
    } else if w * mh >= h * mw {
        (max_w, (h * mw / w) as u32 & !1)
    } else {
        ((w * mh / h) as u32 & !1, max_h)
    }
}
fn steps(input: Settings, screen: bool) -> Result<Vec<Step>, video_encoder::Error> {
    input.frame_bytes()?;
    let table: &[StepRow] = if screen { &SCREEN_STEPS } else { &CAMERA_STEPS };
    let mut out: Vec<Step> = Vec::with_capacity(table.len());
    for (i, &(w, h, min, max, up, down)) in table.iter().enumerate() {
        let (width, height) = fit(input, w, h);
        if out
            .last()
            .is_some_and(|s| (s.output.width, s.output.height) == (width, height))
        {
            continue;
        }
        let bitrate = match (i, screen) {
            (0, true) => SCREEN_BITRATE,
            (0, false) => BITRATE,
            _ => (up as u32).clamp(min, max),
        };
        let output = Settings {
            width,
            height,
            rate_num: live_rate(screen),
            rate_den: 1,
            bitrate,
        };
        output.frame_bytes()?;
        out.push(Step {
            output,
            min,
            max,
            up,
            down,
        });
    }
    Ok(out)
}
/// Audio (Opus with packet overhead) is served first.
const AUDIO_RESERVE: u64 = 80_000;
/// Encoder overshoot and RTP/SRTP overhead stay below the estimate (percent).
const HEADROOM_PERCENT: u64 = 85;
/// Running camera/screen encoders, for splitting one link between them.
static ACTIVE: [std::sync::atomic::AtomicUsize; 2] = [
    std::sync::atomic::AtomicUsize::new(0),
    std::sync::atomic::AtomicUsize::new(0),
];
struct Active(usize);
impl Active {
    fn new(screen: bool) -> Self {
        let index = usize::from(screen);
        ACTIVE[index].fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        Self(index)
    }
    fn other(&self) -> bool {
        ACTIVE[1 - self.0].load(std::sync::atomic::Ordering::Acquire) > 0
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        ACTIVE[self.0].fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}
/// This feed's encoder rate for a link estimate (bits/s for the whole
/// connection). Camera and screen split what remains after audio, the
/// screen (text) taking the larger part when both run.
#[cfg(test)]
pub(crate) fn live_bitrate(target: Option<u64>, screen: bool, both: bool) -> u32 {
    let row = if screen { SCREEN_STEPS[0] } else { CAMERA_STEPS[0] };
    let step = Step {
        output: Settings {
            width: row.0,
            height: row.1,
            rate_num: live_rate(screen),
            rate_den: 1,
            bitrate: if screen { SCREEN_BITRATE } else { BITRATE },
        },
        min: row.2,
        max: row.3,
        up: row.4,
        down: row.5,
    };
    step_bitrate(target, screen, both, &step)
}
/// Unclamped share of the link for this feed (None without an estimate).
fn live_share(target: Option<u64>, screen: bool, both: bool) -> Option<u64> {
    let share_percent = match (both, screen) {
        (false, _) => 100,
        (true, true) => 65,
        (true, false) => 35,
    };
    target.map(|t| t.saturating_sub(AUDIO_RESERVE) / 100 * HEADROOM_PERCENT / 100 * share_percent)
}
/// The encoder rate within a step: its share of the link, clamped to the
/// step's band; the step's own rate without an estimate.
fn step_bitrate(target: Option<u64>, screen: bool, both: bool, step: &Step) -> u32 {
    match live_share(target, screen, both) {
        None => step.output.bitrate,
        Some(bps) => bps.clamp(u64::from(step.min), u64::from(step.max)) as u32,
    }
}
#[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
#[path = "live_camera/codec.rs"]
pub(crate) mod codec;
#[cfg(any(windows, test))]
#[path = "live_camera/screen_color.rs"]
mod screen_color;
struct Frame {
    revision: u64,
    at_us: u64,
    /// The live size this picture was reduced to (the camera may step).
    output: Settings,
    bytes: Vec<u8>,
}
struct Queue {
    closed: bool,
    reset: bool,
    revision: Option<u64>,
    failed_revision: Option<u64>,
    anchor: u64,
    next_us: u64,
    latest: Option<Frame>,
    stop: Option<Stop>,
    held: Option<Frame>,
}
struct Mailbox {
    queue: Mutex<Queue>,
    wake: Condvar,
    camera: Video,
    screen_origin: Option<Instant>,
    label: &'static str,
    #[cfg(test)]
    packets: Mutex<Vec<(u64, bool, usize)>>,
    input: Settings,
    /// Live size steps, smallest first (one when the source is small).
    steps: Vec<Step>,
    /// Index into `steps`, chosen by the encoder loop from the link.
    level: std::sync::atomic::AtomicUsize,
}
impl Mailbox {
    fn output(&self) -> Settings {
        let level = self.level.load(std::sync::atomic::Ordering::Acquire);
        self.steps[level.min(self.steps.len() - 1)].output
    }
    /// Step of a picture size (the base step if unknown).
    fn step_of(&self, output: &Settings) -> usize {
        self.steps
            .iter()
            .position(|s| (s.output.width, s.output.height) == (output.width, output.height))
            .unwrap_or(0)
    }
}
#[derive(Clone)]
pub(crate) struct Input {
    mailbox: Arc<Mailbox>,
}
pub(crate) struct Worker {
    mailbox: Arc<Mailbox>,
    thread: Option<JoinHandle<()>>,
    joining: Option<tokio::task::JoinHandle<()>>,
    joined: Arc<(Mutex<Option<bool>>, Condvar)>,
}
pub(crate) struct Views {
    pub(crate) preview: Option<Arc<dyn Observer>>,
    pub(crate) live: Option<Input>,
}
impl Observer for Views {
    fn frame(&self, settings: Settings, color: Color, at_us: u64, bytes: &[u8]) {
        if let Some(live) = &self.live {
            live.frame(settings, at_us, bytes);
        }
        if let Some(preview) = &self.preview {
            preview.frame(settings, color, at_us, bytes);
        }
    }
    fn close(&self) {
        if let Some(live) = &self.live {
            live.close();
        }
        if let Some(preview) = &self.preview {
            preview.close();
        }
    }
}
pub(crate) fn profile(input: Settings) -> Result<Settings, video_encoder::Error> {
    input.frame_bytes()?;
    let (width, height) = if input.width <= 640 && input.height <= 360 {
        (input.width, input.height)
    } else if u64::from(input.width) * 360 >= u64::from(input.height) * 640 {
        (
            640,
            (u64::from(input.height) * 640 / u64::from(input.width)) as u32 & !1,
        )
    } else {
        (
            (u64::from(input.width) * 360 / u64::from(input.height)) as u32 & !1,
            360,
        )
    };
    let output = Settings {
        width,
        height,
        rate_num: RATE,
        rate_den: 1,
        bitrate: BITRATE,
    };
    output.frame_bytes()?;
    Ok(output)
}
/// Screen downscaling averages each output pixel's luma area so thin text
/// survives (point sampling dropped every other line of a 4K screen).
fn resize_averaged(input: Settings, output: Settings, bytes: &[u8]) -> Option<Vec<u8>> {
    if input.frame_bytes().ok()? != bytes.len() {
        return None;
    }
    let (iw, ih, ow, oh) = (
        input.width as usize,
        input.height as usize,
        output.width as usize,
        output.height as usize,
    );
    if (iw, ih) == (ow, oh) {
        return Some(bytes.to_vec());
    }
    let mut out = vec![0; output.frame_bytes().ok()?];
    for y in 0..oh {
        let (sy, sy_end) = (y * ih / oh, ((y + 1) * ih / oh).max(y * ih / oh + 1));
        for x in 0..ow {
            let (sx, sx_end) = (x * iw / ow, ((x + 1) * iw / ow).max(x * iw / ow + 1));
            let mut total = 0u32;
            for row in sy..sy_end {
                total += bytes[row * iw + sx..row * iw + sx_end].iter().map(|v| u32::from(*v)).sum::<u32>();
            }
            let count = ((sy_end - sy) * (sx_end - sx)) as u32;
            out[y * ow + x] = ((total + count / 2) / count) as u8;
        }
    }
    for y in 0..oh / 2 {
        for x in 0..ow / 2 {
            let from = iw * ih + (y * (ih / 2) / (oh / 2)) * iw + (x * (iw / 2) / (ow / 2)) * 2;
            let to = ow * oh + y * ow + x * 2;
            out[to..to + 2].copy_from_slice(&bytes[from..from + 2]);
        }
    }
    Some(out)
}
/// The live room needs Constrained Baseline (constraint_set1). Some Android
/// encoders (Pixel 8, Paul 02.12.: "H.264-Konfiguration nicht unterstützt")
/// mark plain Baseline even though MediaCodec encoders never use what
/// Constrained Baseline excludes (FMO, ASO, redundant slices), so the flag
/// states a fact of their stream. Only the live description is adjusted;
/// originals keep the encoder's own SPS. Other platforms pass unchanged.
fn live_description(description: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    // avcC: version, profile, constraints, level, 0xff, 0xe1, SPS length,
    // SPS (NAL header, profile, constraints, ...).
    let applies = cfg!(any(target_os = "android", test))
        && description.len() > 10
        && description[0] == 1
        && description[1] == 66
        && description[5] == 0xe1
        && description[9] == 66
        && description[2] == description[10]
        && description[2] & 0x40 == 0;
    if !applies {
        return std::borrow::Cow::Borrowed(description);
    }
    let mut owned = description.to_vec();
    owned[2] |= 0x40;
    owned[10] |= 0x40;
    std::borrow::Cow::Owned(owned)
}
fn resize(input: Settings, output: Settings, bytes: &[u8]) -> Option<Vec<u8>> {
    if input.frame_bytes().ok()? != bytes.len() {
        return None;
    }
    let (iw, ih, ow, oh) = (
        input.width as usize,
        input.height as usize,
        output.width as usize,
        output.height as usize,
    );
    if (iw, ih) == (ow, oh) {
        return Some(bytes.to_vec());
    }
    let mut out = vec![0; output.frame_bytes().ok()?];
    for y in 0..oh {
        for x in 0..ow {
            out[y * ow + x] = bytes[(y * ih / oh) * iw + x * iw / ow];
        }
    }
    for y in 0..oh / 2 {
        for x in 0..ow / 2 {
            let from = iw * ih + (y * (ih / 2) / (oh / 2)) * iw + (x * (iw / 2) / (ow / 2)) * 2;
            let to = ow * oh + y * ow + x * 2;
            out[to..to + 2].copy_from_slice(&bytes[from..from + 2]);
        }
    }
    Some(out)
}
impl Mailbox {
    fn failed(&self, revision: u64, error: &video_encoder::Error) {
        // Retire publication before a potentially slow native codec Drop.
        // A late failure must not clear a newer user revision or its queue.
        // Keep a cause the core already reported (e.g. a refused H.264
        // configuration, 27.11.); otherwise name the encoder's own error
        // (Pixel 8, 02.12.: the generic text alone left no cause).
        let reported = self.camera.state().error;
        #[allow(unused_mut)]
        let mut cause = if reported.is_empty() { error.to_string() } else { reported };
        // Android: the Java exception behind a JNI failure, cleared on this
        // same worker thread (03.12.: the code alone named no cause).
        #[cfg(target_os = "android")]
        if let Some(thrown) = super::video_encoder::android::take_last_exception() {
            cause = format!("{cause} {}", thrown.chars().take(100).collect::<String>());
        }
        self.camera.failed(
            revision,
            &format!(
                "{} fehlgeschlagen{}. Live pausieren und fortsetzen. Der neue Versuch wartet auf die Codec-Freigabe; die Originalaufnahme läuft getrennt weiter.",
                self.label,
                if cause.is_empty() { String::new() } else { format!(" ({cause})") }
            ),
        );
        let stop = {
            let mut q = self.queue.lock().unwrap();
            q.failed_revision = Some(revision);
            if q.revision == Some(revision) {
                q.latest = None;
                q.held = None;
                q.reset = true;
                q.stop.take()
            } else {
                None
            }
        };
        if let Some(stop) = stop {
            stop.close();
        }
        self.wake.notify_all();
    }
    fn close(&self) {
        let stop = {
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.closed = true;
            q.latest = None;
            q.held = None;
            q.stop.take()
        };
        if let Some(stop) = stop {
            stop.close();
        }
        self.wake.notify_all();
    }
    fn next(&self) -> Option<Option<Frame>> {
        let mut q = self.queue.lock().unwrap();
        loop {
            if q.closed {
                return None;
            }
            if q.reset {
                q.reset = false;
                return Some(None);
            }
            if let Some(frame) = q.latest.take() {
                return Some(Some(frame));
            }
            if let Some(origin) = self.screen_origin {
                if q.held
                    .as_ref()
                    .is_some_and(|f| self.camera.capture_revision() != Some(f.revision))
                {
                    q.held = None;
                    q.revision = None;
                    return Some(None);
                }
                if let Some(held) = &mut q.held {
                    let now = u64::try_from(origin.elapsed().as_micros()).ok()?;
                    if now.saturating_sub(held.at_us) >= 500_000 {
                        held.at_us = now;
                        return Some(Some(Frame {
                            revision: held.revision,
                            at_us: now,
                            output: held.output,
                            bytes: held.bytes.clone(),
                        }));
                    }
                }
                let wait = q.held.as_ref().map_or(Duration::from_millis(500), |f| {
                    let now = origin.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
                    Duration::from_micros(500_000u64.saturating_sub(now.saturating_sub(f.at_us)))
                });
                q = self.wake.wait_timeout(q, wait).unwrap().0;
            } else {
                q = self.wake.wait(q).unwrap();
            }
        }
    }
}
impl Input {
    /// Only a separately typed Screen mailbox on this exact room clock may
    /// receive an Android original tap. Camera mailboxes never qualify.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn screen_scope(&self, origin: Instant) -> bool {
        self.mailbox.screen_origin == Some(origin)
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn screen_revision(&self, origin: Instant) -> Option<u64> {
        self.screen_scope(origin)
            .then(|| self.mailbox.camera.capture_revision())
            .flatten()
    }
    pub(crate) fn frame(&self, settings: Settings, at_us: u64, bytes: &[u8]) {
        self.frame_at_revision(settings, at_us, bytes, None);
    }
    pub(crate) fn frame_at_revision(
        &self,
        settings: Settings,
        at_us: u64,
        bytes: &[u8],
        expected: Option<u64>,
    ) {
        // Screen live timestamps are presentation time on the room clock.
        // Original source/QPC timestamps remain untouched by this lossy tap.
        let at_us = self.mailbox.screen_origin.map_or(at_us, |origin| {
            origin.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
        });
        let Some(revision) = self.mailbox.camera.capture_revision() else {
            if let Ok(mut q) = self.mailbox.queue.try_lock() {
                if q.revision.take().is_some() {
                    q.latest = None;
                    q.held = None;
                    q.reset = true;
                    self.mailbox.wake.notify_one();
                }
            }
            return;
        };
        if expected.is_some_and(|r| r != revision) {
            return;
        }
        if settings.width != self.mailbox.input.width
            || settings.height != self.mailbox.input.height
        {
            return;
        }
        {
            let Ok(mut q) = self.mailbox.queue.try_lock() else {
                return;
            };
            if q.closed || q.failed_revision == Some(revision) {
                return;
            }
            if q.revision != Some(revision) {
                q.revision = Some(revision);
                q.anchor = at_us;
                q.next_us = at_us;
                q.latest = None;
                q.held = None;
                q.reset = true;
            }
            // A camera at the live rate jitters around its slot; a quarter
            // interval of tolerance keeps every picture instead of dropping
            // the early ones (which halved 30 fps). An early picture takes
            // its slot, so the cadence stays on the grid.
            let rate = u128::from(live_rate(self.mailbox.screen_origin.is_some()));
            let interval = (1_000_000 / rate) as u64;
            if at_us.saturating_add(interval / 4) < q.next_us {
                return;
            }
            let slot = at_us.max(q.next_us);
            let elapsed = slot.saturating_sub(q.anchor);
            let mut next = (u128::from(elapsed) * rate / 1_000_000) + 1;
            let at = |n: u128| q.anchor.saturating_add((n * 1_000_000 / rate) as u64);
            if at(next) <= slot {
                next += 1;
            }
            q.next_us = at(next);
        }
        let output = self.mailbox.output();
        let resized = if self.mailbox.screen_origin.is_some() {
            resize_averaged(self.mailbox.input, output, bytes)
        } else {
            resize(self.mailbox.input, output, bytes)
        };
        let Some(bytes) = resized else {
            return;
        };
        let Ok(mut q) = self.mailbox.queue.try_lock() else {
            return;
        };
        if q.closed
            || q.failed_revision == Some(revision)
            || q.revision != Some(revision)
            || self.mailbox.camera.capture_revision() != Some(revision)
        {
            return;
        }
        if self.mailbox.screen_origin.is_some() {
            q.held = Some(Frame {
                revision,
                at_us,
                output,
                bytes: bytes.clone(),
            });
        }
        q.latest = Some(Frame {
            revision,
            at_us,
            output,
            bytes,
        });
        self.mailbox.wake.notify_one();
    }
    pub(crate) fn close(&self) {
        self.mailbox.close();
    }
    pub(crate) fn views_at_revision(
        self,
        revision: u64,
        preview: Option<Arc<dyn Observer>>,
    ) -> Arc<dyn Observer> {
        Arc::new(RevisionViews {
            input: self,
            revision,
            preview,
        })
    }
}
struct RevisionViews {
    input: Input,
    revision: u64,
    preview: Option<Arc<dyn Observer>>,
}
impl Observer for RevisionViews {
    fn frame(&self, settings: Settings, color: Color, at_us: u64, bytes: &[u8]) {
        self.input
            .frame_at_revision(settings, at_us, bytes, Some(self.revision));
        if let Some(preview) = &self.preview {
            if self.input.mailbox.camera.capture_revision() == Some(self.revision) {
                preview.frame(settings, color, at_us, bytes);
            } else {
                preview.close();
            }
        }
    }
    fn close(&self) {
        self.input.close();
        if let Some(preview) = &self.preview {
            preview.close();
        }
    }
}
struct Retire(Arc<Mailbox>);
impl Drop for Retire {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let revision = self
                .0
                .queue
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .revision;
            if let Some(revision) = revision {
                self.0.camera.failed(
                    revision,
                    &format!("{}-Thread vorzeitig beendet.", self.0.label),
                );
            }
        }
        self.0.close();
    }
}

/// Own view of the shared screen (Windows, Paul 25.11.: "das geteilte Bild
/// trotzdem im Fenster sehen"). Display only: the converted live picture,
/// reduced for the UI, at most ten per second. Never an original or a source.
#[cfg(windows)]
pub(crate) mod own_screen {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    pub(crate) struct Picture {
        pub(crate) serial: u64,
        pub(crate) at: Instant,
        pub(crate) width: u32,
        pub(crate) height: u32,
        pub(crate) rgb: Vec<u8>,
    }
    struct Raw {
        serial: u64,
        at: Instant,
        width: usize,
        height: usize,
        nv12: Vec<u8>,
    }
    struct State {
        serial: u64,
        raw: Option<Raw>,
    }
    static STATE: Mutex<State> = Mutex::new(State {
        serial: 0,
        raw: None,
    });
    const MAX_W: usize = 960;
    const MAX_H: usize = 540;
    /// `nv12`: limited-range BT.709-matrix NV12 with display (sRGB) transfer,
    /// exactly what the live encoder receives. The encoder thread only copies
    /// (at most ten per second); conversion happens on the UI side.
    pub(crate) fn offer(width: u32, height: u32, nv12: &[u8]) {
        let (w, h) = (width as usize, height as usize);
        if w < 2 || h < 2 || nv12.len() != w * h * 3 / 2 {
            return;
        }
        let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if s
            .raw
            .as_ref()
            .is_some_and(|p| p.at.elapsed() < Duration::from_millis(100))
        {
            return;
        }
        s.serial = s.serial.wrapping_add(1);
        s.raw = Some(Raw {
            serial: s.serial,
            at: Instant::now(),
            width: w,
            height: h,
            nv12: nv12.to_vec(),
        });
    }
    /// The latest picture as RGB if it is newer than `seen`.
    pub(crate) fn newer(seen: u64) -> Option<Picture> {
        let (serial, at, w, h, nv12) = {
            let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
            let raw = s.raw.as_ref().filter(|p| p.serial != seen)?;
            (raw.serial, raw.at, raw.width, raw.height, raw.nv12.clone())
        };
        let step = w.div_ceil(MAX_W).max(h.div_ceil(MAX_H)).max(1);
        let (ow, oh) = (w / step, h / step);
        let mut rgb = Vec::with_capacity(ow * oh * 3);
        for y in 0..oh {
            for x in 0..ow {
                let (sx, sy) = (x * step, y * step);
                let mut luma = 0u32;
                for row in sy..sy + step {
                    for col in sx..sx + step {
                        luma += u32::from(nv12[row * w + col]);
                    }
                }
                let c = (luma / (step * step) as u32) as i32 - 16;
                let uv = w * h + (sy / 2) * w + (sx / 2) * 2;
                let (d, e) = (i32::from(nv12[uv]) - 128, i32::from(nv12[uv + 1]) - 128);
                let px = |v: i32| ((v + 128) >> 8).clamp(0, 255) as u8;
                rgb.push(px(298 * c + 459 * e));
                rgb.push(px(298 * c - 55 * d - 136 * e));
                rgb.push(px(298 * c + 541 * d));
            }
        }
        Some(Picture {
            serial,
            at,
            width: ow as u32,
            height: oh as u32,
            rgb,
        })
    }
    /// Age of the latest picture; None when nothing was shared yet.
    pub(crate) fn age() -> Option<Duration> {
        let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        s.raw.as_ref().map(|p| p.at.elapsed())
    }
    #[cfg(test)]
    #[test]
    fn own_view_is_reduced_throttled_and_keeps_neutral_and_primary_colors() {
        // 2000x200 limited NV12: left half neutral grey (Y 126), right half
        // pure red (Y 63, Cb 102, Cr 240 in BT.709 limited range).
        let (w, h) = (2000usize, 200usize);
        let mut nv12 = vec![0u8; w * h * 3 / 2];
        for y in 0..h {
            for x in 0..w {
                nv12[y * w + x] = if x < w / 2 { 126 } else { 63 };
            }
        }
        for y in 0..h / 2 {
            for x in (0..w).step_by(2) {
                let at = w * h + y * w + x;
                let (u, v) = if x < w / 2 { (128, 128) } else { (102, 240) };
                nv12[at] = u;
                nv12[at + 1] = v;
            }
        }
        offer(w as u32, h as u32, &nv12);
        let first = newer(0).unwrap();
        // Reduced to fit 960x540, aspect kept.
        assert_eq!((first.width, first.height), (666, 66));
        assert_eq!(first.rgb.len(), 666 * 66 * 3);
        let grey = &first.rgb[..3];
        assert!(grey.iter().all(|c| (127..=129).contains(c)), "{grey:?}");
        let red = &first.rgb[(665 * 3)..(666 * 3)];
        assert!(red[0] >= 250 && red[1] <= 5 && red[2] <= 5, "{red:?}");
        // Nothing newer for the same serial; a second offer within 100 ms is
        // dropped, so the encoder thread copies at most ten per second.
        assert!(newer(first.serial).is_none());
        offer(w as u32, h as u32, &nv12);
        assert!(newer(first.serial).is_none());
        assert!(age().unwrap() < Duration::from_secs(2));
        // Malformed input is ignored.
        offer(4, 4, &[0; 3]);
        assert!(newer(first.serial).is_none());
    }
}

#[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
fn run(mailbox: &Mailbox, factory: codec::Factory) -> Result<(), (u64, video_encoder::Error)> {
    use super::video_encoder::Time;
    struct Encoding {
        encoder: codec::Encoder,
        source: Option<localtake_native_core::live::Source>,
        revision: u64,
        next_key_us: u64,
        active: Active,
        bitrate: u32,
        rate_at_us: u64,
        /// Size this encoder (and its SPS) was created for.
        output: Settings,
        /// End of the encoder's own seamless timeline (see below).
        end_us: Option<u64>,
        /// (encoder time, capture time) of pictures awaiting their packet.
        times: std::collections::VecDeque<(u64, u64)>,
    }
    let screen = mailbox.screen_origin.is_some();
    let size = |s: &Settings| (s.width, s.height);
    let stepped = mailbox.steps.len() > 1;
    let mut up_checks = 0u32;
    let mut encoding: Option<Encoding> = None;
    // (revision, time) of the last encoded picture. A picture is encoded as
    // soon as it arrives; waiting for the following picture to learn its exact
    // duration held every live picture back one interval (67 ms at 15 fps,
    // 02.12.). Encoders require a seamless timeline (each picture starts where
    // the previous one ended), so each picture gets the interval before it as
    // its duration on the encoder's own timeline, and its packet is mapped
    // back to the capture time (live H.264 has no reordering).
    let nominal = 1_000_000 / u64::from(live_rate(screen));
    let mut last: Option<(u64, u64)> = None;
    while let Some(event) = mailbox.next() {
        let Some(frame) = event else {
            last = None;
            encoding = None;
            continue;
        };
        if mailbox.camera.capture_revision() != Some(frame.revision) {
            last = None;
            encoding = None;
            continue;
        }
        if last.is_some_and(|(revision, _)| revision != frame.revision) {
            last = None;
            encoding = None;
        }
        // Not a picture after its predecessor (clock step back, or a gap
        // over a second): restart on a fresh encoder at the nominal duration.
        let duration = match last {
            None => nominal,
            Some((_, at)) => match frame.at_us.checked_sub(at) {
                Some(n) if n > 0 && n <= 1_000_000 => n,
                _ => {
                    encoding = None;
                    nominal
                }
            },
        };
        // A camera step changes the picture size: a new encoder with
        // its own SPS and keyframe replaces the old publication.
        if encoding
            .as_ref()
            .is_some_and(|e| size(&e.output) != size(&frame.output))
        {
            encoding = None;
        }
        // Keep the codec outside this fallible operation so its actual
        // destruction follows publication retirement on every failure.
        let result = (|| -> Result<(), video_encoder::Error> {
            if encoding.is_none() {
                let active = Active::new(screen);
                let step = mailbox.steps[mailbox.step_of(&frame.output)];
                let bitrate = step_bitrate(
                    mailbox.camera.link_target_bps(),
                    screen,
                    active.other(),
                    &step,
                );
                let settings = Settings {
                    bitrate,
                    ..frame.output
                };
                encoding = Some(Encoding {
                    encoder: factory.create(settings, screen)?,
                    source: None,
                    revision: frame.revision,
                    next_key_us: frame.at_us.saturating_add(2_000_000),
                    active,
                    bitrate,
                    rate_at_us: frame.at_us,
                    output: frame.output,
                    end_us: None,
                    times: std::collections::VecDeque::new(),
                });
                let e = encoding.as_mut().unwrap();
                e.encoder.prime()?;
                let description = live_description(e.encoder.description()?);
                e.source = mailbox
                    .camera
                    .source_at_revision(frame.revision, &description);
                let Some(source) = &e.source else {
                    if mailbox.camera.capture_revision() == Some(frame.revision)
                        && !mailbox.camera.state().error.is_empty()
                    {
                        return Err(video_encoder::Error::Bitstream);
                    }
                    encoding = None;
                    return Ok(());
                };
                let mut q = mailbox.queue.lock().unwrap();
                if q.closed {
                    source.stopper().close();
                    return Ok(());
                }
                q.stop = Some(source.stopper());
            }
            let e = encoding.as_mut().unwrap();
            let Encoding {
                encoder,
                source,
                revision,
                next_key_us,
                active,
                bitrate,
                rate_at_us,
                output,
                end_us,
                times,
            } = e;
            // Follow the link estimate once per second; ignore
            // changes below 8 % so the rate does not flutter. A
            // refused change keeps the frame rate (not a failure).
            if frame.at_us >= rate_at_us.saturating_add(1_000_000) {
                *rate_at_us = frame.at_us;
                let target = mailbox.camera.link_target_bps();
                let both = active.other();
                // Size step: up one step after steady headroom, down
                // at once to the highest step the link still carries.
                if stepped {
                    use std::sync::atomic::Ordering::{Acquire, Release};
                    let steps = &mailbox.steps;
                    let level = mailbox.level.load(Acquire).min(steps.len() - 1);
                    match live_share(target, screen, both) {
                        Some(s) if level + 1 < steps.len() && s >= steps[level + 1].up => {
                            up_checks += 1;
                            if up_checks >= UP_CHECKS {
                                mailbox.level.store(level + 1, Release);
                                up_checks = 0;
                            }
                        }
                        Some(s) if level > 0 && s < steps[level].down => {
                            let fits = (1..level).rev().find(|&i| s >= steps[i].down);
                            mailbox.level.store(fits.unwrap_or(0), Release);
                            up_checks = 0;
                        }
                        None if level > 0 => mailbox.level.store(0, Release),
                        _ => up_checks = 0,
                    }
                }
                let step = mailbox.steps[mailbox.step_of(output)];
                let want = step_bitrate(target, screen, both, &step);
                if want.abs_diff(*bitrate) > *bitrate / 12 && encoder.set_bitrate(want).is_ok() {
                    *bitrate = want;
                }
            }
            let revision = *revision;
            let source = source.as_mut().unwrap();
            // Only Windows' source-derived BT.709 Screen tap is converted.
            // The encoder advertises sRGB for these new live pixels; camera
            // inputs and durable originals retain their own color contract.
            #[cfg(windows)]
            let converted = mailbox
                .screen_origin
                .map(|_| screen_color::from_bt709(frame.output, &frame.bytes))
                .transpose()?;
            #[cfg(windows)]
            let bytes = converted.as_deref().unwrap_or(&frame.bytes);
            // Kept out of the synthetic codec timing tests; the tap
            // itself is covered by own_screen's own test.
            #[cfg(all(windows, not(test)))]
            if converted.is_some() {
                own_screen::offer(frame.output.width, frame.output.height, bytes);
            }
            #[cfg(not(windows))]
            let bytes = &frame.bytes;
            let recover = if screen && frame.at_us >= *next_key_us {
                encoder.request_keyframe()?;
                *next_key_us = frame.at_us.saturating_add(2_000_000);
                false
            } else {
                source.take_keyframe_request(revision)
            };
            let at = end_us.unwrap_or(frame.at_us);
            *end_us = Some(at + duration);
            if times.len() >= 64 {
                times.pop_front();
            }
            times.push_back((at, frame.at_us));
            encoder.push(
                bytes,
                Time {
                    timestamp_us: at,
                    duration_us: duration as u32,
                },
                recover,
                &mut |packet| {
                    // Packets leave in input order; skip pictures the encoder
                    // dropped and publish this one at its capture time.
                    let captured = loop {
                        match times.pop_front() {
                            Some((encoded, captured)) if encoded == packet.timestamp_us => {
                                break captured;
                            }
                            Some((encoded, _)) if encoded < packet.timestamp_us => {}
                            _ => return Err(video_encoder::Error::Timing),
                        }
                    };
                    source.frame_at_revision(revision, captured, packet.key, &packet.bytes);
                    #[cfg(test)]
                    {
                        let mut proof = mailbox.packets.lock().unwrap();
                        if proof.len() < 128 {
                            proof.push((captured, packet.key, packet.bytes.len()));
                        }
                    }
                    Ok(())
                },
            )?;
            if mailbox.camera.capture_revision() == Some(revision)
                && !mailbox.camera.state().error.is_empty()
            {
                return Err(video_encoder::Error::Bitstream);
            }
            Ok(())
        })();
        if let Err(error) = &result {
            mailbox.failed(frame.revision, error);
            last = None;
            encoding = None;
            continue;
        }
        last = Some((frame.revision, frame.at_us));
    }
    // Live has no durable tail. Drop releases the actual codec on this owning
    // thread; close retired its source before waiting for actual destruction.
    Ok(())
}
#[cfg(not(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test)))]
fn run(mailbox: &Mailbox) -> Result<(), (u64, video_encoder::Error)> {
    Err((
        mailbox.camera.capture_revision().unwrap_or(0),
        video_encoder::Error::Platform("Live-Video auf dieser Plattform", -1),
    ))
}

impl Worker {
    pub(crate) fn spawn(camera: Camera, settings: Settings) -> Result<(Self, Input), String> {
        Self::spawn_video((*camera).clone(), settings, None, "Live-Kamera")
    }
    #[cfg(any(windows, target_os = "android", test))]
    pub(crate) fn spawn_screen(
        screen: Screen,
        settings: Settings,
        origin: Instant,
    ) -> Result<(Self, Input), String> {
        Self::spawn_video((*screen).clone(), settings, Some(origin), "Live-Screen")
    }
    fn spawn_video(
        camera: Video,
        settings: Settings,
        screen_origin: Option<Instant>,
        label: &'static str,
    ) -> Result<(Self, Input), String> {
        #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
        let factory = codec::Factory::current().map_err(|e| e.to_string())?;
        Self::spawn_owned(
            camera,
            settings,
            screen_origin,
            label,
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
            factory,
        )
    }
    fn spawn_owned(
        camera: Video,
        settings: Settings,
        screen_origin: Option<Instant>,
        label: &'static str,
        #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
        factory: codec::Factory,
    ) -> Result<(Self, Input), String> {
        let steps = steps(settings, screen_origin.is_some()).map_err(|e| e.to_string())?;
        let mailbox = Arc::new(Mailbox {
            queue: Mutex::new(Queue {
                closed: false,
                reset: false,
                revision: None,
                failed_revision: None,
                anchor: 0,
                next_us: 0,
                latest: None,
                stop: None,
                held: None,
            }),
            wake: Condvar::new(),
            camera,
            screen_origin,
            label,
            #[cfg(test)]
            packets: Mutex::new(Vec::new()),
            input: settings,
            steps,
            level: std::sync::atomic::AtomicUsize::new(0),
        });
        let owner = mailbox.clone();
        let thread = std::thread::Builder::new()
            .name(label.into())
            .spawn(move || {
                let _retire = Retire(owner.clone());
                if let Err((revision, _)) = run(
                    &owner,
                    #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios", test))]
                    factory,
                ) {
                    owner.camera.failed(
                        revision,
                        &format!("{} ist auf dieser Plattform nicht verfügbar; die Originalaufnahme läuft getrennt weiter.", owner.label),
                    );
                }
            })
            .map_err(|_| "Live-Worker konnte nicht gestartet werden.".to_owned())?;
        let input = Input {
            mailbox: mailbox.clone(),
        };
        Ok((
            Self {
                mailbox,
                thread: Some(thread),
                joining: None,
                joined: Arc::new((Mutex::new(None), Condvar::new())),
            },
            input,
        ))
    }
    pub(crate) fn request_close(&self) {
        self.mailbox.close();
    }
    #[cfg(test)]
    pub(crate) fn spawn_screen_test(
        screen: Screen,
        settings: Settings,
        origin: Instant,
        factory: codec::Test,
    ) -> Result<(Self, Input), String> {
        Self::spawn_owned(
            (*screen).clone(),
            settings,
            Some(origin),
            "Live-Screen",
            codec::Factory::Test(factory),
        )
    }
    #[cfg(test)]
    pub(crate) fn packet_proof(&self) -> Vec<(u64, bool, usize)> {
        self.mailbox.packets.lock().unwrap().clone()
    }
    pub(crate) async fn close(&mut self) {
        self.request_close();
        if self.joining.is_none() {
            if let Some(thread) = self.thread.take() {
                let joined = self.joined.clone();
                self.joining = Some(tokio::task::spawn_blocking(move || {
                    let result = thread.join().is_ok();
                    *joined.0.lock().unwrap() = Some(result);
                    joined.1.notify_all();
                }));
            }
        }
        if let Some(joining) = &mut self.joining {
            let _ = joining.await;
            self.joining = None;
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        } else {
            let mut done = self.joined.0.lock().unwrap();
            while done.is_none() {
                done = self.joined.1.wait(done).unwrap();
            }
        }
    }
}

#[cfg(test)]
#[path = "live_camera/recovery_tests.rs"]
mod recovery_tests;
#[cfg(test)]
#[path = "live_camera/screen_tests.rs"]
mod screen_tests;
#[cfg(test)]
#[path = "live_camera/tests.rs"]
pub(crate) mod tests;
#[cfg(test)]
mod live_description_tests {
    use super::live_description;
    #[test]
    fn plain_baseline_gains_constraint_set1_and_others_pass_unchanged() {
        // avcC with SPS [0x67, 66, 0x00, 30, ...] and a PPS.
        let plain = [1, 66, 0x00, 30, 0xff, 0xe1, 0, 4, 0x67, 66, 0x00, 30, 1, 0, 2, 0x68, 0xce];
        let fixed = live_description(&plain);
        assert_eq!(fixed[2], 0x40);
        assert_eq!(fixed[10], 0x40);
        assert_eq!(&fixed[..2], &plain[..2]);
        assert_eq!(&fixed[3..10], &plain[3..10]);
        assert_eq!(&fixed[11..], &plain[11..]);
        let constrained = [1, 66, 0xc0, 30, 0xff, 0xe1, 0, 4, 0x67, 66, 0xc0, 30, 1, 0, 2, 0x68, 0xce];
        assert!(matches!(live_description(&constrained), std::borrow::Cow::Borrowed(_)));
        let high = [1, 100, 0x00, 40, 0xff, 0xe1, 0, 4, 0x67, 100, 0x00, 40, 1, 0, 2, 0x68, 0xce];
        assert!(matches!(live_description(&high), std::borrow::Cow::Borrowed(_)));
    }
}
