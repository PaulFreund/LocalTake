//! The ordinary camera buttons require the exact current metadata catalog.
use super::super::{
    StudioWindow,
    device_ui::DeviceUi,
    source_choices::Selection,
};
use super::*;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

thread_local! { static UI: RefCell<Weak<Ui>> = const { RefCell::new(Weak::new()) }; }

pub(crate) struct Ui {
    app: slint::Weak<StudioWindow>,
    devices: Rc<DeviceUi>,
    selection: Selection,
    lifecycle: Lifecycle,
    alive: Arc<AtomicBool>,
    granted: Rc<dyn Fn() -> bool>,
    builder: Builder,
    capable: bool,
}
impl Ui {
    fn invalidate(&self) {
        self.selection.lock().unwrap().revoke_android_cameras();
        if let Some(app) = self.app.upgrade() {
            self.devices.selected(&app);
        }
    }
    pub(crate) fn shutdown(&self) {
        self.alive.store(false, Ordering::Release);
        self.invalidate();
    }
    fn choose(&self, app: &StudioWindow, source: Option<i32>, device: i32) {
        if !self.alive.load(Ordering::Acquire)
            || app.get_busy()
            || (app.get_source_choice_locked() && !self.devices.room_devices(app))
            || app.get_devices_busy()
            || app.get_screen_handover_pending()
            || app.get_camera_permission_pending()
            || app.get_microphone_permission_pending()
        {
            return;
        }
        let result = (|| -> Result<(), String> {
            if !self.capable {
                return Err("Kamera erfordert Android 13 oder neuer.".into());
            }
            if !(self.granted)() {
                self.selection.lock().unwrap().revoke_android_cameras();
                return Err("Zuerst den aktuellen Android-Kamerazugriff erlauben.".into());
            }
            let device = usize::try_from(device).map_err(|_| "Eine aktuelle Kamera auswählen.")?;
            let (id, label, catalog) = self
                .devices
                .android_camera(device)
                .ok_or("Kameraliste erneut anzeigen und eine aktuelle Kamera auswählen.")?;
            let camera = Camera::new(
                id,
                self.lifecycle.clone(),
                catalog,
                self.alive.clone(),
                self.builder.clone(),
            )
            .map_err(|e| e.to_string())?;
            let index = source
                .map(usize::try_from)
                .transpose()
                .map_err(|_| "Ungültige Aufnahmequelle.")?;
            self.selection
                .lock()
                .unwrap()
                .set_android_camera(index, camera, label)
        })();
        app.set_source_error(result.err().unwrap_or_default().into());
        self.devices.selected(app);
    }
    /// After a resume, choose a revoked lobby camera again exactly like the
    /// user's own tap would (current inventory, permission and lifecycle
    /// checks). Nothing happens in a room or when the device is gone.
    fn restore(&self, app: &StudioWindow) {
        // Only in the foreground with the window present and the grant still
        // current; otherwise the choice stays revoked and visibly re-choosable.
        if !self.capable || self.lifecycle.is_suspended() || !(self.granted)() {
            return;
        }
        let Some((row, id)) = self.selection.lock().unwrap().revoked_android_camera() else {
            return;
        };
        let device = (0..)
            .map_while(|i| self.devices.android_camera(i))
            .position(|(listed, _, _)| listed == id);
        if let (Some(device), Ok(row)) = (device, i32::try_from(row)) {
            self.choose(app, Some(row), device as i32);
        }
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        self.shutdown();
        UI.with_borrow_mut(|slot| {
            if std::ptr::eq(slot.as_ptr(), self) {
                *slot = Weak::new();
            }
        });
    }
}

pub(crate) fn lifecycle(event: super::super::android_lifecycle::Event) {
    use super::super::android_lifecycle::Event;
    if matches!(
        event,
        Event::Pause | Event::PickerPause | Event::Stop | Event::TerminateWindow | Event::Destroy
    ) {
        UI.with_borrow(|slot| {
            if let Some(owner) = slot.upgrade() {
                owner.invalidate();
            }
        });
    } else if matches!(event, Event::Resume | Event::InitWindow) {
        UI.with_borrow(|slot| {
            if let Some(owner) = slot.upgrade() {
                if let Some(app) = owner.app.upgrade() {
                    owner.restore(&app);
                }
            }
        });
    }
}
pub(crate) fn permission_changed(granted: bool) {
    if !granted {
        UI.with_borrow(|slot| {
            if let Some(owner) = slot.upgrade() {
                owner.invalidate();
            }
        });
    }
}

pub(crate) fn bind_with(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    selection: Selection,
    capable: bool,
    granted: Rc<dyn Fn() -> bool>,
    builder: Builder,
) -> Rc<Ui> {
    let owner = Rc::new(Ui {
        app: app.as_weak(),
        devices,
        selection,
        lifecycle,
        capable,
        granted,
        builder,
        alive: Arc::new(AtomicBool::new(true)),
    });
    UI.with_borrow_mut(|slot| *slot = Rc::downgrade(&owner));
    app.set_camera_selection_supported(capable);
    let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
    app.on_authorize_camera(move |device| {
        if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
            owner.choose(&app, None, device);
        }
    });
    let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
    app.on_replace_camera(move |source, device| {
        if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
            owner.choose(&app, Some(source), device);
        }
    });
    owner
}

#[cfg(target_os = "android")]
pub(crate) fn bind(
    app: &StudioWindow,
    devices: Rc<DeviceUi>,
    lifecycle: Lifecycle,
    selection: Selection,
) -> Option<Rc<Ui>> {
    let activity = super::super::android_platform::activity()?;
    let capable = super::super::android_platform::api_level().is_some_and(|level| level >= 33);
    let builder = super::native::builder(activity.clone());
    let granted = Rc::new(move || {
        super::super::android_platform::activity().as_ref() == Some(&activity)
            && super::super::android_platform::camera_granted_on(&activity)
    });
    Some(bind_with(
        app, devices, lifecycle, selection, capable, granted, builder,
    ))
}
