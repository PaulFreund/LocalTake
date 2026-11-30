//! UI bridge for private native folders and a separate SAF ZIP publication.
//! Never turn a content URI into a filesystem/archive path.
use super::{Command, StudioWindow, android_platform, submit};
use jni::objects::{JObjectArray, JString, JValue};
use slint::{ComponentHandle, android::AndroidApp};
use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};
use tokio::sync::mpsc;

pub(crate) struct Ui {
    activity: AndroidApp,
    timer: slint::Timer,
    polling: Cell<bool>,
}
impl Drop for Ui {
    fn drop(&mut self) {
        self.timer.stop();
        let _ = android_platform::call_on(&self.activity, |env, app| {
            env.call_method(app, "localTakeCloseDocument", "()V", &[])
                .map(|_| ())
        });
    }
}
impl Ui {
    fn action(&self, name: &str) -> bool {
        android_platform::call_on(&self.activity, |env, app| {
            env.call_method(app, name, "()Z", &[])?.z()
        })
        .unwrap_or(false)
    }
    fn directory(&self, kind: i32) -> Option<PathBuf> {
        let path = android_platform::call_on(&self.activity, |env, app| {
            let value = JString::from(
                env.call_method(
                    app,
                    "localTakePrivateDirectory",
                    "(I)Ljava/lang/String;",
                    &[JValue::Int(kind)],
                )?
                .l()?,
            );
            env.get_string(&value).map(String::from)
        })?;
        let path = PathBuf::from(path);
        path.is_absolute().then_some(path)
    }
    fn refresh(self: &Rc<Self>, app: &StudioWindow) {
        let values = android_platform::call_on(&self.activity, |env, owner| {
            let array = JObjectArray::from(
                env.call_method(
                    owner,
                    "localTakeDocumentState",
                    "()[Ljava/lang/String;",
                    &[],
                )?
                .l()?,
            );
            let mut values = Vec::new();
            for i in 0..env.get_array_length(&array)?.min(6) {
                let value = JString::from(env.get_object_array_element(&array, i)?);
                values.push(String::from(env.get_string(&value)?));
            }
            Ok(values)
        });
        let active = values.as_ref().is_some_and(|v| v.len() == 6 && v[0] == "1");
        app.set_document_export_active(active);
        if let Some(v) = values.filter(|v| v.len() == 6 && v.iter().all(|s| s.len() < 4096)) {
            app.set_document_export_has_source(v[1] == "1");
            app.set_document_export_has_document(v[2] == "1");
            app.set_document_export_status(v[3].as_str().into());
            app.set_document_export_progress(v[4].as_str().into());
        }
        if active && !self.polling.replace(true) {
            let (weak, window) = (Rc::downgrade(self), app.as_weak());
            self.timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(250),
                move || {
                    if let (Some(ui), Some(app)) = (weak.upgrade(), window.upgrade()) {
                        ui.refresh(&app);
                    }
                },
            );
        } else if !active {
            self.polling.set(false);
            self.timer.stop();
        }
    }
}
pub(crate) fn bind(app: &StudioWindow, sender: mpsc::Sender<Command>) -> Option<Rc<Ui>> {
    let ui = Rc::new(Ui {
        activity: android_platform::activity()?,
        timer: slint::Timer::default(),
        polling: Cell::new(false),
    });
    app.set_document_export_supported(true);
    ui.refresh(app);
    let (weak, window, tx) = (Rc::downgrade(&ui), app.as_weak(), sender);
    app.on_use_private_archive(move || {
        let (Some(ui), Some(app)) = (weak.upgrade(), window.upgrade()) else {
            return;
        };
        if app.get_connected() || app.get_busy() || app.get_document_export_active() {
            return;
        }
        if let Some(directory) = ui.directory(0) {
            submit(
                &window,
                &tx,
                Command::Archive {
                    directory: Some(directory),
                },
                true,
            );
        } else {
            app.set_error("Interne Originalablage nicht verfügbar.".into());
        }
    });
    let (weak, window) = (Rc::downgrade(&ui), app.as_weak());
    app.on_use_private_export(move || {
        let (Some(ui), Some(app)) = (weak.upgrade(), window.upgrade()) else {
            return;
        };
        if app.get_connected()
            || app.get_busy()
            || app.get_export_running()
            || app.get_document_export_active()
        {
            return;
        }
        if let Some(path) = ui.directory(1) {
            app.set_export_destination(path.to_string_lossy().as_ref().into());
        }
    });
    let (weak, window) = (Rc::downgrade(&ui), app.as_weak());
    app.on_save_export_document(move || {
        let (Some(ui), Some(app)) = (weak.upgrade(), window.upgrade()) else {
            return;
        };
        if app.get_connected()
            || app.get_busy()
            || app.get_export_running()
            || app.get_document_export_active()
        {
            return;
        }
        let selected = app.get_export_output_directory();
        let ok = android_platform::call_on(&ui.activity, |env, owner| {
            let source = env.new_string(selected.as_str())?;
            env.call_method(
                owner,
                "localTakeSaveDocument",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(source.as_ref())],
            )?
            .z()
        })
        .unwrap_or(false);
        if !ok {
            app.set_error("Dokumentexport momentan nicht verfügbar.".into());
        }
        ui.refresh(&app);
    });
    for (method, kind) in [
        ("localTakeResumeDocument", 0),
        ("localTakeForgetDocument", 1),
        ("localTakeCancelDocument", 2),
    ] {
        let (weak, window) = (Rc::downgrade(&ui), app.as_weak());
        let callback = move || {
            let (Some(ui), Some(app)) = (weak.upgrade(), window.upgrade()) else {
                return;
            };
            if kind == 2 {
                let _ = android_platform::call_on(&ui.activity, |env, owner| {
                    env.call_method(owner, method, "()V", &[]).map(|_| ())
                });
            } else if !app.get_connected() && !app.get_busy() && !app.get_document_export_active() {
                ui.action(method);
            }
            ui.refresh(&app);
        };
        match kind {
            0 => app.on_resume_export_document(callback),
            1 => app.on_forget_export_document(callback),
            _ => app.on_cancel_export_document(callback),
        }
    }
    Some(ui)
}
