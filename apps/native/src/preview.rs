//! One replaceable preview picture, at most 1920x1080 / 30 fps, computed at the
//! size the UI shows it (area-averaged), so the software renderer draws it 1:1
//! without stair-steps or per-frame UI rescaling. Original recording is separate.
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
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "preview_metal.rs"]
mod metal;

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
    lobby: bool,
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
        self.source_with_revision(label, None, None, false)
    }
    /// Lobby device check before a room exists: same bounded thumbnail, but
    /// about 15 fps so movement is visible. Room previews keep 5 fps.
    pub(crate) fn lobby_source(&self, label: String) -> Arc<Sink> {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        metal::prepare();
        self.source_with_revision(label, None, None, true)
    }
    pub(crate) fn live_source(
        &self,
        label: String,
        camera: localtake_native_core::live::Camera,
        revision: u64,
    ) -> Arc<Sink> {
        self.source_with_revision(label, Some((camera, revision)), None, false)
    }
    pub(crate) fn idle_source(&self, label: String, revision: u64) -> Arc<Sink> {
        self.source_with_revision(label, None, Some(revision), false)
    }
    fn source_with_revision(
        &self,
        label: String,
        live_revision: Option<(localtake_native_core::live::Camera, u64)>,
        local_revision: Option<u64>,
        lobby: bool,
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
            lobby,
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
        // Metal reduces CPU load for the large lobby preview on Apple Silicon.
        // Room previews and original capture threads use the CPU filter.
        if self.lobby {
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if settings.frame_bytes().ok() == Some(bytes.len())
                && let Some(frame) =
                    metal::packed((settings.width, settings.height), color, at_us, bytes, target)
            {
                self.publish(revision, frame);
                return;
            }
        }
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
#[cfg(any(windows, target_os = "android", test))]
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

/// Display directly from read-locked decoder planes. Only the visible area
/// enters the filter, regardless of row padding or an SPS crop at the edges.
#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) fn thumbnail_within_planes(
    size: (u32, u32),
    color: Color,
    y: (&[u8], usize),
    uv: (&[u8], usize),
    (max_w, max_h): (u32, u32),
) -> Frame {
    thumbnail_planes(
        Nv12 { size, y, uv },
        color,
        0,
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
    let size = (settings.width, settings.height);
    let stride = size.0 as usize;
    let (y, uv) = bytes.split_at(stride * size.1 as usize);
    Some(thumbnail_planes(
        Nv12 {
            size,
            y: (y, stride),
            uv: (uv, stride),
        },
        color,
        at_us,
        display,
        (max_w, max_h),
        upscale,
    ))
}

struct Nv12<'a> {
    size: (u32, u32),
    y: (&'a [u8], usize),
    uv: (&'a [u8], usize),
}

impl Nv12<'_> {
    fn luma_row(&self, row: u32) -> &[u8] {
        let (plane, stride) = self.y;
        &plane[row as usize * stride..][..self.size.0 as usize]
    }

    fn luma_rows(&self, first: u32, end: u32) -> impl Iterator<Item = &[u8]> {
        (first..end).map(|row| self.luma_row(row))
    }

    fn chroma_row(&self, luma_row: u32) -> &[[u8; 2]] {
        let (plane, stride) = self.uv;
        plane[luma_row as usize / 2 * stride..][..self.size.0 as usize]
            .as_chunks::<2>()
            .0
    }
}

#[derive(Clone, Copy)]
struct Matrix([i32; 6]);

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "preview_neon.rs"]
mod neon;

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn convert_bt709_row(
    rgb: &mut [[u8; 3]],
    luma: &[u8],
    chroma: &[[u8; 2]],
    chroma_columns: Option<&[usize]>,
    matrix: Matrix,
    table: &[u8; 4097],
) {
    convert_row(rgb, luma, chroma, chroma_columns, matrix, |code| {
        table[((code + 2040) / 4080) as usize]
    });
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use neon::convert_bt709_row;

impl Matrix {
    fn for_color(color: Color) -> Option<(Self, Transfer)> {
        let (matrix, transfer) = match color {
            Color::Unknown => return None,
            Color::Bt601Limited(t) => ([76309, 104597, -25675, -53279, 132201, 16], t),
            Color::Bt601Full(t) => ([65536, 91881, -22553, -46802, 116130, 0], t),
            Color::Bt709Limited(t) => ([76309, 117489, -13975, -34925, 138438, 16], t),
            Color::Bt709Full(t) => ([65536, 103206, -12276, -30679, 121609, 0], t),
        };
        Some((Self(matrix), transfer))
    }

    fn chroma(self, [u, v]: [u8; 2]) -> [i32; 3] {
        let [_, rv, gu, gv, bu, _] = self.0;
        let (u, v) = (i32::from(u) - 128, i32::from(v) - 128);
        [rv * v, gu * u + gv * v, bu * u]
    }

    fn pixel(self, luma: u8, chroma: [i32; 3], transfer: impl Fn(i32) -> u8) -> [u8; 3] {
        let [ys, _, _, _, _, offset] = self.0;
        let y = ys * (i32::from(luma) - offset);
        chroma.map(|c| transfer((y + c).clamp(0, 255 * 65536)))
    }
}

fn convert_row(
    rgb: &mut [[u8; 3]],
    luma: &[u8],
    chroma: &[[u8; 2]],
    chroma_columns: Option<&[usize]>,
    matrix: Matrix,
    transfer: impl Fn(i32) -> u8 + Copy,
) {
    if let Some(columns) = chroma_columns {
        for ((pixel, &y), &x) in rgb.iter_mut().zip(luma).zip(columns) {
            *pixel = matrix.pixel(y, matrix.chroma(chroma[x]), transfer);
        }
    } else {
        // Full-width rows use one chroma sample for each pair of luma samples.
        for ((pair, &[y0, y1]), &uv) in rgb
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(luma.as_chunks::<2>().0)
            .zip(chroma)
        {
            let uv = matrix.chroma(uv);
            *pair = [
                matrix.pixel(y0, uv, transfer),
                matrix.pixel(y1, uv, transfer),
            ];
        }
    }
}

struct BoxAverage {
    divisor: u32,
    reciprocal: u64,
}

impl BoxAverage {
    fn new(divisor: u32) -> Self {
        Self {
            divisor,
            reciprocal: (1_u64 << 32).div_ceil(u64::from(divisor)),
        }
    }

    fn rounded(&self, sum: u32) -> u8 {
        let numerator = sum + self.divisor / 2;
        // The rounded-up reciprocal can overestimate the floor by one.
        // Check the product to keep exactly the ordinary rounded average.
        let estimate = ((u64::from(numerator) * self.reciprocal) >> 32) as u32;
        (estimate - u32::from(estimate * self.divisor > numerator)) as u8
    }
}

fn box_luma_row(sums: &[u32], columns: &[u32], rows: u32, luma: &mut [u8]) {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) && sums.len() < 5 * luma.len() {
        let base_width = sums.len() / luma.len();
        // Edges from floor(x * w / width) produce two possible span widths.
        // Precompute both divisors once for this group of input rows.
        let averages = [
            BoxAverage::new(rows * base_width as u32),
            BoxAverage::new(rows * (base_width + 1) as u32),
        ];
        for (pixel, endpoints) in luma.iter_mut().zip(columns.windows(2)) {
            let area = &sums[endpoints[0] as usize..endpoints[1] as usize];
            let total = match area {
                [a] => *a,
                [a, b] => a + b,
                [a, b, c] => a + b + c,
                [a, b, c, d] => a + b + c + d,
                _ => area.iter().sum(),
            };
            *pixel = averages[usize::from(area.len() != base_width)].rounded(total);
        }
        return;
    }
    for (x, pixel) in luma.iter_mut().enumerate() {
        let (sx, sx_end) = (columns[x], columns[x + 1]);
        let count = (sx_end - sx) * rows;
        let total: u32 = sums[sx as usize..sx_end as usize].iter().sum();
        *pixel = ((total + count / 2) / count) as u8;
    }
}

fn thumbnail_size(
    (w, h): (u32, u32),
    (max_w, max_h): (u32, u32),
    upscale: bool,
) -> (u32, u32) {
    if u64::from(w) * u64::from(max_h) > u64::from(h) * u64::from(max_w) {
        let width = if upscale { max_w } else { w.min(max_w) };
        (
            width,
            ((u64::from(h) * u64::from(width) / u64::from(w)) as u32).max(1),
        )
    } else {
        let height = if upscale { max_h } else { h.min(max_h) };
        (
            ((u64::from(w) * u64::from(height) / u64::from(h)) as u32).max(1),
            height,
        )
    }
}

fn thumbnail_planes(
    input: Nv12<'_>,
    color: Color,
    at_us: u64,
    display: &[u8; 4097],
    target: (u32, u32),
    upscale: bool,
) -> Frame {
    let (w, h) = input.size;
    let (width, height) = thumbnail_size(input.size, target, upscale);
    let upscaling = width > w || height > h;
    let rescaling = (width, height) != input.size;
    let small_boxes = rescaling && !upscaling && width > w / 2 && height > h / 2;
    // Downscaling averages every source luma sample of the output pixel's area
    // (box filter), so any ratio stays smooth instead of aliasing.
    let columns: Vec<u32> = if rescaling && !upscaling {
        (0..=width).map(|x| x * w / width).collect()
    } else {
        Vec::new()
    };
    let mut sums = vec![0_u32; if columns.is_empty() || small_boxes { 0 } else { w as usize }];
    // Enlarging: two source taps per output pixel centre and the weight of the
    // second one in 1/256.
    let taps = |n: u32, source: u32| -> Vec<(u32, u32, i32)> {
        (0..n)
            .map(|i| {
                let at = (i64::from(2 * i + 1) * i64::from(source) * 256 / i64::from(2 * n) - 128)
                    .max(0);
                let first = ((at >> 8) as u32).min(source - 1);
                (first, (first + 1).min(source - 1), (at & 255) as i32)
            })
            .collect()
    };
    let (xtaps, ytaps) = if upscaling {
        (taps(width, w), taps(height, h))
    } else {
        (Vec::new(), Vec::new())
    };
    let chroma_columns: Option<Vec<usize>> = (width != w).then(|| {
        (0..width as usize)
            .map(|x| (if upscaling { xtaps[x].0 } else { columns[x] } / 2) as usize)
            .collect()
    });
    let mut lumas = vec![0_u8; if rescaling { width as usize } else { 0 }];
    let matrix = Matrix::for_color(color);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let chroma_plan = matches!(matrix, Some((_, Transfer::Bt709)))
        .then(|| neon::ChromaPlan::new(w, width, chroma_columns.as_deref()))
        .flatten();
    let mut rgb = vec![0; width as usize * height as usize * 3];
    for (y, rgb_row) in (0..height).zip(rgb.as_chunks_mut::<3>().0.chunks_exact_mut(width as usize))
    {
        let (luma, sy) = if !rescaling {
            (input.luma_row(y), y)
        } else if upscaling {
            let (y0, y1, fy) = ytaps[y as usize];
            let top = input.luma_row(y0);
            let bottom = input.luma_row(y1);
            for (luma, &(x0, x1, fx)) in lumas.iter_mut().zip(&xtaps) {
                let (x0, x1) = (x0 as usize, x1 as usize);
                let upper = i32::from(top[x0]) * (256 - fx) + i32::from(top[x1]) * fx;
                let lower = i32::from(bottom[x0]) * (256 - fx) + i32::from(bottom[x1]) * fx;
                *luma = ((upper * (256 - fy) + lower * fy + 32768) >> 16) as u8;
            }
            (lumas.as_slice(), y0)
        } else {
            let (sy, sy_end) = (y * h / height, (y + 1) * h / height);
            if small_boxes {
                // Near the source size, each box spans one or two samples per
                // axis. Duplicating a single sample preserves the rounded
                // mean and avoids a row-sum pass and per-pixel division.
                let top = input.luma_row(sy);
                if sy_end == sy + 1 {
                    for (luma, cols) in lumas.iter_mut().zip(columns.windows(2)) {
                        let left = cols[0] as usize;
                        let right = cols[1] as usize - 1;
                        *luma = ((u16::from(top[left]) + u16::from(top[right]) + 1) >> 1) as u8;
                    }
                } else {
                    let bottom = input.luma_row(sy + 1);
                    for (luma, cols) in lumas.iter_mut().zip(columns.windows(2)) {
                        let left = cols[0] as usize;
                        let right = cols[1] as usize - 1;
                        let total = u16::from(top[left])
                            + u16::from(top[right])
                            + u16::from(bottom[left])
                            + u16::from(bottom[right]);
                        *luma = ((total + 2) >> 2) as u8;
                    }
                }
            } else {
                sums.fill(0);
                for row in input.luma_rows(sy, sy_end) {
                    for (sum, &value) in sums.iter_mut().zip(row) {
                        *sum += u32::from(value);
                    }
                }
                box_luma_row(&sums, &columns, sy_end - sy, &mut lumas);
            }
            (lumas.as_slice(), sy)
        };
        match matrix {
            Some((matrix, Transfer::Bt709)) => convert_bt709_row(
                rgb_row,
                luma,
                input.chroma_row(sy),
                chroma_columns.as_deref(),
                matrix,
                display,
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                chroma_plan.as_ref(),
            ),
            Some((matrix, Transfer::Srgb)) => convert_row(
                rgb_row,
                luma,
                input.chroma_row(sy),
                chroma_columns.as_deref(),
                matrix,
                |code| ((code + 32768) >> 16) as u8,
            ),
            None => {
                for (pixel, &y) in rgb_row.iter_mut().zip(luma) {
                    *pixel = [y; 3];
                }
            }
        }
    }
    Frame {
        width,
        height,
        rgb,
        at_us,
        monochrome: color == Color::Unknown,
    }
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
