//! An explicit iOS choice is consumed by exactly one freeze. Factory copies keep
//! that immutable room token; they never consult a later opening's selection.
use super::*;
use crate::media_recorder::DeviceEndpoint;
use crate::video_source::{self, LiveFactory, ios::Camera};
use std::sync::Weak;

pub(crate) type Builder = Arc<dyn Fn(&Camera, Arc<AtomicBool>) -> LiveFactory + Send + Sync>;
pub(crate) type OriginalBuilder =
    Arc<dyn Fn(&Camera, Arc<AtomicBool>) -> video_source::Factory + Send + Sync>;
pub(super) struct Opening {
    camera: Arc<Camera>,
    used: bool,
    room: Weak<Room>,
    builder: Builder,
    original: Option<OriginalBuilder>,
}
pub(super) struct Room {
    camera: Arc<Camera>,
    admitted: Arc<AtomicBool>,
    openings: AtomicBool,
}
impl Room {
    fn check_opening(&self) -> video_source::Result<()> {
        if self.openings.load(Ordering::Acquire)
            && self.admitted.load(Ordering::Acquire)
            && self.camera.current()
        {
            Ok(())
        } else {
            Err(video_source::Error::Unavailable)
        }
    }
    fn revoke(&self) {
        self.openings.store(false, Ordering::Release);
        self.admitted.store(false, Ordering::Release);
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.revoke();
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
                    .is_some_and(|room| room.check_opening().is_ok()))
    }
    fn bind(&mut self, rooms: &mut Vec<Weak<Room>>) -> Spec {
        self.used = true;
        let room = Arc::new(Room {
            camera: self.camera.clone(),
            admitted: Arc::new(AtomicBool::new(true)),
            openings: AtomicBool::new(true),
        });
        self.room = Arc::downgrade(&room);
        rooms.retain(|bound| bound.strong_count() != 0);
        rooms.push(self.room.clone());
        let live = (self.builder)(&self.camera, room.admitted.clone());
        let live_room = room.clone();
        let live: LiveFactory = Arc::new(move |origin| {
            live_room.check_opening()?;
            let source = live(origin)?;
            live_room.check_opening()?;
            Ok(source)
        });
        match &self.original {
            Some(original) => {
                let source = original(&self.camera, room.admitted.clone());
                Spec::IosCamera {
                    device_id: Some(DeviceEndpoint::exclusive_camera(self.camera.id(), room.clone())),
                    source: Arc::new(move |plan, settings, input| {
                        room.check_opening()?;
                        let source = source(plan, settings, input)?;
                        room.check_opening()?;
                        Ok(source)
                    }),
                    live_source: Some(live),
                    settings: self.camera.orientation().quality_settings(),
                    orientation: self.camera.orientation(),
                    label: String::new(),
                    #[cfg(test)]
                    codec: None,
                }
            }
            None => spec(live),
        }
    }
}
impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(room) = self.room.upgrade() {
            // A running original still owns the room until the recorder's
            // cutoff, stop, drain and join. Stale factories cannot reopen it.
            room.openings.store(false, Ordering::Release);
        }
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
        if original.is_some() {
            self.scoped_device_editable()?;
        } else {
            self.editable()?;
        }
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
        let in_room = self.ios_camera_in_room();
        let slot = original.is_some().then(|| self.device_slot(Kind::Camera, replace));
        let mut choice = Choice {
            device_slot: slot,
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
                camera: Arc::new(camera),
                used: false,
                room: Weak::new(),
                builder,
                original,
            }),
        };
        if in_room {
            Self::bind_ios_camera(&mut choice, &mut self.active_ios_cameras);
        }
        let first = replace.is_none();
        if let Some(index) = replace {
            self.entries[index] = choice;
        } else {
            self.entries.push(choice);
        }
        // The explicit choice itself is the live consent (see chosen_for_room).
        self.chosen_for_room(Kind::Camera, first);
        if !in_room {
            self.original_video_mute.store(false, Ordering::Release);
        }
        self.publish_sources();
        Ok(())
    }
    pub(crate) fn ios_camera_in_room(&self) -> bool {
        self.locked && self.active_sources.is_some()
    }
    pub(super) fn is_ios_original_camera(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .and_then(|entry| entry.ios_camera.as_ref())
            .is_some_and(|opening| opening.original.is_some())
    }
    pub(crate) fn remove_ios_room_camera(&mut self, index: usize) -> Result<(), String> {
        if !self.ios_camera_in_room() || !self.is_ios_original_camera(index) {
            return Err("Nur die aktuelle iOS-Kamera im Raum kann hier entfernt werden.".into());
        }
        self.remove_entry(index, true)
    }
    pub(super) fn ios_cameras_ready(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|entry| entry.ios_camera.as_ref())
            .all(Opening::ready)
    }
    pub(super) fn bind_ios_cameras(&mut self) {
        for choice in &mut self.entries {
            Self::bind_ios_camera(choice, &mut self.active_ios_cameras);
        }
    }
    fn bind_ios_camera(choice: &mut Choice, rooms: &mut Vec<Weak<Room>>) {
        if let Some(opening) = &mut choice.ios_camera {
            choice.spec = opening.bind(rooms);
        }
    }
    pub(super) fn revoke_ios_cameras(&mut self) {
        for room in self.active_ios_cameras.drain(..).filter_map(|room| room.upgrade()) {
            room.revoke();
        }
    }
}

#[cfg(test)]
#[path = "ios_camera/original_tests.rs"]
mod original_tests;
