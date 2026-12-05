//! Explicit iOS camera permission, bounded inventory and room source selection.
//! Binding never requests permission, discovers devices or starts a source.
use crate::{
    StudioWindow,
    device_ui::DeviceUi,
    devices::{Inventory, Kind, MAX_PER_KIND, MAX_TEXT},
    ios_audio::{NotStarted, requests},
    video_source::ios::{Camera, orientation::Orientation},
};
use localtake_native_core::Lifecycle;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[cfg(target_os = "ios")]
mod platform;

#[derive(Clone, Copy)]
pub(crate) struct Snapshot {
    pub authorization: isize,
    pub bundle: bool,
    pub purpose: bool,
}
impl Snapshot {
    fn requestable(self) -> bool {
        self.bundle && self.purpose && self.authorization == 0
    }
    fn granted(self) -> bool {
        self.bundle && self.purpose && self.authorization == 3
    }
    fn message(self, pending: bool, failed: bool) -> &'static str {
        if !self.bundle {
            "Für Kamerazugriff die zu diesem Programm gehörende LocalTake-App öffnen."
        } else if !self.purpose {
            "Der Kamera-Nutzungshinweis der App fehlt oder ist ungültig."
        } else if pending {
            "iOS-Medienfreigabe wird angefragt. Bitte den offenen Systemdialog beantworten."
        } else if failed {
            "Das Ergebnis der Kamerafrage konnte nicht angezeigt werden. Status erneut prüfen."
        } else {
            match self.authorization {
                0 => "iOS-Kamerazugriff noch nicht angefragt.",
                1 => "iOS-Kamerazugriff ist eingeschränkt.",
                2 => "iOS-Kamerazugriff abgelehnt. In den Datenschutzeinstellungen prüfen.",
                3 => "iOS-Kamerazugriff erlaubt. Die Kameraliste ausdrücklich neu prüfen.",
                _ => "iOS-Kamerafreigabe konnte nicht bestimmt werden.",
            }
        }
    }
}
pub(crate) trait Backend: 'static {
    type KeepAlive;
    fn snapshot(&self) -> Snapshot;
    /// Err proves that no OS request was dispatched.
    fn request(
        &self,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<Self::KeepAlive, NotStarted>;
    /// Main-thread bounded metadata only: no input, session, observer or format lock.
    fn inventory(&self) -> Inventory;
    /// Explicit camera choice only. May briefly create a native rotation
    /// coordinator; never creates an input/session or leaves an observer alive.
    fn orientation(&self, _id: &str) -> Result<Orientation, String> {
        Err("Automatische Kameraausrichtung ist nicht verfügbar. Manuell wählen.".into())
    }
}
// No Debug/Serialize: UIDs and the admission token remain in memory.
struct Catalog {
    generation: u64,
    admitted: Arc<AtomicBool>,
    entries: Vec<(String, String)>,
}
impl Drop for Catalog {
    fn drop(&mut self) {
        self.admitted.store(false, Ordering::Release);
    }
}
pub(crate) struct Ui<P: Backend> {
    backend: P,
    requests: requests::Owner,
    keepalive: RefCell<Option<P::KeepAlive>>,
    window: slint::Weak<StudioWindow>,
    lifecycle: Lifecycle,
    catalog: RefCell<Option<Catalog>>,
    busy: Cell<bool>,
    selection: RefCell<Option<crate::source_choices::Selection>>,
    devices: RefCell<Option<Rc<DeviceUi>>>,
    orientation: Cell<Orientation>,
    automatic: Cell<bool>,
}
type OriginalRoutes = (
    crate::source_choices::ios_camera::Builder,
    crate::source_choices::ios_camera::OriginalBuilder,
);
/// Normal iOS selection pairs original capture and live output under the same
/// explicitly selected camera and one-use room token. No native work at bind.
#[cfg(target_os = "ios")]
pub(crate) fn bind_original_sources(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    selection: crate::source_choices::Selection,
) -> Rc<Ui<platform::Native>> {
    bind_original_sources_with(
        app,
        devices,
        lifecycle,
        platform::Native,
        selection,
        (
            Arc::new(Camera::room_factory),
            Arc::new(Camera::room_original_factory),
        ),
    )
}
pub(crate) fn bind_original_sources_with<P: Backend>(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    backend: P,
    selection: crate::source_choices::Selection,
    routes: OriginalRoutes,
) -> Rc<Ui<P>> {
    let ui = bind_with(app, lifecycle, backend);
    *ui.devices.borrow_mut() = Some(devices);
    ui.attach_sources_with(app, selection, Some(routes));
    ui
}
#[cfg(target_os = "ios")]
pub(crate) fn bind(app: &StudioWindow, lifecycle: Lifecycle) -> Rc<Ui<platform::Native>> {
    bind_with(app, lifecycle, platform::Native)
}
pub(crate) fn bind_with<P: Backend>(
    app: &StudioWindow,
    lifecycle: Lifecycle,
    backend: P,
) -> Rc<Ui<P>> {
    bind_inner(app, lifecycle, backend, requests::Owner::default())
}
/// Live-only candidate; normal main uses the separate original binder.
#[cfg(target_os = "ios")]
pub(crate) fn bind_sources(
    app: &StudioWindow,
    lifecycle: Lifecycle,
    selection: crate::source_choices::Selection,
) -> Rc<Ui<platform::Native>> {
    bind_sources_with(app, lifecycle, platform::Native, selection)
}
pub(crate) fn bind_sources_with<P: Backend>(
    app: &StudioWindow,
    lifecycle: Lifecycle,
    backend: P,
    selection: crate::source_choices::Selection,
) -> Rc<Ui<P>> {
    let ui = bind_with(app, lifecycle, backend);
    ui.attach_sources(app, selection);
    ui
}
fn bind_inner<P: Backend>(
    app: &StudioWindow,
    lifecycle: Lifecycle,
    backend: P,
    requests: requests::Owner,
) -> Rc<Ui<P>> {
    let ui = Rc::new(Ui {
        backend,
        requests,
        keepalive: RefCell::default(),
        window: app.as_weak(),
        lifecycle,
        catalog: RefCell::default(),
        busy: Cell::new(false),
        selection: RefCell::default(),
        devices: RefCell::default(),
        orientation: Cell::new(Orientation::Sensor),
        automatic: Cell::new(false),
    });
    app.set_ios_camera_candidate(true);
    app.set_ios_camera_originals(false);
    app.set_ios_camera_portrait(false);
    app.set_ios_camera_automatic(false);
    app.set_camera_permission_required(true);
    app.set_camera_permission_granted(false);
    app.set_camera_permission_pending(false);
    app.set_camera_permission_request_visible(false);
    app.set_camera_selection_supported(false);
    app.set_camera_permission_request_label("iOS-Kamerazugriff erlauben".into());
    app.set_camera_permission_status(
        "iOS-Kamerazugriff noch nicht geprüft. Status und Liste starten keine Aufnahme.".into(),
    );
    app.set_ios_camera_status(
        "Noch keine Kameraliste. Raumfreigabe ist hier noch nicht verfügbar.".into(),
    );
    let weak = Rc::downgrade(&ui);
    app.on_refresh_camera_permission(move || {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_request_camera_permission(move || {
        if let Some(ui) = weak.upgrade() {
            ui.request();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_query_ios_cameras(move || {
        if let Some(ui) = weak.upgrade() {
            ui.query();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_set_ios_camera_portrait(move |portrait| {
        if let Some(ui) = weak.upgrade() {
            ui.set_portrait(portrait);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_set_ios_camera_automatic(move |automatic| {
        if let Some(ui) = weak.upgrade() {
            ui.set_automatic(automatic);
        }
    });
    ui
}
impl<P: Backend> Ui<P> {
    fn set_automatic(&self, automatic: bool) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !self.idle(&app) || automatic == self.automatic.get() {
            return;
        }
        self.invalidate();
        self.automatic.set(automatic);
        app.set_ios_camera_automatic(automatic);
    }
    fn set_portrait(&self, portrait: bool) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let orientation = Orientation::from_portrait(portrait);
        if self.automatic.get()
            || !self.idle(&app)
            || orientation == self.orientation.get()
        {
            return;
        }
        // A new mode needs a new deliberate choice and fresh live consent.
        // Retained factories from the previous list are revoked, never mutated.
        self.invalidate();
        self.orientation.set(orientation);
        app.set_ios_camera_portrait(portrait);
    }
    fn attach_sources(
        self: &Rc<Self>,
        app: &StudioWindow,
        selection: crate::source_choices::Selection,
    ) {
        self.attach_sources_with(app, selection, None);
    }
    fn attach_sources_with(
        self: &Rc<Self>,
        app: &StudioWindow,
        selection: crate::source_choices::Selection,
        routes: Option<OriginalRoutes>,
    ) {
        *self.selection.borrow_mut() = Some(selection);
        app.set_ios_camera_sources(true);
        app.set_ios_camera_originals(routes.is_some());
        app.set_camera_selection_supported(false);
        let weak = Rc::downgrade(self);
        let add_routes = routes.clone();
        app.on_authorize_camera(move |index| {
            if let Some(ui) = weak.upgrade() {
                ui.choose(None, index, add_routes.as_ref());
            }
        });
        let weak = Rc::downgrade(self);
        app.on_replace_camera(move |source, index| {
            if let Some(ui) = weak.upgrade() {
                ui.choose(Some(source), index, routes.as_ref());
            }
        });
        let weak = Rc::downgrade(self);
        app.on_remove_ios_room_camera(move |source| {
            if let Some(ui) = weak.upgrade() {
                ui.remove_in_room(source);
            }
        });
        self.render_sources(app);
        // No snapshot/permission/discovery during binding, including when an
        // existing audio/receive selection is already present.
    }
    fn render_sources(&self, app: &StudioWindow) {
        let devices = self.devices.borrow().clone();
        if let Some(devices) = devices {
            devices.selected(app);
        } else if let Some(selection) = self.selection.borrow().clone() {
            crate::device_ui::render_selection(app, &selection);
        }
    }
    fn choose(&self, source: Option<i32>, index: i32, routes: Option<&OriginalRoutes>) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !(self.idle(&app) || self.room_editable(&app)) {
            return;
        }
        let Some(selection) = self.selection.borrow().clone() else {
            return;
        };
        let result = self.select(index).and_then(|(camera, label)| {
            let source = source
                .map(usize::try_from)
                .transpose()
                .map_err(|_| "Aufnahmequelle nicht mehr vorhanden.")?;
            let mut choices = selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            if let Some((live, original)) = routes {
                return choices.set_ios_original_camera_with(
                    source,
                    camera,
                    label,
                    live.clone(),
                    original.clone(),
                );
            }
            match source {
                Some(source) => choices.replace_ios_camera(source, camera, label),
                None => choices.add_ios_camera(camera, label),
            }
        });
        // SDK status is re-read outside the shared selection mutex. Any loss
        // revokes the entire catalog token, including the just-installed choice.
        if !self.requests.status().closed && !self.backend.snapshot().granted() {
            self.invalidate();
        }
        self.render_sources(&app);
        app.set_source_error(result.err().unwrap_or_default().into());
        self.refresh();
    }
    fn remove_in_room(&self, source: i32) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !self.room_editable(&app) {
            return;
        }
        let (Some(selection), Ok(source)) =
            (self.selection.borrow().clone(), usize::try_from(source))
        else {
            return;
        };
        let result = selection.lock().unwrap().remove_ios_room_camera(source);
        self.render_sources(&app);
        app.set_source_error(result.err().unwrap_or_default().into());
    }
    fn epoch(&self, generation: u64) -> bool {
        !self.requests.status().closed
            && generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == generation
    }
    fn idle(&self, app: &StudioWindow) -> bool {
        self.available(app)
            && !app.get_connected()
            && !app.get_source_choice_locked()
            && !self
                .selection
                .borrow()
                .as_ref()
                .is_some_and(|selection| selection.lock().map_or(true, |choices| choices.locked()))
    }
    fn room_editable(&self, app: &StudioWindow) -> bool {
        app.get_ios_camera_originals()
            && app.get_source_choice_locked()
            && matches!(app.get_recording_phase(), 0 | 2)
            && self.available(app)
            && self.selection.borrow().as_ref().is_some_and(|selection| {
                selection.lock().is_ok_and(|choices| choices.ios_camera_in_room())
            })
    }
    fn available(&self, app: &StudioWindow) -> bool {
        !self.busy.get()
            && self.epoch(self.lifecycle.interruption_count())
            && !app.get_busy()
            && !app.get_screen_handover_pending()
            && !app.get_devices_busy()
            && !app.get_export_running()
            && !app.get_folder_picker_open()
            && !app.get_document_export_active()
            && !app.get_camera_permission_pending()
            && !app.get_microphone_permission_pending()
    }
    fn invalidate(&self) {
        self.catalog.borrow_mut().take();
        if let Some(app) = self.window.upgrade() {
            if self.selection.borrow().is_some() {
                self.present_catalog(&app, Vec::new());
                app.set_camera_selection_supported(false);
            }
            app.set_ios_camera_rows(ModelRc::new(VecModel::from(
                Vec::<slint::SharedString>::new(),
            )));
            app.set_ios_camera_status(
                "Kameraliste erneut prüfen. Quellenwahl und Raumfreigabe bleiben erforderlich."
                    .into(),
            );
        }
    }
    fn refresh(&self) {
        if self.requests.status().closed {
            return;
        }
        let snapshot = self.backend.snapshot();
        let status = self.requests.status();
        if status.closed {
            return;
        }
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let pending = status.pending || status.process_busy;
        let stale = self
            .catalog
            .borrow()
            .as_ref()
            .is_some_and(|c| !self.epoch(c.generation));
        if pending || !snapshot.granted() || stale {
            self.invalidate();
        }
        app.set_camera_permission_pending(pending);
        app.set_camera_permission_granted(!pending && snapshot.granted());
        app.set_camera_permission_request_visible(
            snapshot.requestable() && !pending && !status.process_closed,
        );
        if self.selection.borrow().is_some() {
            let current = self.catalog.borrow().as_ref().is_some_and(|catalog| {
                self.epoch(catalog.generation) && !catalog.entries.is_empty()
            });
            app.set_camera_selection_supported(!pending && snapshot.granted() && current);
            self.render_sources(&app);
        }
        let mut message = snapshot.message(pending, status.failed).to_owned();
        if status.process_closed {
            message.push_str(" Weitere Systemfragen sind in diesem App-Prozess nicht verfügbar.");
        }
        app.set_camera_permission_status(message.into());
    }
    fn request(&self) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !self.idle(&app) {
            return;
        }
        let generation = self.lifecycle.interruption_count();
        let Some(callback) = self
            .requests
            .begin_if(self.backend.snapshot().requestable())
        else {
            self.refresh();
            return;
        };
        self.refresh();
        if !callback.current() || !self.epoch(generation) {
            callback.not_started();
            self.refresh();
            return;
        }
        let (reply, window) = (callback.clone(), self.window.clone());
        let result = self.backend.request(move |_granted| {
            // A callback BOOL is not a capability. Read actual status on main.
            reply.notify(|update| {
                window
                    .upgrade_in_event_loop(move |app| {
                        update.apply(|| app.invoke_refresh_camera_permission());
                    })
                    .map_err(|_| ())
            });
        });
        match result {
            Ok(handle) => {
                if callback.current() {
                    self.keepalive.borrow_mut().replace(handle);
                }
            }
            Err(NotStarted(message)) => {
                callback.not_started();
                if callback.current() {
                    app.set_source_error(message.into());
                    self.refresh();
                }
            }
        }
    }
    fn query(&self) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let in_room = self.room_editable(&app);
        if !(self.idle(&app) || in_room) {
            return;
        }
        if !in_room {
            self.invalidate();
        }
        self.refresh();
        let generation = self.lifecycle.interruption_count();
        if !self.epoch(generation) || !self.backend.snapshot().granted() {
            return;
        }
        self.busy.set(true);
        app.set_devices_busy(true);
        let list = self.backend.inventory();
        if self.requests.status().closed {
            self.busy.set(false);
            app.set_devices_busy(false);
            return;
        }
        let granted = self.backend.snapshot().granted();
        self.busy.set(false);
        app.set_devices_busy(false);
        if !granted || !self.epoch(generation) {
            self.invalidate();
            self.refresh();
            return;
        }
        let valid = list.devices.len() <= MAX_PER_KIND
            && list.devices.iter().enumerate().all(|(i, d)| {
                d.kind == Kind::Camera
                    && !d.id.is_empty()
                    && d.id.encode_utf16().count() <= MAX_TEXT
                    && !d.id.chars().any(char::is_control)
                    && !d.label.trim().is_empty()
                    && d.label.encode_utf16().count() <= MAX_TEXT
                    && !d.label.contains('\0')
                    && !list.devices[..i].iter().any(|old| old.id == d.id)
            });
        if !valid {
            app.set_ios_camera_status("Kameraliste ist nicht eindeutig oder überschreitet die Metadatengrenze. Erneut prüfen.".into());
            return;
        }
        let rows = list
            .rows()
            .into_iter()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>();
        app.set_ios_camera_rows(ModelRc::new(VecModel::from(rows)));
        app.set_ios_camera_status(list.summary().into());
        let entries = list.devices.into_iter().map(|d| (d.id, d.label)).collect();
        {
            let mut catalog = self.catalog.borrow_mut();
            if let Some(current) = catalog.as_mut() {
                // Updating metadata in the same room and lifecycle epoch
                // keeps the grant of a camera that is already recording.
                current.entries = entries;
            } else {
                *catalog = Some(Catalog {
                    generation,
                    admitted: Arc::new(AtomicBool::new(true)),
                    entries,
                });
            }
        }
        if self.selection.borrow().is_some() {
            let entries = self.catalog.borrow().as_ref().unwrap().entries.clone();
            self.present_catalog(&app, entries);
            self.refresh();
        }
    }
    fn present_catalog(&self, app: &StudioWindow, entries: Vec<(String, String)>) {
        let devices = self.devices.borrow().clone();
        if let Some(devices) = devices {
            devices.present_ios_cameras(app, entries);
        } else {
            let labels: Vec<_> = entries
                .into_iter()
                .map(|(_, label)| slint::SharedString::from(label))
                .collect();
            app.set_camera_add_index(ModelRc::new(VecModel::from(
                (0..labels.len() as i32).collect::<Vec<_>>(),
            )));
            app.set_camera_add_labels(ModelRc::new(VecModel::from(labels.clone())));
            app.set_camera_labels(ModelRc::new(VecModel::from(labels)));
            self.render_sources(app);
        }
    }
    /// Validate an explicit camera choice without opening a capture source.
    pub(crate) fn select(&self, index: i32) -> Result<(Camera, String), String> {
        let Some(app) = self.window.upgrade() else {
            return Err("Kameraauswahl geschlossen.".into());
        };
        if !(self.idle(&app) || self.room_editable(&app)) {
            return Err("Kameraauswahl ist gerade nicht verfügbar.".into());
        }
        self.refresh();
        if self.requests.status().closed {
            return Err("Kameraauswahl geschlossen.".into());
        }
        if !self.backend.snapshot().granted() {
            return Err("Zuerst den Kamerazugriff erlauben und die Liste prüfen.".into());
        }
        let (generation, token, id, label) = {
            let catalog = self.catalog.borrow();
            let catalog = catalog
                .as_ref()
                .ok_or("Kameraliste zuerst ausdrücklich erneut prüfen.")?;
            let (id, label) = usize::try_from(index)
                .ok()
                .and_then(|i| catalog.entries.get(i))
                .ok_or("Kamera nicht mehr in der geprüften Liste.")?;
            (
                catalog.generation,
                catalog.admitted.clone(),
                id.clone(),
                label.clone(),
            )
        };
        // The SDK angle belongs to this camera choice, shared by live and original.
        let orientation =
            if self.automatic.get() {
                let result = self.backend.orientation(&id);
                if !self.backend.snapshot().granted()
                    || !self.epoch(generation)
                    || !token.load(Ordering::Acquire)
                {
                    self.invalidate();
                    return Err("Kameraausrichtung unterbrochen. Kameraliste erneut prüfen.".into());
                }
                result?
            } else {
                self.orientation.get()
            };
        let camera = Camera::selected_under(id, self.lifecycle.clone(), token)
            .map_err(|e| e.to_string())?
            .with_orientation(orientation);
        let granted = self.backend.snapshot().granted();
        if !granted || !self.epoch(generation) || !camera.current() {
            camera.revoke();
            self.invalidate();
            return Err("Kameraauswahl unterbrochen oder Freigabe entzogen. Erneut prüfen.".into());
        }
        let label = if self.automatic.get() {
            format!(
                "{label} ({}°{})",
                orientation.angle(),
                if orientation.portrait() {
                    ", Hochformat"
                } else {
                    ", Querformat"
                }
            )
        } else {
            label
        };
        Ok((camera, label))
    }
    pub(crate) fn shutdown(&self) {
        self.requests.shutdown();
        self.invalidate();
        self.keepalive.borrow_mut().take();
    }
}
impl<P: Backend> Drop for Ui<P> {
    fn drop(&mut self) {
        self.requests.shutdown();
        self.catalog.get_mut().take();
        self.keepalive.get_mut().take();
    }
}

#[cfg(test)]
mod tests;
