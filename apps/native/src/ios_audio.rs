//! Explicit iOS permission, passive routes and a separate user-triggered input
//! probe. The probe borrows a session only until cleanup; no capture factory.
use super::{StudioWindow, device_ui::DeviceUi, devices::Inventory};
use localtake_native_core::Lifecycle;
use slint::ComponentHandle;
#[cfg(any(target_os = "ios", test))]
use std::time::Duration;
use std::{cell::RefCell, rc::Rc};
#[cfg(any(target_os = "ios", test))]
pub(crate) mod bridge;
mod inventory;
#[cfg(target_os = "ios")]
mod platform;
pub(crate) mod requests;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod scope;
pub(crate) mod selection;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod session;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod sources;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Permission {
    Undetermined,
    Denied,
    Granted,
    Unknown,
}
impl Permission {
    fn from_raw(value: isize) -> Self {
        match value {
            0x756e6474 => Self::Undetermined,
            0x64656e79 => Self::Denied,
            0x67726e74 => Self::Granted,
            _ => Self::Unknown,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Snapshot {
    pub permission: Permission,
    pub bundle: bool,
    pub purpose: bool,
}
impl Snapshot {
    fn requestable(self) -> bool {
        self.bundle && self.purpose && self.permission == Permission::Undetermined
    }
    fn granted(self) -> bool {
        self.bundle && self.purpose && self.permission == Permission::Granted
    }
    fn message(self, pending: bool, failed: bool) -> String {
        self.message_with_selection(pending, failed, false)
    }
    fn message_with_selection(self, pending: bool, failed: bool, selection: bool) -> String {
        let state = if !self.bundle {
            "Für den Mikrofonzugriff die zu diesem Programm gehörende LocalTake-App öffnen."
        } else if !self.purpose {
            "Der Mikrofon-Nutzungshinweis der App fehlt oder ist ungültig."
        } else if pending {
            "iOS-Mikrofonfreigabe wird angefragt. Bitte den Systemdialog beantworten."
        } else if failed {
            "Das Ergebnis der Mikrofonfrage konnte nicht angezeigt werden. Status erneut prüfen."
        } else {
            match self.permission {
                Permission::Undetermined => "iOS-Mikrofonzugriff noch nicht angefragt.",
                Permission::Denied => {
                    "iOS-Mikrofonzugriff abgelehnt. In den Einstellungen unter Datenschutz und Sicherheit prüfen."
                }
                Permission::Granted => "iOS-Mikrofonzugriff erlaubt.",
                Permission::Unknown => "iOS-Mikrofonfreigabe konnte nicht bestimmt werden.",
            }
        };
        let hint = if selection {
            "Vor jedem neuen Raum einen geprüften Eingang ausdrücklich auswählen."
        } else {
            "Mikrofonaufnahme ist auf iOS noch nicht verfügbar."
        };
        format!("{state} {hint} Eine Freigabe startet keine Aufnahme.")
    }
}
pub(crate) fn valid_purpose(value: Option<&str>) -> bool {
    value.is_some_and(|s| {
        !s.trim().is_empty() && !s.contains('\0') && s.encode_utf16().count() <= 4096
    })
}
pub(crate) fn valid_bundle(
    identifier: Option<&str>,
    bundle: &str,
    executable: &str,
    actual: &str,
) -> bool {
    let path = |s: &str| {
        s.starts_with('/')
            && s.len() <= 4096
            && !s.contains('\0')
            && !s.split('/').any(|p| matches!(p, "." | ".."))
    };
    identifier == Some("org.localtake.studio.dev")
        && path(bundle)
        && bundle.ends_with(".app")
        && path(executable)
        && executable == actual
        && executable
            .rsplit_once('/')
            .is_some_and(|(parent, name)| parent == bundle && !name.is_empty())
}

pub(crate) struct NotStarted(pub &'static str);
pub(crate) trait Backend: 'static {
    type KeepAlive;
    fn snapshot(&self) -> Snapshot;
    /// Every Err must prove that no native request was dispatched.
    fn request(
        &self,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<Self::KeepAlive, NotStarted>;
    /// Main-thread-only, bounded, read-only metadata. No source or session start.
    fn inventory(&self) -> Inventory;
    /// Explicit main-thread input probe, including acknowledged session rollback.
    /// No source, permission request or implicit port selection is permitted.
    fn active_inputs(&self, _lifecycle: Lifecycle) -> Inventory {
        Inventory::failure("Die Prüfung verfügbarer Eingänge ist hier nicht verfügbar.")
    }
}

pub(crate) struct Ui<P: Backend> {
    backend: P,
    requests: requests::Owner,
    keepalive: RefCell<Option<P::KeepAlive>>,
    window: slint::Weak<StudioWindow>,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    sources: Option<Rc<selection::Choices>>,
    #[cfg(any(target_os = "ios", test))]
    input_change: slint::Timer,
}
/// Normal iOS source/receive consent UI, sharing main's selection and close owner.
/// Binding performs no native query, permission request or audio activation.
#[cfg(target_os = "ios")]
pub(crate) fn bind_sources(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    choices: super::source_choices::Selection,
    owner: Rc<scope::Native>,
) -> Rc<Ui<platform::Native>> {
    let sources = selection::Choices::new(choices, owner, lifecycle.clone());
    bind_sources_with(app, devices, lifecycle, platform::Native, sources)
}
/// Metadata-only binding for isolated permission/inventory probes.
pub(crate) fn bind_with<P: Backend>(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    backend: P,
) -> Rc<Ui<P>> {
    bind_inner(app, devices, lifecycle, backend, None)
}
/// Source/receive binding shared by normal iOS main and portable Slint probes.
/// Probes may supply a synthetic owner without any native capture capability.
pub(crate) fn bind_sources_with<P: Backend>(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    backend: P,
    sources: Rc<selection::Choices>,
) -> Rc<Ui<P>> {
    let ui = bind_inner(app, devices, lifecycle, backend, Some(sources));
    app.set_ios_audio_candidate(true);
    #[cfg(any(target_os = "ios", test))]
    app.set_ios_room_inputs_supported(
        ui.sources
            .as_ref()
            .is_some_and(|sources| sources.room_devices_supported()),
    );
    app.set_microphone_permission_status("iOS-Mikrofonzugriff noch nicht geprüft. Zugriff erlauben, verfügbare Eingänge prüfen und vor jedem Raumöffnen ausdrücklich auswählen. Die Auswahl startet keine Aufnahme.".into());
    let weak = Rc::downgrade(&ui);
    app.on_ios_audio_selection_changed(move || {
        if let Some(ui) = weak.upgrade() {
            if let Some(app) = ui.window.upgrade() {
                ui.render_inputs(&app);
            }
        }
    });
    app.set_playback_device_hint("iOS-Systemausgabe beim Einschalten. Routenwechsel schaltet stumm; danach erneut einschalten.".into());
    let weak = Rc::downgrade(&ui);
    app.on_choose_ios_output(move |enabled| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let Some(app) = ui.window.upgrade() else {
            return;
        };
        if !ui.idle(&app) {
            return;
        }
        let Some(sources) = &ui.sources else {
            return;
        };
        let result = sources.choose_output(enabled);
        sources.render(&app);
        app.set_source_error(result.err().unwrap_or_default().into());
    });
    app.set_device_query_hint("Passive Routen sind keine Eingangsauswahl. Nach Mikrofonfreigabe „Verfügbare iOS-Eingänge prüfen“ verwenden und einen Eingang vor jedem neuen Raum ausdrücklich auswählen. Quellenwahl startet keine Aufnahme; Ausgabe bleibt zunächst stumm.".into());
    let weak = Rc::downgrade(&ui);
    app.on_authorize_microphone(move |index| {
        if let Some(ui) = weak.upgrade() {
            ui.choose_input(None, index);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_replace_microphone(move |source, device| {
        if let Some(ui) = weak.upgrade() {
            ui.choose_input(Some(source), device);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_remove_source(move |index| {
        if let Some(ui) = weak.upgrade() {
            ui.remove_input(Some(index));
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_revoke_sources(move || {
        if let Some(ui) = weak.upgrade() {
            ui.remove_input(None);
        }
    });
    ui
}
fn bind_inner<P: Backend>(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    backend: P,
    sources: Option<Rc<selection::Choices>>,
) -> Rc<Ui<P>> {
    let ui = Rc::new(Ui {
        backend,
        requests: requests::Owner::default(),
        keepalive: RefCell::default(),
        window: app.as_weak(),
        devices,
        lifecycle,
        sources,
        #[cfg(any(target_os = "ios", test))]
        input_change: slint::Timer::default(),
    });
    app.set_devices_supported(true);
    app.set_microphone_selection_supported(false);
    app.set_camera_selection_supported(false);
    app.set_output_choice_supported(false);
    app.set_microphone_permission_required(true);
    app.set_microphone_permission_request_label("iOS-Mikrofonzugriff erlauben".into());
    app.set_microphone_permission_request_visible(true);
    app.set_microphone_permission_refresh_visible(true);
    app.set_microphone_permission_granted(false);
    app.set_microphone_permission_status("iOS-Mikrofonzugriff noch nicht geprüft. Freigabe und Geräteabfrage starten keine Aufnahme; Mikrofonaufnahme ist hier noch nicht verfügbar.".into());
    app.set_device_query_label("iOS-Audioroute anzeigen".into());
    app.set_active_input_query_supported(true);
    app.set_device_query_hint("Die Abfrage zeigt nur passive Audiorouten und abhängig von der aktuellen iOS-Audiokonfiguration sichtbare Eingänge. Sie aktiviert keine Audio-Session. Quellenaufnahme und Ausgabewahl sind hier noch nicht verfügbar.".into());
    app.set_device_status(
        "Noch keine Routenabfrage. „iOS-Audioroute anzeigen“ liest einmalig Metadaten.".into(),
    );
    let weak = Rc::downgrade(&ui);
    app.on_refresh_microphone_permission(move || {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_request_microphone_permission(move || {
        if let Some(ui) = weak.upgrade() {
            ui.request();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_query_devices(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let Some(app) = ui.window.upgrade() else {
            return;
        };
        if !ui.idle(&app) {
            return;
        }
        ui.refresh();
        if !ui.reset_inputs(&app) {
            return;
        }
        ui.devices.query_inline(&app, || ui.backend.inventory());
    });
    let weak = Rc::downgrade(&ui);
    app.on_query_active_inputs(move || {
        if let Some(ui) = weak.upgrade() {
            ui.active_inputs();
        }
    });
    // No native status, route query or permission request during binding.
    ui
}
impl<P: Backend> Ui<P> {
    fn render_inputs(&self, app: &StudioWindow) {
        if self.sources.is_some() {
            self.devices.selected(app);
        }
    }
    fn reset_inputs(&self, app: &StudioWindow) -> bool {
        let Some(sources) = &self.sources else {
            return true;
        };
        if sources.has_output() {
            app.set_source_error(
                "Vor einer Eingangsprüfung zuerst die reine Empfangsfreigabe zurücknehmen.".into(),
            );
            return false;
        }
        let result = sources.reset();
        self.render_inputs(app);
        app.set_microphone_selection_supported(false);
        if let Err(message) = result {
            self.devices
                .present(app, Inventory::failure(message.clone()));
            app.set_source_error(message.into());
            return false;
        }
        true
    }
    fn choose_input(self: &Rc<Self>, source: Option<i32>, device: i32) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let Some(sources) = &self.sources else {
            return;
        };
        let in_room = self.room_editable(&app);
        if !(self.idle(&app) || in_room) {
            return;
        }
        self.refresh();
        if !self.backend.snapshot().granted() || !app.get_microphone_selection_supported() {
            app.set_source_error(
                "Mikrofonzugriff erlauben und verfügbare iOS-Eingänge erneut prüfen.".into(),
            );
            return;
        }
        #[cfg(any(target_os = "ios", test))]
        if in_room {
            self.stage_room_input(&app, source, Some(device));
            return;
        }
        app.set_devices_busy(true);
        let result = match source {
            Some(source) => sources.replace(source, device),
            None => sources.choose(device),
        };
        let result = if self.requests.status().closed || !self.backend.snapshot().granted() {
            sources.invalidate();
            if !self.requests.status().closed {
                let _ = sources.reset();
            }
            Err("Mikrofonzugriff während der Auswahl entzogen oder Auswahl geschlossen. Erneut prüfen.".into())
        } else {
            result
        };
        app.set_devices_busy(false);
        self.render_inputs(&app);
        app.set_source_error(result.err().unwrap_or_default().into());
        self.refresh();
    }
    fn remove_input(self: &Rc<Self>, index: Option<i32>) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let Some(sources) = &self.sources else {
            return;
        };
        #[cfg(any(target_os = "ios", test))]
        if index.is_some() && self.room_editable(&app) {
            self.stage_room_input(&app, index, None);
            return;
        }
        if !self.idle(&app) {
            return;
        }
        app.set_devices_busy(true);
        let result = match index {
            Some(index) => sources.remove(index),
            None => sources.reset(),
        };
        app.set_devices_busy(false);
        self.render_inputs(&app);
        app.set_source_error(result.err().unwrap_or_default().into());
        self.refresh();
    }
    #[cfg(any(target_os = "ios", test))]
    fn stage_room_input(
        self: &Rc<Self>,
        app: &StudioWindow,
        source: Option<i32>,
        device: Option<i32>,
    ) {
        let sources = self.sources.as_ref().unwrap();
        if let Err(message) = sources.stage_room_input(source, device) {
            app.set_source_error(message.into());
            return;
        }
        app.set_source_error("".into());
        app.set_ios_input_changing(true);
        self.render_inputs(app);
        if self.advance_room_input() {
            let weak = Rc::downgrade(self);
            self.input_change.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(20),
                move || {
                    if let Some(ui) = weak.upgrade() {
                        if !ui.advance_room_input() {
                            ui.input_change.stop();
                        }
                    }
                },
            );
        }
    }
    #[cfg(any(target_os = "ios", test))]
    fn advance_room_input(&self) -> bool {
        let Some(app) = self.window.upgrade() else {
            return false;
        };
        let sources = self.sources.as_ref().unwrap();
        let result = sources.advance_room_change(|| {
            let status = self.requests.status();
            !status.closed
                && !status.pending
                && !status.process_busy
                && self.backend.snapshot().granted()
        });
        if matches!(result, Ok(false)) {
            app.set_ios_input_changing(true);
            return true;
        }
        app.set_ios_input_changing(false);
        app.set_source_error(result.err().unwrap_or_default().into());
        self.render_inputs(&app);
        self.refresh();
        false
    }
    fn active_inputs(&self) {
        let status = self.requests.status();
        if status.pending || status.process_busy {
            return;
        }
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let in_room = self.room_editable(&app);
        if !(self.idle(&app) || in_room) || !app.get_active_input_query_supported() {
            return;
        }
        if !self.backend.snapshot().granted() {
            self.refresh();
            app.set_source_error("Zuerst den iOS-Mikrofonzugriff erlauben.".into());
            return;
        }
        let generation = self.lifecycle.interruption_count();
        #[cfg(any(target_os = "ios", test))]
        if in_room {
            let sources = self.sources.as_ref().unwrap();
            app.set_devices_busy(true);
            let result = sources.room_inputs();
            app.set_devices_busy(false);
            if self.requests.status().closed {
                return;
            }
            if self.lifecycle.is_suspended()
                || self.lifecycle.interruption_count() != generation
                || !self.backend.snapshot().granted()
            {
                sources.invalidate();
            } else {
                match result {
                    Ok(list) => {
                        sources.publish(&list, generation);
                        self.devices.present(&app, list);
                        app.set_source_error("".into());
                    }
                    Err(message) => app.set_source_error(message.into()),
                }
            }
            self.refresh();
            return;
        }
        if !self.reset_inputs(&app) {
            return;
        }
        if self.requests.status().closed
            || self.lifecycle.is_suspended()
            || self.lifecycle.interruption_count() != generation
            || !self.backend.snapshot().granted()
        {
            self.devices.present(
                &app,
                Inventory::failure(
                    "Eingangsprüfung vor Start unterbrochen. Freigabe erneut prüfen.",
                ),
            );
            self.refresh();
            return;
        }
        self.devices.query_inline(&app, || {
            app.set_source_error("".into());
            let list = self.backend.active_inputs(self.lifecycle.clone());
            if self.requests.status().closed || self.lifecycle.is_suspended()
                || self.lifecycle.interruption_count() != generation {
                return Inventory::failure("Eingangsprüfung unterbrochen. Nach Rückkehr ausdrücklich erneut prüfen.");
            }
            if !self.backend.snapshot().granted() {
                return Inventory::failure("Mikrofonzugriff während der Eingangsprüfung nicht mehr erlaubt. Status erneut prüfen.");
            }
            if let Some(sources) = &self.sources { sources.publish(&list, generation); }
            list
        });
        self.refresh();
    }
    fn idle(&self, app: &StudioWindow) -> bool {
        self.available(app) && !app.get_connected() && !app.get_source_choice_locked()
    }
    #[cfg(any(target_os = "ios", test))]
    fn room_editable(&self, app: &StudioWindow) -> bool {
        app.get_source_choice_locked()
            && matches!(app.get_recording_phase(), 0 | 2)
            && self.available(app)
            && self
                .sources
                .as_ref()
                .is_some_and(|sources| sources.room_editable())
    }
    #[cfg(not(any(target_os = "ios", test)))]
    fn room_editable(&self, _app: &StudioWindow) -> bool {
        false
    }
    fn available(&self, app: &StudioWindow) -> bool {
        !self.requests.status().closed
            && !self.lifecycle.is_suspended()
            && !app.get_busy()
            && !app.get_screen_handover_pending()
            && !app.get_devices_busy()
            && !app.get_export_running()
            && !app.get_folder_picker_open()
            && !app.get_document_export_active()
            && !app.get_microphone_permission_pending()
            && !app.get_camera_permission_pending()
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
        app.set_microphone_permission_pending(pending);
        app.set_microphone_permission_granted(!pending && snapshot.granted());
        if let Some(sources) = &self.sources {
            if pending || !snapshot.granted() || sources.stale() {
                sources.invalidate();
                self.render_inputs(&app);
            }
            app.set_microphone_selection_supported(
                !pending && snapshot.granted() && sources.current(),
            );
            #[cfg(any(target_os = "ios", test))]
            app.set_ios_input_changing(sources.room_change_pending());
        }
        app.set_microphone_permission_request_visible(
            snapshot.requestable() && !pending && !status.process_closed,
        );
        let mut message =
            snapshot.message_with_selection(pending, status.failed, self.sources.is_some());
        if status.process_closed {
            message.push_str(" Weitere Systemfragen sind in diesem App-Prozess nicht verfügbar.");
        }
        app.set_microphone_permission_status(message.into());
    }
    fn request(&self) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !self.idle(&app) {
            return;
        }
        let snapshot = self.backend.snapshot();
        let Some(callback) = self.requests.begin(snapshot) else {
            self.refresh();
            return;
        };
        self.refresh();
        if !callback.current() {
            callback.not_started();
            return;
        }
        let (reply, window) = (callback.clone(), self.window.clone());
        fn send_sync<T: Send + Sync>() {}
        send_sync::<requests::Callback>();
        send_sync::<slint::Weak<StudioWindow>>();
        let result = self.backend.request(move |_granted| {
            // The BOOL is not an authorization capability. Only schedule a
            // fresh OS status read on the UI thread, once for this exact ticket.
            reply.notify(|update| {
                window
                    .upgrade_in_event_loop(move |app| {
                        update.apply(|| app.invoke_refresh_microphone_permission());
                    })
                    .map_err(|_| ())
            });
        });
        match result {
            Ok(handle) => {
                if callback.current() {
                    let previous = self.keepalive.borrow_mut().replace(handle);
                    drop(previous);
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
    pub(crate) fn shutdown(&self) {
        #[cfg(any(target_os = "ios", test))]
        self.input_change.stop();
        self.requests.shutdown();
        if let Some(sources) = &self.sources {
            sources.shutdown();
        }
        if self.sources.is_some() {
            if let Some(app) = self.window.upgrade() {
                app.set_microphone_selection_supported(false);
                app.set_ios_input_changing(false);
            }
        }
        let handle = self.keepalive.borrow_mut().take();
        drop(handle);
    }
}
impl<P: Backend> Drop for Ui<P> {
    fn drop(&mut self) {
        self.requests.shutdown();
        if let Some(sources) = &self.sources {
            sources.shutdown();
        }
        self.keepalive.get_mut().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn application_permission_uses_signed_fourcc_values_and_fails_closed() {
        assert_eq!(Permission::from_raw(0x756e6474), Permission::Undetermined);
        assert_eq!(Permission::from_raw(0x64656e79), Permission::Denied);
        assert_eq!(Permission::from_raw(0x67726e74), Permission::Granted);
        for value in [-1, 0, 1, 2, 3, isize::MAX] {
            assert_eq!(Permission::from_raw(value), Permission::Unknown);
        }
    }
    #[test]
    fn bundle_purpose_and_permission_are_all_required_for_request_or_granted_display() {
        for bundle in [false, true] {
            for purpose in [false, true] {
                for permission in [
                    Permission::Unknown,
                    Permission::Denied,
                    Permission::Granted,
                    Permission::Undetermined,
                ] {
                    let s = Snapshot {
                        bundle,
                        purpose,
                        permission,
                    };
                    assert_eq!(
                        s.requestable(),
                        bundle && purpose && permission == Permission::Undetermined
                    );
                    assert_eq!(
                        s.granted(),
                        bundle && purpose && permission == Permission::Granted
                    );
                    assert!(s.message(false, false).contains("keine Aufnahme"));
                }
            }
        }
    }
    #[test]
    fn missing_empty_nul_or_oversized_purpose_is_rejected() {
        assert!(valid_purpose(Some(
            "Mikrofon für ausdrückliche Aufnahme ÄΩ"
        )));
        for value in [None, Some(""), Some(" \t "), Some("bad\0purpose")] {
            assert!(!valid_purpose(value));
        }
        assert!(!valid_purpose(Some(&"😀".repeat(2049))));
    }
    #[test]
    fn permission_policy_requires_the_actual_executable_in_the_expected_ios_bundle() {
        let bundle = "/private/synthetic/LocalTake.app";
        let executable = "/private/synthetic/LocalTake.app/LocalTake";
        assert!(valid_bundle(
            Some("org.localtake.studio.dev"),
            bundle,
            executable,
            executable
        ));
        assert!(!valid_bundle(
            Some("dev.localtake.native"),
            bundle,
            executable,
            executable
        ));
        assert!(!valid_bundle(
            Some("org.localtake.studio.dev"),
            bundle,
            executable,
            "/other/LocalTake"
        ));
        assert!(!valid_bundle(
            Some("org.localtake.studio.dev"),
            bundle,
            "/private/synthetic/LocalTake.app/child/LocalTake",
            "/private/synthetic/LocalTake.app/child/LocalTake"
        ));
        assert!(!valid_bundle(
            Some("org.localtake.studio.dev"),
            "/private/../LocalTake.app",
            "/private/../LocalTake.app/LocalTake",
            "/private/../LocalTake.app/LocalTake"
        ));
    }
}
