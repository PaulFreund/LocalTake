//! One exact application scene drives the existing room Lifecycle. Callbacks
//! own Rust state only; no UI, file, command queue, capture, or join is owned here.
use super::Lifecycle;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Scene(u64);

#[derive(Default)]
struct State {
    next: u64,
    scene: Option<Scene>,
    retired: bool,
}
struct Shared {
    signal: Lifecycle,
    state: Mutex<State>,
}
pub(super) struct Scenes(Callback);
#[derive(Clone)]
pub(super) struct Callback(Arc<Shared>);

impl Scenes {
    pub(super) fn new(signal: Lifecycle) -> Self {
        Self(Callback(Arc::new(Shared {
            signal,
            state: Mutex::new(State::default()),
        })))
    }
    pub(super) fn callback(&self) -> Callback {
        self.0.clone()
    }
    pub(super) fn retire(&self) {
        self.0.retire();
    }
}
impl Drop for Scenes {
    fn drop(&mut self) {
        self.retire();
    }
}
impl Callback {
    pub(super) fn connected(&self) -> Option<Scene> {
        let Ok(mut state) = self.0.state.lock() else {
            self.0.signal.suspend();
            return None;
        };
        // A second application scene must not silently take over an existing
        // room. The native adapter filters duplicates for the exact same object.
        if state.retired || state.scene.is_some() {
            state.retired = true;
            self.0.signal.suspend();
            return None;
        }
        let Some(next) = state.next.checked_add(1) else {
            state.retired = true;
            self.0.signal.suspend();
            return None;
        };
        state.next = next;
        let scene = Scene(next);
        state.scene = Some(scene);
        Some(scene)
    }
    pub(super) fn active(&self, scene: Scene) {
        if let Ok(state) = self.0.state.lock() {
            if !state.retired && state.scene == Some(scene) {
                self.0.signal.resume();
            }
        } else {
            self.0.signal.suspend();
        }
    }
    pub(super) fn inactive(&self, scene: Scene) {
        if let Ok(state) = self.0.state.lock() {
            if !state.retired && state.scene == Some(scene) {
                self.0.signal.suspend();
            }
        } else {
            self.0.signal.suspend();
        }
    }
    pub(super) fn disconnected(&self, scene: Scene) {
        if let Ok(mut state) = self.0.state.lock() {
            if !state.retired && state.scene == Some(scene) {
                state.scene = None;
                self.0.signal.suspend();
            }
        } else {
            self.0.signal.suspend();
        }
    }
    pub(super) fn retire(&self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.retired = true;
        }
        // Serial with admitted callbacks above. A poisoned gate cannot resume.
        self.0.signal.suspend();
    }
}

#[cfg(test)]
#[path = "ios_signal_tests.rs"]
mod tests;
