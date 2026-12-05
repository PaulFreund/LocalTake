use crate::{
    StudioWindow,
    audio_source::macos_input::{Builder, Input},
    device_ui::DeviceUi,
    source_choices::Selection,
};
use localtake_native_core::Lifecycle;
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) struct Sources {
    devices: Rc<DeviceUi>,
    selection: Selection,
    lifecycle: Lifecycle,
    alive: Arc<AtomicBool>,
    builder: Builder,
    camera_builder: Option<crate::macos_camera::Builder>,
}
impl Sources {
    pub(crate) fn new(
        devices: Rc<DeviceUi>,
        selection: Selection,
        lifecycle: Lifecycle,
        builder: Builder,
    ) -> Self {
        Self {
            devices,
            selection,
            lifecycle,
            builder,
            camera_builder: None,
            alive: Arc::new(AtomicBool::new(true)),
        }
    }
    pub(crate) fn with_cameras(mut self, builder: crate::macos_camera::Builder) -> Self {
        self.camera_builder = Some(builder);
        self
    }
    pub(super) fn camera_supported(&self) -> bool {
        self.camera_builder.is_some()
    }
    pub(super) fn room_devices(&self, app: &StudioWindow) -> bool {
        self.devices.room_devices(app)
    }
    /// Source rows and the lobby's camera/microphone fields together (01.12.:
    /// on the Mac only the rows were refreshed, so the lobby kept showing
    /// "Kamera wählen …" while the preview already ran the chosen camera).
    pub(super) fn render(&self, app: &StudioWindow) {
        self.devices.selected(app);
    }
    pub(super) fn revoke_cameras(&self) {
        self.selection.lock().unwrap().revoke_macos_cameras();
    }
    pub(super) fn choose_camera(
        &self,
        app: &StudioWindow,
        source: Option<i32>,
        device: i32,
    ) -> Result<(), String> {
        let builder = self
            .camera_builder
            .clone()
            .ok_or("Mac-Kameraanbindung nicht verfügbar.")?;
        let index = usize::try_from(device).map_err(|_| "Eine aktuelle Kamera auswählen.")?;
        let (id, label, catalog) = self
            .devices
            .macos_camera(index)
            .ok_or("Geräteliste und eine verfügbare Kamera erneut prüfen.")?;
        let camera = crate::macos_camera::Camera::new(
            id,
            self.lifecycle.clone(),
            catalog,
            self.alive.clone(),
            builder,
        )
        .map_err(|_| "Mac-Kamera aus der aktuellen Liste erneut auswählen.")?;
        let index = source
            .map(usize::try_from)
            .transpose()
            .map_err(|_| "Ungültige Aufnahmequelle.")?;
        self.selection
            .lock()
            .unwrap()
            .set_macos_camera(index, camera, label)?;
        self.devices.selected(app);
        Ok(())
    }
    pub(super) fn revoke_inputs(&self) {
        self.selection.lock().unwrap().revoke_mac_inputs();
    }
    pub(super) fn shutdown(&self) {
        self.alive.store(false, Ordering::Release);
        self.revoke_inputs();
        self.revoke_cameras();
    }
    pub(super) fn choose(
        &self,
        app: &StudioWindow,
        source: Option<i32>,
        device: i32,
    ) -> Result<(), String> {
        let index =
            usize::try_from(device).map_err(|_| "Einen aktuellen Mikrofoneingang auswählen.")?;
        let (id, label, settings, catalog) = self
            .devices
            .mac_input(index)
            .ok_or("Geräteliste und ein gültiges Eingangsformat erneut prüfen.")?;
        let input = Input::new(
            id,
            settings,
            self.lifecycle.clone(),
            catalog,
            self.alive.clone(),
            self.builder.clone(),
        )
        .map_err(|_| "Mac-Mikrofonwahl ist nicht mehr gültig. Eingang neu auswählen.")?;
        let index = source
            .map(usize::try_from)
            .transpose()
            .map_err(|_| "Ungültige Aufnahmequelle.")?;
        self.selection
            .lock()
            .unwrap()
            .set_mac_input(index, input, label)?;
        self.devices.selected(app);
        Ok(())
    }
}
