//! Only the explicit Android binder can install a scoped camera choice.
use super::super::android_camera::{Camera as AndroidCamera, Room};
use super::*;
impl Choices {
    pub(crate) fn set_android_camera(
        &mut self,
        index: Option<usize>,
        camera: AndroidCamera,
        label: String,
    ) -> Result<(), String> {
        self.scoped_device_editable()?;
        if !camera.ready() {
            return Err("Android-Kamera aus der aktuellen Liste erneut auswählen.".into());
        }
        if let Some(i) = index {
            if self
                .entries
                .get(i)
                .is_none_or(|e| e.kind != Kind::Camera || e.android_camera.is_none())
            {
                return Err("Nur die vorhandene Android-Kamerawahl ersetzen.".into());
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
            return Err("Bisherige Android-Kamera zuerst entfernen oder ersetzen.".into());
        }
        let in_room = self.active_sources.is_some();
        let mut entry = Choice {
            device_slot: Some(self.device_slot(Kind::Camera, index)),
            #[cfg(any(target_os = "macos", test))]
            mac_input: None,
            #[cfg(any(target_os = "macos", test))]
            macos_camera: None,
            #[cfg(any(target_os = "ios", test))]
            ios_input: None,
            #[cfg(any(target_os = "ios", test))]
            ios_camera: None,
            id: camera.id().to_owned(),
            kind: Kind::Camera,
            label: Self::clean_label(label),
            spec: camera.unbound_spec(),
            android_camera: Some(camera),
        };
        if in_room {
            Self::bind_android_camera(&mut entry, &mut self.active_android_cameras);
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
    pub(crate) fn revoke_android_cameras(&self) {
        for room in self.active_android_cameras.iter().filter_map(Weak::upgrade) {
            room.revoke();
        }
        for camera in self
            .entries
            .iter()
            .filter_map(|e| e.android_camera.as_ref())
        {
            camera.revoke();
        }
    }
    /// The first chosen Android camera whose authority a pause or permission
    /// change revoked, as (row, device id). None once a room locked the
    /// selection: a room's authority is never revived (TASK-0261: the lobby
    /// kept showing the revoked camera and the room then had none).
    pub(crate) fn revoked_android_camera(&self) -> Option<(usize, String)> {
        if self.locked {
            return None;
        }
        self.entries
            .iter()
            .enumerate()
            .find(|(_, e)| e.android_camera.as_ref().is_some_and(|c| !c.ready()))
            .map(|(row, e)| (row, e.id.clone()))
    }
    pub(super) fn android_cameras_ready(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|e| e.android_camera.as_ref())
            .all(AndroidCamera::ready)
    }
    pub(super) fn bind_android_cameras(&mut self) {
        for choice in &mut self.entries {
            Self::bind_android_camera(choice, &mut self.active_android_cameras);
        }
    }
    fn bind_android_camera(choice: &mut Choice, rooms: &mut Vec<Weak<Room>>) {
        if let Some(camera) = &mut choice.android_camera {
            let room = camera.bind_for_room();
            rooms.retain(|bound| bound.strong_count() != 0);
            rooms.push(Arc::downgrade(&room));
            choice.spec = room.scoped_spec();
        }
    }
}
