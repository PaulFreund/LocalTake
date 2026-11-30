//! Optional local RGB thumbnail of an already qualified acquisition. This port
//! cannot start a source, publish media, retain SDK bytes or feed the recorder.
use crate::macos_screen::stream::LiveFrame;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
const PERIOD: Duration = Duration::from_millis(200);
const WIDTH: usize = 320;
const HEIGHT: usize = 180;

pub(crate) struct Image {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgb: Vec<u8>,
}
#[derive(Default)]
struct State {
    enabled: bool,
    next: Option<Instant>,
    latest: Option<Image>,
}
#[derive(Default)]
struct Shared {
    closed: AtomicBool,
    state: Mutex<State>,
}
/// One replaceable thumbnail slot per exact source, disabled on construction.
/// Closing is irreversible, including for retained copies from an old room.
#[derive(Clone, Default)]
pub(crate) struct Preview(Arc<Shared>);
impl Preview {
    pub(crate) fn same_source(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn closed(&self) -> bool {
        self.0.closed.load(Ordering::Acquire)
    }
    pub(crate) fn set_enabled(&self, enabled: bool) -> bool {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.closed() {
            return false;
        }
        if state.enabled != enabled {
            state.enabled = enabled;
            state.next = None;
            state.latest = None;
        }
        true
    }
    pub(crate) fn take(&self) -> Option<Image> {
        let mut state = self.0.state.try_lock().ok()?;
        if !state.enabled || self.closed() {
            return None;
        }
        state.latest.take()
    }
    pub(in crate::macos_screen::source) fn close(&self) {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        self.0.closed.store(true, Ordering::Release);
        state.enabled = false;
        state.next = None;
        state.latest = None;
    }
    pub(in crate::macos_screen::source) fn offer(&self, frame: &LiveFrame<'_>) {
        self.offer_at(frame, Instant::now());
    }
    fn offer_at(&self, frame: &LiveFrame<'_>, now: Instant) {
        // Thumbnail pressure never blocks or fails the live/original input.
        let Ok(mut state) = self.0.state.try_lock() else {
            return;
        };
        if self.closed() || !state.enabled || state.next.is_some_and(|at| now < at) {
            return;
        }
        state.next = now.checked_add(PERIOD);
        let settings = frame.settings();
        let (w, h) = (settings.width as usize, settings.height as usize);
        let divisor = w.div_ceil(WIDTH).max(h.div_ceil(HEIGHT)).max(1);
        let (width, height) = (w / divisor, h / divisor);
        let size = width * height * 3;
        let mut rgb = Vec::new();
        if rgb.try_reserve_exact(size).is_err() {
            return;
        }
        let bgra = frame.source_pixels();
        // The existing converter already checked every source alpha, geometry,
        // sRGB metadata and clock. Read its exact borrowed BGRA, not an NV12
        // round-trip or an invented SDR label. No source lease escapes here.
        for y in 0..height {
            for x in 0..width {
                let at = ((y * divisor) * w + x * divisor) * 4;
                rgb.extend_from_slice(&[bgra[at + 2], bgra[at + 1], bgra[at]]);
            }
        }
        state.latest = Some(Image {
            width: width as u32,
            height: height as u32,
            rgb,
        });
    }
}

#[cfg(test)]
mod tests;
