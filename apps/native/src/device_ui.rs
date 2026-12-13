use super::{
    StudioWindow,
    devices::{self, Inventory, QueryWorker},
    source_choices::Selection,
};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
#[cfg(any(target_os = "macos", target_os = "android", test))]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
#[cfg(any(target_os = "macos", test))]
struct MacCatalog {
    admitted: Arc<AtomicBool>,
    inputs: Vec<(String, String, Option<devices::AudioFormat>)>,
    cameras: Vec<(String, String, bool)>,
}
#[cfg(any(target_os = "macos", test))]
impl Default for MacCatalog {
    fn default() -> Self {
        Self {
            admitted: Arc::new(AtomicBool::new(false)),
            inputs: Vec::new(),
            cameras: Vec::new(),
        }
    }
}
#[cfg(any(target_os = "macos", test))]
impl Drop for MacCatalog {
    fn drop(&mut self) {
        self.admitted.store(false, Ordering::Release);
    }
}

/// UI polling exists only while the one owned query is running. The query never
/// posts a callback or touches Slint/COM objects belonging to the UI thread.
pub(crate) struct DeviceUi {
    #[cfg(any(target_os = "android", test))]
    android_camera_catalog: RefCell<Arc<AtomicBool>>,
    #[cfg(any(target_os = "macos", test))]
    mac_catalog: RefCell<MacCatalog>,
    worker: RefCell<QueryWorker>,
    timer: slint::Timer,
    closing: Cell<bool>,
    cameras: RefCell<Vec<(String, String)>>,
    previous_camera: RefCell<slint::SharedString>,
    microphones: RefCell<Vec<(String, String)>>,
    #[cfg(any(target_os = "android", windows, target_os = "macos"))]
    outputs: RefCell<Vec<(String, String)>>,
    #[cfg(any(target_os = "android", windows, target_os = "macos"))]
    playback: super::playback::Controls,
    selection: Selection,
}
impl DeviceUi {
    pub(crate) fn present(&self, app: &StudioWindow, list: Inventory) {
        if self.closing.get() {
            return;
        }
        #[cfg(any(target_os = "android", test))]
        {
            self.retire_android_cameras();
            *self.android_camera_catalog.borrow_mut() = Arc::new(AtomicBool::new(true));
        }
        #[cfg(any(target_os = "macos", test))]
        {
            self.retire_mac_catalog();
            *self.mac_catalog.borrow_mut() = MacCatalog {
                admitted: Arc::new(AtomicBool::new(true)),
                inputs: list
                    .devices
                    .iter()
                    .filter(|d| d.kind == devices::Kind::Input)
                    .map(|d| {
                        (
                            d.id.clone(),
                            d.label.clone(),
                            if d.issue.is_none() {
                                d.audio_format
                            } else {
                                None
                            },
                        )
                    })
                    .collect(),
                cameras: list
                    .devices
                    .iter()
                    .filter(|d| d.kind == devices::Kind::Camera)
                    .map(|d| (d.id.clone(), d.label.clone(), d.issue.is_none()))
                    .collect(),
            };
        }
        #[cfg(any(target_os = "android", windows, target_os = "macos"))]
        self.present_outputs(app, &list);
        if !app.get_ios_camera_originals() {
            *self.cameras.borrow_mut() = list
                .devices
                .iter()
                .filter(|d| d.kind == devices::Kind::Camera)
                .map(|d| (d.id.clone(), d.label.clone()))
                .collect();
        }
        *self.microphones.borrow_mut() = list
            .devices
            .iter()
            .filter(|d| d.kind == devices::Kind::Input)
            .map(|d| (d.id.clone(), d.label.clone()))
            .collect();
        render(app, list);
        if app.get_ios_camera_originals() {
            self.render_camera_labels(app);
        }
        #[cfg(any(target_os = "android", target_os = "macos", test))]
        self.selected(app);
        self.render_choices(app);
    }
    #[cfg(any(target_os = "android", windows, target_os = "macos"))]
    fn present_outputs(&self, app: &StudioWindow, list: &Inventory) {
        *self.outputs.borrow_mut() = list
            .devices
            .iter()
            .filter(|d| d.kind == devices::Kind::Output)
            .map(|d| (d.id.clone(), d.label.clone()))
            .collect();
        self.render_outputs(app);
    }
    #[cfg(any(target_os = "android", windows, target_os = "macos"))]
    fn render_outputs(&self, app: &StudioWindow) {
        let outputs = self.outputs.borrow();
        let mut labels = vec![slint::SharedString::from(system_output_label())];
        labels.extend(outputs.iter().map(|(_, label)| label.as_str().into()));
        let index = match self.playback.preferred_output() {
            None => 0,
            Some((id, label)) => match outputs.iter().position(|(available, _)| available == &id) {
                Some(i) => i + 1,
                None => {
                    labels.push(format!("{label} (nicht verfügbar)").into());
                    outputs.len() + 1
                }
            },
        };
        app.set_output_labels(ModelRc::new(VecModel::from(labels)));
        app.set_output_choice(index as i32);
    }
    #[cfg(any(windows, target_os = "macos"))]
    fn present_output_query(&self, app: &StudioWindow, list: Inventory) {
        self.present_outputs(app, &list);
        app.set_devices_busy(false);
        let issue = if self.outputs.borrow().is_empty() {
            list.issues
                .first()
                .map_or("Keine Audioausgänge gefunden.", String::as_str)
        } else {
            ""
        };
        app.set_output_error(issue.into());
    }
    fn poll_query(
        self: &Rc<Self>,
        app: &StudioWindow,
        present: fn(&Self, &StudioWindow, Inventory),
    ) {
        let (weak_state, weak_app) = (Rc::downgrade(self), app.as_weak());
        self.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(50),
            move || {
                let Some(state) = weak_state.upgrade() else {
                    return;
                };
                if state.closing.get() {
                    state.timer.stop();
                    return;
                }
                let result = state.worker.borrow_mut().poll();
                if let Some(list) = result {
                    state.timer.stop();
                    if let Some(app) = weak_app.upgrade() {
                        present(&state, &app, list);
                    }
                }
            },
        );
    }
    fn editable(&self, app: &StudioWindow) -> bool {
        !self.closing.get()
            && !app.get_busy()
            && !app.get_screen_handover_pending()
            && !app.get_source_choice_locked()
            && !app.get_devices_busy()
    }
    /// Source rows plus the lobby's chosen camera/microphone fields; every
    /// selection change must refresh both (TASK-0261: an Android camera choice
    /// updated only the rows, so the lobby showed "no camera" and a second
    /// choice took the add path).
    pub(crate) fn selected(&self, app: &StudioWindow) {
        render_selection(app, &self.selection);
        self.render_choices(app);
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn present_ios_cameras(&self, app: &StudioWindow, cameras: Vec<(String, String)>) {
        *self.cameras.borrow_mut() = cameras;
        self.render_camera_labels(app);
        self.selected(app);
    }
    fn render_camera_labels(&self, app: &StudioWindow) {
        let labels: Vec<_> = self
            .cameras
            .borrow()
            .iter()
            .map(|(_, label)| slint::SharedString::from(label.clone()))
            .collect();
        app.set_camera_labels(ModelRc::new(VecModel::from(labels)));
    }
    /// First chosen camera/microphone as (row, list position) for the lobby
    /// fields and device menus; -1 when nothing is chosen or listed.
    fn render_choices(&self, app: &StudioWindow) {
        let ids = self.selection.lock().unwrap().device_ids();
        let find = |kind: devices::Kind, list: &RefCell<Vec<(String, String)>>| {
            ids.iter()
                .position(|(k, _)| *k == kind)
                .map(|row| {
                    let choice = list
                        .borrow()
                        .iter()
                        .position(|(id, _)| *id == ids[row].1)
                        .map_or(-1, |i| i as i32);
                    (row as i32, choice)
                })
                .unwrap_or((-1, -1))
        };
        let (camera_row, camera_choice) = find(devices::Kind::Camera, &self.cameras);
        let (microphone_row, microphone_choice) = find(devices::Kind::Input, &self.microphones);
        app.set_camera_source(camera_row);
        app.set_camera_choice(camera_choice);
        self.render_camera_recovery(app);
        app.set_microphone_source(microphone_row);
        app.set_microphone_choice(microphone_choice);
        // Per chosen source row: its position in the device list (-1: not
        // listed, e.g. a screen row) and whether it is a microphone.
        let rows = app.get_selected_sources().row_count();
        let mut choices: Vec<i32> = ids
            .iter()
            .map(|(kind, id)| {
                let list = match kind {
                    devices::Kind::Camera => &self.cameras,
                    devices::Kind::Input => &self.microphones,
                    _ => return -1,
                };
                list.borrow().iter().position(|(d, _)| d == id).map_or(-1, |i| i as i32)
            })
            .collect();
        let mut microphones: Vec<bool> = ids.iter().map(|(k, _)| *k == devices::Kind::Input).collect();
        choices.resize(rows.max(choices.len()), -1);
        microphones.resize(rows.max(microphones.len()), false);
        if app.get_source_choices().iter().ne(choices.iter().copied()) {
            app.set_source_choices(ModelRc::new(VecModel::from(choices)));
        }
        if app.get_source_is_microphone().iter().ne(microphones.iter().copied()) {
            app.set_source_is_microphone(ModelRc::new(VecModel::from(microphones)));
        }
        let live = self.selection.lock().unwrap().live_rows();
        let mut live_rows = live.clone();
        live_rows.resize(rows.max(live.len()), false);
        if app.get_source_live().iter().ne(live_rows.iter().copied()) {
            app.set_source_live(ModelRc::new(VecModel::from(live_rows)));
        }
        let count = |kind: devices::Kind| ids.iter().filter(|(k, _)| *k == kind).count() as i32;
        app.set_camera_count(count(devices::Kind::Camera));
        app.set_microphone_count(count(devices::Kind::Input));
        // "Add" menus list only devices not chosen yet (Paul, 25.11.); each
        // entry keeps its position in the full list for authorize-*.
        let free = |kind: devices::Kind,
                    list: &RefCell<Vec<(String, String)>>,
                    labels: ModelRc<slint::SharedString>|
         -> (Vec<slint::SharedString>, Vec<i32>) {
            let list = list.borrow();
            labels
                .iter()
                .enumerate()
                .filter(|(n, _)| {
                    list.get(*n)
                        .is_none_or(|(id, _)| !ids.iter().any(|(k, i)| *k == kind && i == id))
                })
                .map(|(n, label)| (label, n as i32))
                .unzip()
        };
        let (labels, index) = free(devices::Kind::Camera, &self.cameras, app.get_camera_labels());
        if app.get_camera_add_index().iter().ne(index.iter().copied())
            || app.get_camera_add_labels().iter().ne(labels.iter().cloned())
        {
            app.set_camera_add_labels(ModelRc::new(VecModel::from(labels)));
            app.set_camera_add_index(ModelRc::new(VecModel::from(index)));
        }
        let (labels, index) =
            free(devices::Kind::Input, &self.microphones, app.get_microphone_labels());
        if app.get_microphone_add_index().iter().ne(index.iter().copied())
            || app.get_microphone_add_labels().iter().ne(labels.iter().cloned())
        {
            app.set_microphone_add_labels(ModelRc::new(VecModel::from(labels)));
            app.set_microphone_add_index(ModelRc::new(VecModel::from(index)));
        }
    }
    fn render_camera_recovery(&self, app: &StudioWindow) {
        let previous = self.previous_camera.borrow();
        let choice = self
            .cameras
            .borrow()
            .iter()
            .position(|(id, _)| id == previous.as_str());
        app.set_camera_recovery_active(!previous.is_empty());
        app.set_previous_camera_choice(choice.map_or(-1, |index| index as i32));
    }
    /// Camera and microphone admission and removal in an open room.
    pub(crate) fn room_devices(&self, app: &StudioWindow) -> bool {
        matches!(app.get_recording_phase(), 0 | 2)
            && !self.closing.get()
            && !app.get_devices_busy()
            && !app.get_screen_handover_pending()
            && self.selection.lock().unwrap().devices_in_room()
    }
    fn authorize(&self, app: &StudioWindow, kind: devices::Kind, index: i32) {
        if !(self.editable(app) || self.room_devices(app))
            || !devices::source_selection_supported(kind)
        {
            return;
        }
        #[cfg(target_os = "android")]
        if kind == devices::Kind::Input && !super::android_platform::microphone_granted() {
            super::android_platform::refresh_permission_ui();
            app.set_source_error("Zuerst den Android-Mikrofonzugriff erlauben.".into());
            return;
        }
        let list = if kind == devices::Kind::Camera {
            &self.cameras
        } else {
            &self.microphones
        };
        let Some((id, label)) = usize::try_from(index)
            .ok()
            .and_then(|i| list.borrow().get(i).cloned())
        else {
            return;
        };
        let result = self.selection.lock().unwrap().add(kind, id, label);
        app.set_source_error(result.err().unwrap_or_default().into());
        self.selected(app);
    }
    fn replace(&self, app: &StudioWindow, kind: devices::Kind, source: i32, device: i32) {
        if !(self.editable(app) || self.room_devices(app))
            || !devices::source_selection_supported(kind)
        {
            return;
        }
        #[cfg(target_os = "android")]
        if kind == devices::Kind::Input && !super::android_platform::microphone_granted() {
            super::android_platform::refresh_permission_ui();
            app.set_source_error("Zuerst den Android-Mikrofonzugriff erlauben.".into());
            return;
        }
        let list = if kind == devices::Kind::Camera {
            &self.cameras
        } else {
            &self.microphones
        };
        let Some((index, (id, label))) = usize::try_from(source).ok().zip(
            usize::try_from(device)
                .ok()
                .and_then(|i| list.borrow().get(i).cloned()),
        ) else {
            return;
        };
        let result = self
            .selection
            .lock()
            .unwrap()
            .replace(index, kind, id, label);
        app.set_source_error(result.err().unwrap_or_default().into());
        self.selected(app);
    }
    pub(crate) fn shutdown(&self) {
        self.closing.set(true);
        #[cfg(any(target_os = "android", test))]
        self.retire_android_cameras();
        #[cfg(any(target_os = "macos", test))]
        self.retire_mac_catalog();
        self.selection.lock().unwrap().pause_live();
        self.timer.stop();
        self.worker.borrow_mut().shutdown();
    }
    /// Bounded main-thread platform metadata query. No worker/polling loop is
    /// needed for the passive iOS session properties; use the same display and
    /// source-choice owner, and never hold its mutex across a native call.
    pub(crate) fn query_inline(&self, app: &StudioWindow, read: impl FnOnce() -> Inventory) {
        if !self.editable(app)
            || app.get_connected()
            || app.get_export_running()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
            || app.get_microphone_permission_pending()
            || app.get_camera_permission_pending()
        {
            return;
        }
        let cleared = {
            let mut choices = self.selection.lock().unwrap();
            if choices.locked() {
                return;
            }
            choices.clear()
        };
        if let Err(message) = cleared {
            app.set_source_error(message.into());
            return;
        }
        self.selected(app);
        app.set_devices_busy(true);
        let list = read();
        self.present(app, list);
    }
    pub(crate) fn join(&self) {
        self.shutdown();
        self.worker.borrow_mut().join();
    }
    #[cfg(any(target_os = "android", test))]
    fn retire_android_cameras(&self) {
        self.android_camera_catalog
            .borrow()
            .store(false, Ordering::Release);
        self.selection.lock().unwrap().revoke_android_cameras();
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn android_camera(&self, index: usize) -> Option<(String, String, Arc<AtomicBool>)> {
        if self.closing.get() {
            return None;
        }
        let catalog = self.android_camera_catalog.borrow();
        if !catalog.load(Ordering::Acquire) {
            return None;
        }
        let (id, label) = self.cameras.borrow().get(index)?.clone();
        super::android_cameras::decode_id(&id).ok()?;
        Some((id, label, catalog.clone()))
    }
    #[cfg(any(target_os = "macos", test))]
    fn retire_mac_catalog(&self) {
        *self.mac_catalog.borrow_mut() = MacCatalog::default();
        self.selection.lock().unwrap().revoke_macos_cameras();
    }
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn macos_camera(&self, index: usize) -> Option<(String, String, Arc<AtomicBool>)> {
        if self.closing.get() {
            return None;
        }
        let catalog = self.mac_catalog.borrow();
        if !catalog.admitted.load(Ordering::Acquire) {
            return None;
        }
        let (id, label, healthy) = catalog.cameras.get(index)?;
        if !healthy || !super::video_source::macos::valid_id(id) {
            return None;
        }
        Some((id.clone(), label.clone(), catalog.admitted.clone()))
    }
    /// Metadata from this exact explicit list; no new query or permission call.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn mac_input(
        &self,
        index: usize,
    ) -> Option<(
        String,
        String,
        super::audio_worker::Settings,
        Arc<AtomicBool>,
    )> {
        if self.closing.get() {
            return None;
        }
        let catalog = self.mac_catalog.borrow();
        if !catalog.admitted.load(Ordering::Acquire) {
            return None;
        }
        let (id, label, format) = catalog.inputs.get(index)?;
        let format = format.as_ref()?;
        let settings = super::audio_worker::Settings {
            sample_rate: format.sample_rate,
            channels: format.channels,
        };
        settings.validate().ok()?;
        Some((
            id.clone(),
            label.clone(),
            settings,
            catalog.admitted.clone(),
        ))
    }
}

pub(crate) fn render_selection(app: &StudioWindow, selection: &Selection) {
    let choices = selection.lock().unwrap();
    app.set_source_count(choices.len() as i32);
    app.set_live_can_request(choices.has_camera());
    app.set_live_requested(choices.live_requested());
    app.set_screen_live_can_request(choices.screen_live_available());
    app.set_screen_live_requested(choices.screen_live_requested());
    app.set_audio_can_request(choices.has_microphone());
    app.set_audio_requested(choices.audio_requested());
    #[cfg(any(target_os = "ios", test))]
    {
        app.set_ios_output_consent_selected(choices.ios_output_selected());
    }
    app.set_original_audio_muted(choices.original_muted(devices::Kind::Input));
    app.set_original_video_muted(choices.original_muted(devices::Kind::Camera));
    {
        let (mic, camera) = choices.live_labels();
        localtake_native_core::diagnostics::set_inputs(
            mic.as_deref().filter(|_| choices.audio_requested()),
            camera.as_deref().filter(|_| choices.live_requested()),
        );
    }
    let camera_rows = choices.camera_rows();
    if app
        .get_source_is_camera()
        .iter()
        .ne(camera_rows.iter().copied())
    {
        app.set_source_is_camera(ModelRc::new(VecModel::from(camera_rows)));
    }
    let labels: Vec<_> = choices
        .rows()
        .into_iter()
        .map(slint::SharedString::from)
        .collect();
    if app.get_selected_sources().iter().ne(labels.iter().cloned()) {
        app.set_selected_sources(ModelRc::new(VecModel::from(labels)));
    }
    // ScreenUi reads the same choice owner; never invoke it under this mutex.
    drop(choices);
    app.invoke_screen_selection_changed();
}

pub(crate) fn render(app: &StudioWindow, list: Inventory) {
    app.set_devices_busy(false);
    app.set_device_status(list.summary().into());
    app.set_camera_labels(ModelRc::new(VecModel::from(
        list.devices
            .iter()
            .filter(|d| d.kind == devices::Kind::Camera)
            .map(|d| slint::SharedString::from(d.label.clone()))
            .collect::<Vec<_>>(),
    )));
    app.set_microphone_labels(ModelRc::new(VecModel::from(
        list.devices
            .iter()
            .filter(|d| d.kind == devices::Kind::Input)
            .map(|d| slint::SharedString::from(d.label.clone()))
            .collect::<Vec<_>>(),
    )));
    // The lobby preselects the system default (else the first) of each kind.
    let default_of = |kind| {
        list.devices
            .iter()
            .filter(|d| d.kind == kind)
            .position(|d| d.is_default)
            .unwrap_or(0) as i32
    };
    app.set_camera_default(default_of(devices::Kind::Camera));
    app.set_microphone_default(default_of(devices::Kind::Input));
    let rows = list
        .rows()
        .into_iter()
        .map(slint::SharedString::from)
        .collect::<Vec<_>>();
    app.set_device_rows(ModelRc::new(VecModel::from(rows)));
}

#[allow(dead_code)] // Separate UI probe uses its own non-capturing selection.
pub(crate) fn bind(app: &StudioWindow) -> Rc<DeviceUi> {
    bind_with_selection(app, Default::default())
}
#[allow(dead_code)] // Standalone probes have no shared room playback control.
pub(crate) fn bind_with_selection(app: &StudioWindow, selection: Selection) -> Rc<DeviceUi> {
    bind_with_playback(app, selection, Default::default())
}
pub(crate) fn bind_with_playback(
    app: &StudioWindow,
    selection: Selection,
    playback: super::playback::Controls,
) -> Rc<DeviceUi> {
    #[cfg(not(any(target_os = "android", windows, target_os = "macos")))]
    let _ = playback;
    let state = Rc::new(DeviceUi {
        #[cfg(any(target_os = "android", test))]
        android_camera_catalog: RefCell::new(Arc::new(AtomicBool::new(false))),
        #[cfg(any(target_os = "macos", test))]
        mac_catalog: RefCell::default(),
        worker: RefCell::new(QueryWorker::default()),
        timer: slint::Timer::default(),
        closing: Cell::new(false),
        cameras: RefCell::new(Vec::new()),
        previous_camera: RefCell::default(),
        microphones: RefCell::new(Vec::new()),
        #[cfg(any(target_os = "android", windows, target_os = "macos"))]
        outputs: RefCell::new(Vec::new()),
        #[cfg(any(target_os = "android", windows, target_os = "macos"))]
        playback,
        selection,
    });
    app.set_devices_supported(devices::supported());
    app.set_camera_selection_supported(devices::source_selection_supported(devices::Kind::Camera));
    app.set_microphone_selection_supported(devices::source_selection_supported(
        devices::Kind::Input,
    ));
    app.set_output_choice_supported(cfg!(any(target_os = "android", windows, target_os = "macos")));
    app.set_room_output_choice_supported(cfg!(any(windows, target_os = "macos")));
    app.set_room_devices_supported(cfg!(any(windows, target_os = "macos", target_os = "android")));
    #[cfg(any(target_os = "android", windows, target_os = "macos"))]
    {
        state.render_outputs(app);
        let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
        app.on_choose_output(move |index| {
            let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
                return;
            };
            if state.closing.get()
                || app.get_devices_busy()
                || cfg!(target_os = "android") && !state.editable(&app)
            {
                return;
            }
            let chosen = if index == 0 {
                Some((None, String::new()))
            } else {
                usize::try_from(index)
                    .ok()
                    .and_then(|i| i.checked_sub(1))
                    .and_then(|i| state.outputs.borrow().get(i).cloned())
                    .map(|(id, label)| (Some(id), label))
            };
            let Some((id, label)) = chosen else {
                return;
            };
            #[cfg(target_os = "android")]
            let result = state.playback.select_output(id.as_deref(), &label);
            #[cfg(any(windows, target_os = "macos"))]
            let result = state
                .playback
                .select_desktop_output(id.as_deref().map(|id| (id, label.as_str())));
            app.set_output_error(result.err().unwrap_or_default().into());
            state.render_outputs(&app);
            super::playback_ui::render(&app, &state.playback);
        });
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
        app.on_query_outputs(move || {
            let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
                return;
            };
            if state.closing.get() || app.get_devices_busy() {
                return;
            }
            let started = state.worker.borrow_mut().start_with(devices::query_outputs);
            match started {
                Ok(true) => {
                    app.set_devices_busy(true);
                    app.set_output_error("".into());
                    state.poll_query(&app, DeviceUi::present_output_query);
                }
                Ok(false) => (),
                Err(_) => {
                    app.set_output_error("Audioausgänge konnten nicht abgefragt werden.".into())
                }
            }
        });
    }
    app.set_device_status(
        if devices::supported() {
            "Noch keine Geräteabfrage. „Geräte anzeigen“ liest die aktuelle Liste."
        } else {
            "Die Geräteabfrage ist auf dieser Plattform noch nicht verfügbar."
        }
        .into(),
    );
    let weak_state = Rc::downgrade(&state);
    let weak_app = app.as_weak();
    app.on_query_devices(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if state.closing.get()
            || !devices::supported()
            || app.get_busy()
            || app.get_source_choice_locked()
        {
            return;
        }
        #[cfg(target_os = "macos")]
        app.invoke_refresh_microphone_permission();
        let started = {
            let mut choices = state.selection.lock().unwrap();
            if choices.locked() {
                return;
            }
            let started = state.worker.borrow_mut().start();
            if matches!(started, Ok(true)) {
                let _ = choices.clear();
            }
            started
        };
        match started {
            Ok(true) => {
                #[cfg(any(target_os = "android", test))]
                state.retire_android_cameras();
                #[cfg(any(target_os = "macos", test))]
                state.retire_mac_catalog();
                state.cameras.borrow_mut().clear();
                state.microphones.borrow_mut().clear();
                state.selected(&app);
                app.set_source_error("".into());
                app.set_camera_labels(ModelRc::new(VecModel::from(
                    Vec::<slint::SharedString>::new(),
                )));
                app.set_microphone_labels(ModelRc::new(VecModel::from(
                    Vec::<slint::SharedString>::new(),
                )));
                state.render_choices(&app);
                app.set_devices_busy(true);
                app.set_device_rows(ModelRc::new(VecModel::from(
                    Vec::<slint::SharedString>::new(),
                )));
                app.set_device_status("Geräteliste wird gelesen …".into());
                state.poll_query(&app, DeviceUi::present);
            }
            Ok(false) => {}
            Err(_) => app.set_device_status(
                "Die Geräteabfrage konnte nicht gestartet werden. Bitte erneut versuchen.".into(),
            ),
        }
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_authorize_camera(move |index| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        state.authorize(&app, devices::Kind::Camera, index);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_authorize_microphone(move |index| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        state.authorize(&app, devices::Kind::Input, index);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_update_camera_recovery(move |previous| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if *state.previous_camera.borrow() != previous {
            state.previous_camera.replace(previous);
            state.render_camera_recovery(&app);
        }
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_replace_camera(move |source, device| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        state.replace(&app, devices::Kind::Camera, source, device);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_replace_microphone(move |source, device| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        state.replace(&app, devices::Kind::Input, source, device);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_remove_source(move |index| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if !(state.editable(&app) || state.room_devices(&app)) {
            return;
        }
        if let Ok(index) = usize::try_from(index) {
            let result = state.selection.lock().unwrap().remove(index);
            state.selected(&app);
            app.set_source_error(result.err().unwrap_or_default().into());
        }
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_choose_live_source(move |index| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        // Like a replacement: staged for the room between takes, never
        // inside a running take (that one keeps its pinned live choice).
        if state.closing.get() || app.get_recording_phase() != 0 || app.get_devices_busy() {
            return;
        }
        if let Ok(index) = usize::try_from(index) {
            let result = state.selection.lock().unwrap().choose_live_source(index);
            app.set_source_error(result.err().unwrap_or_default().into());
            state.selected(&app);
        }
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_revoke_sources(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if !state.editable(&app) {
            return;
        }
        let result = state.selection.lock().unwrap().clear();
        state.selected(&app);
        app.set_source_error(result.err().unwrap_or_default().into());
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_choose_screen_live(move |enabled| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        let android = app.get_android_screen_controls()
            && !state.closing.get()
            && !app.get_busy()
            && !app.get_screen_closing()
            && !app.get_screen_handover_pending()
            && !app.get_document_export_active()
            && !app.get_devices_busy();
        // Windows room share between takes (see Choices::screen_in_room).
        let room = !state.closing.get()
            && app.get_recording_phase() == 0
            && !app.get_screen_closing()
            && !app.get_screen_handover_pending()
            && state.selection.lock().unwrap().screen_in_room();
        if !state.editable(&app) && !android && !room {
            state.selected(&app);
            return;
        }
        if android && enabled {
            app.invoke_prepare_android_screen_live();
        }
        let result = state.selection.lock().unwrap().choose_screen_live(enabled);
        app.set_source_error(result.err().unwrap_or_default().into());
        state.selected(&app);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_toggle_screen_live(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if state.closing.get() {
            return;
        }
        let result = state.selection.lock().unwrap().toggle_screen_live();
        app.set_source_error(result.err().unwrap_or_default().into());
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_choose_live(move |enabled| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if !state.editable(&app) {
            state.selected(&app);
            return;
        }
        let result = state.selection.lock().unwrap().choose_live(enabled);
        app.set_source_error(result.err().unwrap_or_default().into());
        state.selected(&app);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_toggle_live(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if state.closing.get() {
            return;
        }
        let result = state.selection.lock().unwrap().toggle_live();
        app.set_source_error(result.err().unwrap_or_default().into());
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_toggle_original_audio(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if state.closing.get() {
            return;
        }
        let result = state
            .selection
            .lock()
            .unwrap()
            .toggle_original_mute(devices::Kind::Input);
        app.set_source_error(result.err().unwrap_or_default().into());
        state.selected(&app);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_toggle_original_video(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if state.closing.get() {
            return;
        }
        let result = state
            .selection
            .lock()
            .unwrap()
            .toggle_original_mute(devices::Kind::Camera);
        app.set_source_error(result.err().unwrap_or_default().into());
        state.selected(&app);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_choose_audio(move |enabled| {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if !state.editable(&app) {
            return;
        }
        let result = state.selection.lock().unwrap().choose_audio(enabled);
        app.set_source_error(result.err().unwrap_or_default().into());
        state.selected(&app);
    });
    let (weak_state, weak_app) = (Rc::downgrade(&state), app.as_weak());
    app.on_toggle_audio(move || {
        let (Some(state), Some(app)) = (weak_state.upgrade(), weak_app.upgrade()) else {
            return;
        };
        if state.closing.get() {
            return;
        }
        let result = state.selection.lock().unwrap().toggle_audio();
        app.set_source_error(result.err().unwrap_or_default().into());
    });
    state.selected(app);
    state
}
#[cfg(any(target_os = "android", windows, target_os = "macos"))]
fn system_output_label() -> &'static str {
    if cfg!(target_os = "android") {
        "Android-Systemausgabe beim Einschalten"
    } else if cfg!(target_os = "macos") {
        "Mac-Systemausgang"
    } else {
        "Windows-Standardausgabe"
    }
}
