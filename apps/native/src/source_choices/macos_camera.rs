//! Only the explicit Mac binder can install a scoped camera choice.
use super::super::macos_camera::{Camera as MacCamera, Room};
use super::*;
impl Choices {
    pub(crate) fn set_macos_camera(
        &mut self,
        index: Option<usize>,
        camera: MacCamera,
        label: String,
    ) -> Result<(), String> {
        self.scoped_device_editable()?;
        if !camera.ready() {
            return Err("Mac-Kamera aus der aktuellen Liste erneut auswählen.".into());
        }
        if let Some(i) = index {
            if self
                .entries
                .get(i)
                .is_none_or(|e| e.kind != Kind::Camera || e.macos_camera.is_none())
            {
                return Err("Nur die vorhandene Mac-Kamerawahl ersetzen.".into());
            }
        } else if self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        if self
            .entries
            .iter()
            .enumerate()
            .any(|(i, e)| Some(i) != index && e.kind == Kind::Camera)
        {
            return Err("Bisherige Mac-Kamera zuerst entfernen oder ersetzen.".into());
        }
        let in_room = self.active_sources.is_some();
        let mut entry = Choice {
            device_slot: Some(self.device_slot(Kind::Camera, index)),
            #[cfg(any(target_os = "macos", test))]
            mac_input: None,
            #[cfg(any(target_os = "android", test))]
            android_camera: None,
            #[cfg(any(target_os = "ios", test))]
            ios_input: None,
            #[cfg(any(target_os = "ios", test))]
            ios_camera: None,
            id: camera.id().to_owned(),
            kind: Kind::Camera,
            label: Self::clean_label(label),
            spec: camera.unbound_spec(),
            macos_camera: Some(camera),
        };
        if in_room {
            Self::bind_macos_camera(&mut entry, &mut self.active_macos_cameras);
        }
        if let Some(i) = index {
            self.entries[i] = entry;
        } else {
            self.entries.push(entry);
        }
        self.chosen_for_room(Kind::Camera, index.is_none());
        if !in_room {
            self.original_video_mute.store(false, Ordering::Release);
        }
        self.publish_sources();
        Ok(())
    }
    /// Local lobby preview of the chosen Mac camera (see MacCamera::preview_live).
    pub(crate) fn preview_mac_camera(&self) -> Option<crate::video_source::LiveFactory> {
        self.entries
            .iter()
            .find_map(|e| e.macos_camera.as_ref())
            .filter(|c| c.ready())
            .map(MacCamera::preview_live)
    }
    pub(crate) fn revoke_macos_cameras(&self) {
        for room in self.active_macos_cameras.iter().filter_map(Weak::upgrade) {
            room.revoke();
        }
        for camera in self.entries.iter().filter_map(|e| e.macos_camera.as_ref()) {
            camera.revoke();
        }
    }
    pub(super) fn macos_cameras_ready(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|e| e.macos_camera.as_ref())
            .all(MacCamera::ready)
    }
    pub(super) fn bind_macos_cameras(&mut self) {
        for choice in &mut self.entries {
            Self::bind_macos_camera(choice, &mut self.active_macos_cameras);
        }
    }
    fn bind_macos_camera(choice: &mut Choice, rooms: &mut Vec<Weak<Room>>) {
        if let Some(camera) = &mut choice.macos_camera {
            let room = camera.bind_for_room();
            rooms.retain(|bound| bound.strong_count() != 0);
            rooms.push(Arc::downgrade(&room));
            choice.spec = room.scoped_spec();
        }
    }
}
