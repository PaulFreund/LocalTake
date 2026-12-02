//! One replaceable preview picture, at most 1920x1080 / 30 fps, computed at the
//! size the UI shows it (area-averaged), so the software renderer draws it 1:1
//! without stair-steps or per-frame rescaling. No full-resolution copy, UI
//! objects, additional source, thread or timer. Original recording is separate.
use super::{
    video_encoder::Settings,
    video_source::{Color, Observer, Transfer},
};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, watch};
use uuid::Uuid;

pub(crate) struct Frame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    // sRGB-encoded code values for known Color; Unknown is diagnostic
    // luma only. The untagged Slint image does not establish monitor calibration.
    pub(crate) rgb: Vec<u8>,
    #[allow(dead_code)] // Source-time diagnostics in the paced probe, never a UI timer.
    pub(crate) at_us: u64,
    pub(crate) monochrome: bool,
}
#[derive(Clone)]
pub(crate) struct State {
    pub(crate) enabled: bool,
    pub(crate) idle_allowed: bool,
    pub(crate) error: String,
    pub(crate) label: String,
    pub(crate) frame: Option<Arc<Frame>>,
}
struct Inner {
    active: Option<Uuid>,
    next_us: Option<u64>,
    closed: bool,
    revision: u64,
    state: State,
    live_revision: Option<(localtake_native_core::live::Camera, u64)>,
    local_revision: Option<u64>,
    input_revision: u64,
    target: (u32, u32),
}
#[derive(Clone)]
pub(crate) struct Hub {
    inner: Arc<Mutex<Inner>>,
    changed: Arc<Notify>,
    inputs: watch::Sender<u64>,
}
pub(crate) struct Sink {
    hub: Hub,
    id: Uuid,
    live_revision: Option<(localtake_native_core::live::Camera, u64)>,
    local_revision: Option<u64>,
    interval_us: u64,
}
fn current(
    revision: &Option<(localtake_native_core::live::Camera, u64)>,
    local: Option<u64>,
    inner: &Inner,
) -> bool {
    revision
        .as_ref()
        .is_none_or(|(camera, revision)| camera.capture_revision() == Some(*revision))
        && local.is_none_or(|r| {
            !inner.closed
                && inner.state.enabled
                && inner.state.idle_allowed
                && inner.input_revision == r
        })
}
/// Minimum gap between preview pictures. Half a 30 fps frame period: device
/// timestamps jitter (the BRIO by up to 15 ms), and a 33 ms gap dropped every
/// early frame, so a 30 fps camera juddered. Caps conversion at about 60/s.
pub(crate) const PREVIEW_INTERVAL_US: u64 = 16_000;
pub(crate) const PREVIEW_WIDTH: u32 = 1920;
pub(crate) const PREVIEW_HEIGHT: u32 = 1080;
impl Hub {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                active: None,
                next_us: None,
                closed: false,
                revision: 0,
                state: State {
                    enabled: true,
                    idle_allowed: false,
                    error: String::new(),
                    label: String::new(),
                    frame: None,
                },
                live_revision: None,
                local_revision: None,
                input_revision: 0,
                target: (PREVIEW_WIDTH, PREVIEW_HEIGHT),
            })),
            changed: Arc::new(Notify::new()),
            inputs: watch::channel(0).0,
        }
    }
    pub(crate) fn snapshot(&self) -> State {
        let inner = self.inner.lock().unwrap();
        let mut state = inner.state.clone();
        if !current(&inner.live_revision, inner.local_revision, &inner) {
            state.frame = None;
            state.label.clear();
        }
        state
    }
    /// Physical pixel box the own picture is shown in; later frames fit it.
    /// An unknown (zero) size keeps the previous box.
    pub(crate) fn set_target(&self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.inner.lock().unwrap().target =
            (width.clamp(16, PREVIEW_WIDTH), height.clamp(16, PREVIEW_HEIGHT));
    }
    pub(crate) fn enabled(&self) -> bool {
        self.inner.lock().unwrap().state.enabled
    }
    pub(crate) fn input_updates(&self) -> watch::Receiver<u64> {
        self.inputs.subscribe()
    }
    pub(crate) fn capture_revision(&self) -> Option<u64> {
        let inner = self.inner.lock().unwrap();
        (!inner.closed && inner.state.enabled && inner.state.idle_allowed)
            .then_some(inner.input_revision)
    }
    pub(crate) fn set_idle_allowed(&self, allowed: bool) {
        let mut inner = self.inner.lock().unwrap();
        if inner.closed || inner.state.idle_allowed == allowed {
            return;
        }
        inner.state.idle_allowed = allowed;
        inner.state.error.clear();
        inner.state.frame = None;
        inner.revision += 1;
        inner.input_revision = inner.input_revision.wrapping_add(1);
        self.inputs.send_replace(inner.input_revision);
        self.changed.notify_one();
    }
    pub(crate) fn failed(&self, revision: u64, reason: &str) {
        let mut inner = self.inner.lock().unwrap();
        if inner.closed
            || !inner.state.enabled
            || !inner.state.idle_allowed
            || inner.input_revision != revision
        {
            return;
        }
        inner.state.error = reason
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        self.changed.notify_one();
    }
    /// Automatic "pause and resume" of the current local capture revision after
    /// its capture ended; the shown picture stays until the next one arrives.
    pub(crate) fn restart(&self, revision: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.closed
            || !inner.state.enabled
            || !inner.state.idle_allowed
            || inner.input_revision != revision
        {
            return false;
        }
        inner.state.error.clear();
        inner.input_revision = inner.input_revision.wrapping_add(1);
        self.inputs.send_replace(inner.input_revision);
        self.changed.notify_one();
        true
    }
    pub(crate) async fn changed(&self) {
        self.changed.notified().await;
    }
    pub(crate) fn source(&self, label: String) -> Arc<Sink> {
        self.source_with_revision(label, None, None)
    }
    /// Lobby device check before a room exists: same bounded thumbnail, but
    /// about 15 fps so movement is visible. Room previews keep 5 fps.
    pub(crate) fn lobby_source(&self, label: String) -> Arc<Sink> {
        self.source_with_revision(label, None, None)
    }
    pub(crate) fn live_source(
        &self,
        label: String,
        camera: localtake_native_core::live::Camera,
        revision: u64,
    ) -> Arc<Sink> {
        self.source_with_revision(label, Some((camera, revision)), None)
    }
    pub(crate) fn idle_source(&self, label: String, revision: u64) -> Arc<Sink> {
        self.source_with_revision(label, None, Some(revision))
    }
    fn source_with_revision(
        &self,
        label: String,
        live_revision: Option<(localtake_native_core::live::Camera, u64)>,
        local_revision: Option<u64>,
    ) -> Arc<Sink> {
        let id = Uuid::new_v4();
        let mut inner = self.inner.lock().unwrap();
        if !inner.closed {
            inner.active = Some(id);
            inner.next_us = None;
            inner.revision += 1;
            inner.state.label = label;
            inner.state.frame = None;
            inner.state.error.clear();
            inner.live_revision = live_revision.clone();
            inner.local_revision = local_revision;
            self.changed.notify_one();
        }
        Arc::new(Sink {
            hub: self.clone(),
            id,
            live_revision,
            local_revision,
            interval_us: PREVIEW_INTERVAL_US,
        })
    }
    pub(crate) fn set_enabled(&self, enabled: bool) {
        let mut inner = self.inner.lock().unwrap();
        if inner.closed {
            return;
        }
        inner.revision += 1;
        inner.state.enabled = enabled;
        inner.state.frame = None;
        inner.state.error.clear();
        inner.input_revision = inner.input_revision.wrapping_add(1);
        self.inputs.send_replace(inner.input_revision);
        self.changed.notify_one();
    }
    pub(crate) fn shutdown(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.closed = true;
        inner.active = None;
        inner.live_revision = None;
        inner.local_revision = None;
        inner.state.idle_allowed = false;
        inner.input_revision = inner.input_revision.wrapping_add(1);
        self.inputs.send_replace(inner.input_revision);
        inner.revision += 1;
        inner.state.frame = None;
        inner.state.label.clear();
        self.changed.notify_one();
    }
}
impl Observer for Sink {
    fn frame(&self, settings: Settings, color: Color, at_us: u64, bytes: &[u8]) {
        let (revision, target) = {
            let Ok(mut inner) = self.hub.inner.try_lock() else {
                return;
            };
            if inner.closed
                || inner.active != Some(self.id)
                || !inner.state.enabled
                || !current(&self.live_revision, self.local_revision, &inner)
                || inner.next_us.is_some_and(|next| at_us < next)
            {
                return;
            }
            inner.next_us = Some(at_us.saturating_add(self.interval_us));
            (inner.revision, inner.target)
        };
        let Some(frame) =
            thumbnail_with_transfer(settings, color, at_us, bytes, display_transfer(), target, true)
        else {
            return;
        };
        self.publish(revision, frame);
    }
    fn close(&self) {
        let mut inner = self.hub.inner.lock().unwrap();
        if inner.active == Some(self.id) {
            inner.active = None;
            inner.live_revision = None;
            inner.local_revision = None;
            inner.next_us = None;
            inner.revision += 1;
            inner.state.frame = None;
            inner.state.label.clear();
            self.hub.changed.notify_one();
        }
    }
}
impl Sink {
    fn publish(&self, revision: u64, frame: Frame) {
        let Ok(mut inner) = self.hub.inner.try_lock() else {
            return;
        };
        if inner.closed
            || inner.active != Some(self.id)
            || inner.revision != revision
            || !inner.state.enabled
            || !current(&self.live_revision, self.local_revision, &inner)
        {
            return;
        }
        inner.state.frame = Some(Arc::new(frame));
        self.hub.changed.notify_one();
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.close();
    }
}

/// Small pictures of the own sources that are not the live camera (Paul,
/// 25.11.: all own sources in the live view, also those only recorded).
/// Tapped from sources a take has open anyway; never opens a device, never
/// sent or written. Keyed by the generic track label ("Kamera 2").
pub(crate) mod side {
    use super::{Color, Frame, Observer, Settings};
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    static PICTURES: Mutex<BTreeMap<String, (Instant, Arc<Frame>)>> = Mutex::new(BTreeMap::new());
    /// At most five pictures per second and source, at tile size.
    const INTERVAL_US: u64 = 200_000;
    const SIZE: (u32, u32) = (480, 270);
    pub(crate) struct Sink {
        label: String,
        next_us: Mutex<Option<u64>>,
    }
    impl Sink {
        pub(crate) fn new(label: String) -> Self {
            Self {
                label,
                next_us: Mutex::new(None),
            }
        }
    }
    impl Observer for Sink {
        fn frame(&self, settings: Settings, color: Color, at_us: u64, bytes: &[u8]) {
            {
                let Ok(mut next) = self.next_us.try_lock() else {
                    return;
                };
                if next.is_some_and(|n| at_us < n) {
                    return;
                }
                *next = Some(at_us.saturating_add(INTERVAL_US));
            }
            let Some(frame) = super::thumbnail_with_transfer(
                settings,
                color,
                at_us,
                bytes,
                super::display_transfer(),
                SIZE,
                false,
            ) else {
                return;
            };
            if let Ok(mut pictures) = PICTURES.try_lock() {
                pictures.insert(self.label.clone(), (Instant::now(), Arc::new(frame)));
            }
        }
        fn close(&self) {
            PICTURES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.label);
        }
    }
    /// The latest picture of a source, if it is fresh (its take still runs).
    pub(crate) fn picture(label: &str) -> Option<Arc<Frame>> {
        let pictures = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
        pictures
            .get(label)
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(2))
            .map(|(_, frame)| frame.clone())
    }
}

#[path = "preview_display_lut.rs"]
mod display_lut;
// Exact precomputed samples: no first-frame powf work or heap table allocation.
fn display_transfer() -> &'static [u8; 4097] {
    &display_lut::TABLE
}

// Differential reference for exhaustive host/actual-Android validation and the
// opt-in paired benchmark. Ordinary builds contain only the static samples.
#[cfg(any(test, feature = "android-camera2-source-probe"))]
pub(crate) fn reference_display_transfer() -> Box<[u8; 4097]> {
    let mut table = Box::new([0; 4097]);
    for (i, value) in table.iter_mut().enumerate() {
        let code = i as f64 / 4096.0;
        let linear = if code < 0.081 {
            code / 4.5
        } else {
            ((code + 0.099) / 1.099).powf(1.0 / 0.45)
        };
        let srgb = if linear <= 0.0031308 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        *value = (255.0 * srgb).round().clamp(0.0, 255.0) as u8;
    }
    table
}

pub(crate) fn thumbnail(
    settings: Settings,
    color: Color,
    at_us: u64,
    bytes: &[u8],
) -> Option<Frame> {
    thumbnail_with_transfer(
        settings,
        color,
        at_us,
        bytes,
        display_transfer(),
        (PREVIEW_WIDTH, PREVIEW_HEIGHT),
        false,
    )
}

/// Remote display picture, bounded by the size of the tile that shows it.
pub(crate) fn thumbnail_within(
    settings: Settings,
    color: Color,
    bytes: &[u8],
    (max_w, max_h): (u32, u32),
) -> Option<Frame> {
    thumbnail_with_transfer(
        settings,
        color,
        0,
        bytes,
        display_transfer(),
        (max_w.min(PREVIEW_WIDTH), max_h.min(PREVIEW_HEIGHT)),
        false,
    )
}

#[cfg(feature = "android-camera2-source-probe")]
pub(crate) fn probe_thumbnail(
    settings: Settings,
    color: Color,
    at_us: u64,
    bytes: &[u8],
    table: &[u8; 4097],
) -> Option<Frame> {
    thumbnail_with_transfer(settings, color, at_us, bytes, table, (PREVIEW_WIDTH, PREVIEW_HEIGHT), false)
}

#[cfg(feature = "android-camera2-source-probe")]
pub(crate) fn probe_display_transfer_matches(table: &[u8; 4097]) -> bool {
    table == display_transfer()
}

fn thumbnail_with_transfer(
    settings: Settings,
    color: Color,
    at_us: u64,
    bytes: &[u8],
    display: &[u8; 4097],
    (max_w, max_h): (u32, u32),
    // The own preview also enlarges (bilinear) to the shown size: the software
    // renderer would otherwise enlarge a 720p room camera pixel by pixel.
    upscale: bool,
) -> Option<Frame> {
    if settings.frame_bytes().ok()? != bytes.len() {
        return None;
    }
    let (w, h) = (settings.width, settings.height);
    let (width, height) = if u64::from(w) * u64::from(max_h) > u64::from(h) * u64::from(max_w) {
        let width = if upscale { max_w } else { w.min(max_w) };
        (width, ((u64::from(h) * u64::from(width) / u64::from(w)) as u32).max(1))
    } else {
        let height = if upscale { max_h } else { h.min(max_h) };
        (((u64::from(w) * u64::from(height) / u64::from(h)) as u32).max(1), height)
    };
    let upscaling = width > w || height > h;
    // Downscaling averages every source luma sample of the output pixel's area
    // (box filter), so any ratio stays smooth instead of aliasing.
    let columns: Vec<u32> = (0..=width).map(|x| x * w / width).collect();
    let mut sums = vec![0_u32; if upscaling { 0 } else { w as usize }];
    // Enlarging: two source taps per output pixel centre and the weight of the
    // second one in 1/256.
    let taps = |n: u32, source: u32| -> Vec<(u32, u32, i32)> {
        (0..n)
            .map(|i| {
                let at = (i64::from(2 * i + 1) * i64::from(source) * 256 / i64::from(2 * n) - 128).max(0);
                let first = ((at >> 8) as u32).min(source - 1);
                (first, (first + 1).min(source - 1), (at & 255) as i32)
            })
            .collect()
    };
    let (xtaps, ytaps) = if upscaling { (taps(width, w), taps(height, h)) } else { (Vec::new(), Vec::new()) };
    let chroma_x: Vec<u32> = (0..width as usize)
        .map(|x| if upscaling { xtaps[x].0 } else { columns[x] })
        .collect();
    let mut lumas = vec![0_i32; width as usize];
    // Select outside the pixel loop; only the bounded thumbnail is converted.
    let (matrix, transfer) = match color {
        Color::Unknown => (None, None),
        Color::Bt601Limited(t) => (Some([76309, 104597, -25675, -53279, 132201, 16]), Some(t)),
        Color::Bt601Full(t) => (Some([65536, 91881, -22553, -46802, 116130, 0]), Some(t)),
        Color::Bt709Limited(t) => (Some([76309, 117489, -13975, -34925, 138438, 16]), Some(t)),
        Color::Bt709Full(t) => (Some([65536, 103206, -12276, -30679, 121609, 0]), Some(t)),
    };
    let table = (transfer == Some(Transfer::Bt709)).then_some(display);
    let mut rgb = vec![0; width as usize * height as usize * 3];
    for y in 0..height {
        let sy = if upscaling {
            let (y0, y1, fy) = ytaps[y as usize];
            let top = &bytes[(y0 * w) as usize..][..w as usize];
            let bottom = &bytes[(y1 * w) as usize..][..w as usize];
            for (luma, &(x0, x1, fx)) in lumas.iter_mut().zip(&xtaps) {
                let (x0, x1) = (x0 as usize, x1 as usize);
                let upper = i32::from(top[x0]) * (256 - fx) + i32::from(top[x1]) * fx;
                let lower = i32::from(bottom[x0]) * (256 - fx) + i32::from(bottom[x1]) * fx;
                *luma = (upper * (256 - fy) + lower * fy + 32768) >> 16;
            }
            y0
        } else {
            let (sy, sy_end) = (y * h / height, (y + 1) * h / height);
            sums.fill(0);
            for row in bytes[(sy * w) as usize..(sy_end * w) as usize].chunks_exact(w as usize) {
                for (sum, &value) in sums.iter_mut().zip(row) {
                    *sum += u32::from(value);
                }
            }
            for (x, luma) in lumas.iter_mut().enumerate() {
                let (sx, sx_end) = (columns[x], columns[x + 1]);
                let count = (sx_end - sx) * (sy_end - sy);
                let total: u32 = sums[sx as usize..sx_end as usize].iter().sum();
                *luma = ((total + count / 2) / count) as i32;
            }
            sy
        };
        for x in 0..width {
            let luma = lumas[x as usize];
            let sx = chroma_x[x as usize];
            let uv = (w * h + sy / 2 * w + sx / 2 * 2) as usize;
            let u = i32::from(bytes[uv]) - 128;
            let v = i32::from(bytes[uv + 1]) - 128;
            let channels = match matrix {
                None => [luma * 65536; 3],
                Some([ys, rv, gu, gv, bu, offset]) => {
                    let c = ys * (luma - offset);
                    [c + rv * v, c + gu * u + gv * v, c + bu * u]
                }
            };
            let offset = (y * width + x) as usize * 3;
            for c in 0..3 {
                let code = channels[c].clamp(0, 255 * 65536);
                rgb[offset + c] = match table {
                    Some(table) => table[((code + 2040) / 4080) as usize],
                    None => ((code + 32768) >> 16) as u8,
                };
            }
        }
    }
    Some(Frame {
        width,
        height,
        rgb,
        at_us,
        monochrome: color == Color::Unknown,
    })
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
