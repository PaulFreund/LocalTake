//! One focus token per actual output owner. A callback changes only that
//! owner's playback revision and stop signal; it never touches a device.
use super::{Result, Signal};
use std::sync::{Arc, Mutex, Weak};

pub(crate) const LOST: &str =
    "Android-Audiofokus verloren. Zum Weiterhören bewusst erneut einschalten.";
pub(crate) const DENIED: &str =
    "Android-Audiofokus nicht verfügbar. Zum Weiterhören bewusst erneut einschalten.";

#[derive(Default)]
struct State {
    next: i64,
    current: Option<(i64, Weak<Signal>)>,
}
#[derive(Default)]
pub(crate) struct Registry(Mutex<State>);
pub(crate) struct Lease {
    registry: Arc<Registry>,
    pub(crate) token: i64,
}
impl Registry {
    pub(crate) fn claim(self: &Arc<Self>, signal: &Arc<Signal>) -> Result<Lease> {
        let mut state = self.0.lock().unwrap();
        // Even a stopped owner retains its token until actual device close.
        if state.current.is_some() {
            return Err("Vorherige Android-Audioausgabe wird noch geschlossen.");
        }
        state.next = state.next.checked_add(1).ok_or(DENIED)?;
        let token = state.next;
        state.current = Some((token, Arc::downgrade(signal)));
        Ok(Lease {
            registry: self.clone(),
            token,
        })
    }
    pub(crate) fn changed(&self, token: i64, change: i32) {
        // GAIN never resumes playback. Unknown events grant no authority.
        if !matches!(change, -3..=-1) {
            return;
        }
        let signal = self
            .0
            .lock()
            .unwrap()
            .current
            .as_ref()
            .filter(|(current, _)| *current == token)
            .and_then(|(_, signal)| signal.upgrade());
        if let Some(signal) = signal {
            signal.failed(LOST);
        }
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.registry.0.lock().unwrap();
        if state
            .current
            .as_ref()
            .is_some_and(|(token, _)| *token == self.token)
        {
            state.current = None;
        }
    }
}

#[cfg(target_os = "android")]
fn registry() -> &'static Arc<Registry> {
    static REGISTRY: std::sync::OnceLock<Arc<Registry>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| Arc::new(Registry::default()))
}
#[cfg(target_os = "android")]
pub(crate) fn changed(token: i64, change: i32) {
    registry().changed(token, change);
}
#[cfg(target_os = "android")]
pub(crate) struct Focus {
    lease: Lease,
    activity: super::super::android_platform::AudioFocus,
}
#[cfg(target_os = "android")]
impl Focus {
    pub(crate) fn acquire(signal: &Arc<Signal>) -> Result<Self> {
        let lease = registry().claim(signal)?;
        let activity = super::super::android_platform::AudioFocus::bind().ok_or(DENIED)?;
        let focus = Self { lease, activity };
        if signal.stopped() {
            return Err(LOST);
        }
        if !focus.activity.request(focus.lease.token) {
            signal.failed(DENIED);
            return Err(DENIED);
        }
        if signal.stopped() {
            return Err(LOST);
        }
        Ok(focus)
    }
}
#[cfg(target_os = "android")]
impl Drop for Focus {
    fn drop(&mut self) {
        // Render's Drop closes AAudio first; early constructor errors also
        // abandon this exact request before releasing the Rust token.
        self.activity.abandon(self.lease.token);
    }
}

#[cfg(test)]
#[path = "playback_focus_tests.rs"]
mod tests;
