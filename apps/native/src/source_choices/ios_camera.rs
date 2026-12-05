//! An explicit iOS choice is consumed by exactly one freeze. Factory copies keep
//! that immutable room token; they never consult a later opening's selection.
use super::*;
use crate::video_source::{self, LiveFactory, ios::Camera};
use std::sync::Weak;

pub(crate) type Builder = Arc<dyn Fn(&Camera, Arc<AtomicBool>) -> LiveFactory + Send + Sync>;
pub(crate) type OriginalBuilder =
    Arc<dyn Fn(&Camera, Arc<AtomicBool>) -> video_source::Factory + Send + Sync>;
pub(super) struct Opening {
    camera: Camera,
    used: bool,
    room: Weak<AtomicBool>,
    builder: Builder,
    original: Option<OriginalBuilder>,
}
pub(super) struct Room(Arc<AtomicBool>);
impl Drop for Room {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
fn unavailable() -> LiveFactory {
    Arc::new(|_| Err(video_source::Error::Unavailable))
}
fn spec(live: LiveFactory) -> Spec {
    Spec::Video {
        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
        device_id: None,
        // Original video is still gated; never fall through to another OS's
        // normal factory in portable tests or from an unbound choice.
        source: Arc::new(|_, _, _| Err(video_source::Error::Unavailable)),
        live_source: Some(live),
        settings: quality_settings,
        label: String::new(),
    }
}
impl Opening {
    fn ready(&self) -> bool {
        !self.used && self.camera.current()
    }
    pub(super) fn current(&self) -> bool {
        self.camera.current()
            && (!self.used
                || self
                    .room
                    .upgrade()
                    .is_some_and(|room| room.load(Ordering::Acquire)))
    }
    fn bind(&mut self) -> (Spec, Room) {
        self.used = true;
        let room = Arc::new(AtomicBool::new(true));
        self.room = Arc::downgrade(&room);
        let live = (self.builder)(&self.camera, room.clone());
        let bound = match &self.original {
            Some(original) => Spec::IosCamera {
                source: original(&self.camera, room.clone()),
                live_source: Some(live),
                settings: self.camera.orientation().quality_settings(),
                orientation: self.camera.orientation(),
                label: String::new(),
                #[cfg(test)]
                codec: None,
            },
            None => spec(live),
        };
        (bound, Room(room))
    }
}
impl Choices {
    /// Explicit original opt-in. Generic platform factories retain their gate.
    #[cfg(target_os = "ios")]
    pub(crate) fn add_ios_original_camera(
        &mut self,
        camera: Camera,
        label: String,
    ) -> Result<(), String> {
        self.install_ios_camera(
            None,
            camera,
            label,
            Arc::new(Camera::room_factory),
            Some(Arc::new(Camera::room_original_factory)),
        )
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn replace_ios_original_camera(
        &mut self,
        index: usize,
        camera: Camera,
        label: String,
    ) -> Result<(), String> {
        self.install_ios_camera(
            Some(index),
            camera,
            label,
            Arc::new(Camera::room_factory),
            Some(Arc::new(Camera::room_original_factory)),
        )
    }
    pub(crate) fn set_ios_original_camera_with(
        &mut self,
        index: Option<usize>,
        camera: Camera,
        label: String,
        live: Builder,
        original: OriginalBuilder,
    ) -> Result<(), String> {
        self.install_ios_camera(index, camera, label, live, Some(original))
    }
    pub(crate) fn add_ios_camera(&mut self, camera: Camera, label: String) -> Result<(), String> {
        #[cfg(target_os = "ios")]
        let builder: Builder = Arc::new(Camera::room_factory);
        #[cfg(not(target_os = "ios"))]
        let builder: Builder = Arc::new(|_, _| unavailable());
        self.install_ios_camera(None, camera, label, builder, None)
    }
    pub(crate) fn replace_ios_camera(
        &mut self,
        index: usize,
        camera: Camera,
        label: String,
    ) -> Result<(), String> {
        #[cfg(target_os = "ios")]
        let builder: Builder = Arc::new(Camera::room_factory);
        #[cfg(not(target_os = "ios"))]
        let builder: Builder = Arc::new(|_, _| unavailable());
        self.install_ios_camera(Some(index), camera, label, builder, None)
    }
    #[cfg(test)]
    pub(crate) fn add_ios_camera_with(
        &mut self,
        camera: Camera,
        label: String,
        builder: Builder,
    ) -> Result<(), String> {
        self.install_ios_camera(None, camera, label, builder, None)
    }
    #[cfg(test)]
    pub(crate) fn replace_ios_camera_with(
        &mut self,
        index: usize,
        camera: Camera,
        label: String,
        builder: Builder,
    ) -> Result<(), String> {
        self.install_ios_camera(Some(index), camera, label, builder, None)
    }
    fn install_ios_camera(
        &mut self,
        replace: Option<usize>,
        camera: Camera,
        label: String,
        builder: Builder,
        original: Option<OriginalBuilder>,
    ) -> Result<(), String> {
        self.editable()?;
        if !camera.current() {
            return Err("iOS-Kamera erneut ausdrücklich auswählen.".into());
        }
        if let Some(index) = replace {
            if !self
                .entries
                .get(index)
                .is_some_and(|entry| entry.kind == Kind::Camera && entry.ios_camera.is_some())
            {
                return Err("Nur eine vorhandene iOS-Kamerawahl ersetzen.".into());
            }
        } else if self.entries.iter().any(|entry| entry.kind == Kind::Camera) {
            return Err("Bisherige Kamera ausdrücklich entfernen oder ersetzen.".into());
        } else if self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        let choice = Choice {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_slot: None,
            #[cfg(any(target_os = "android", test))]
            android_camera: None,
            #[cfg(any(target_os = "macos", test))]
            mac_input: None,
            #[cfg(any(target_os = "macos", test))]
            macos_camera: None,
            id: camera.id().to_owned(),
            kind: Kind::Camera,
            label: Self::clean_label(label),
            spec: spec(unavailable()),
            ios_input: None,
            ios_camera: Some(Opening {
                camera,
                used: false,
                room: Weak::new(),
                builder,
                original,
            }),
        };
        let first = replace.is_none();
        if let Some(index) = replace {
            self.entries[index] = choice;
        } else {
            self.entries.push(choice);
        }
        // The explicit choice itself is the live consent (see chosen_for_room).
        self.chosen_for_room(Kind::Camera, first);
        self.original_video_mute.store(false, Ordering::Release);
        Ok(())
    }
    pub(super) fn ios_cameras_ready(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|entry| entry.ios_camera.as_ref())
            .all(Opening::ready)
    }
    pub(super) fn bind_ios_cameras(&mut self) -> Vec<Room> {
        self.entries
            .iter_mut()
            .filter_map(|entry| {
                let (spec, room) = entry.ios_camera.as_mut()?.bind();
                entry.spec = spec;
                Some(room)
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "ios_camera/original_tests.rs"]
mod original_tests;
