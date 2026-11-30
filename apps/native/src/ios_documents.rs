//! Explicit copy of one completed private export file through UIKit.
//! The common UI/source ownership is also exercised on Windows. No polling.
use super::{StudioWindow, folder_picker::FolderPicker};
use localtake_native_core::Lifecycle;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    fs::File,
    path::{Path, PathBuf},
    rc::Rc,
};
mod source;
#[cfg(target_os = "ios")]
mod uikit;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Copied,
    Cancelled,
    Failed,
}
pub(crate) type Completion = Rc<dyn Fn(Outcome)>;
pub(crate) trait Presenter {
    fn present(&self, window: &slint::Window, path: &Path, done: Completion) -> Result<(), ()>;
    fn cancel(&self);
}
struct Active {
    token: u64,
    generation: u64,
    cancelled: bool,
    _file: File,
}
pub(crate) struct Ui {
    window: slint::Weak<StudioWindow>,
    owner: Rc<FolderPicker>,
    lifecycle: Lifecycle,
    presenter: Rc<dyn Presenter>,
    files: RefCell<Vec<source::Candidate>>,
    output: RefCell<PathBuf>,
    root: RefCell<PathBuf>,
    next: Cell<u64>,
    active: RefCell<Option<Active>>,
    closing: Cell<bool>,
    close_ready: RefCell<Option<Rc<dyn Fn()>>>,
}

#[cfg(target_os = "ios")]
pub(crate) fn bind(app: &StudioWindow, owner: Rc<FolderPicker>, lifecycle: Lifecycle) -> Rc<Ui> {
    bind_with(app, owner, lifecycle, uikit::picker())
}

pub(crate) fn bind_with(
    app: &StudioWindow,
    owner: Rc<FolderPicker>,
    lifecycle: Lifecycle,
    presenter: Rc<dyn Presenter>,
) -> Rc<Ui> {
    let ui = Rc::new(Ui {
        window: app.as_weak(),
        owner,
        lifecycle,
        presenter,
        files: RefCell::default(),
        output: RefCell::default(),
        root: RefCell::default(),
        next: Cell::new(0),
        active: RefCell::default(),
        closing: Cell::new(false),
        close_ready: RefCell::default(),
    });
    app.set_ios_document_copy_supported(true);
    let weak = Rc::downgrade(&ui);
    app.on_refresh_export_documents(move || {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_save_export_document(move || {
        if let Some(ui) = weak.upgrade() {
            ui.save();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_cancel_export_document(move || {
        if let Some(ui) = weak.upgrade() {
            ui.cancel();
        }
    });
    ui
}

impl Ui {
    fn idle(&self, app: &StudioWindow) -> bool {
        !self.closing.get()
            && !self.owner.closing()
            && !self.lifecycle.is_suspended()
            && !app.get_connected()
            && !app.get_busy()
            && !app.get_export_running()
            && !app.get_folder_picker_open()
            && !app.get_document_export_active()
            && self.active.borrow().is_none()
    }
    fn refresh(&self) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !self.idle(&app) {
            return;
        }
        let root = PathBuf::from(app.get_private_export_directory().as_str());
        let output = PathBuf::from(app.get_export_output_directory().as_str());
        self.files.borrow_mut().clear();
        app.set_document_file_index(0);
        app.set_document_file_labels(ModelRc::new(VecModel::from(vec![
            "Exportdatei auswählen …".into(),
        ])));
        match source::catalog(&root, &output) {
            Ok(files) => {
                let labels = std::iter::once("Exportdatei auswählen …".into()).chain(files.iter().map(|f| f.label.as_str().into())).collect::<Vec<_>>();
                *self.root.borrow_mut() = root; *self.output.borrow_mut() = output;
                *self.files.borrow_mut() = files;
                app.set_document_file_labels(ModelRc::new(VecModel::from(labels)));
                app.set_document_export_status("Eine fertige Datei auswählen. Die Dokument-App erstellt eine Kopie.".into());
            }
            Err(()) => app.set_document_export_status("Zuerst einen fertigen Export im gewählten App-Exportordner erstellen. Dateien bleiben erhalten.".into()),
        }
    }
    fn save(self: &Rc<Self>) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if !self.idle(&app) {
            return;
        }
        if self.output.borrow().as_path() != Path::new(app.get_export_output_directory().as_str())
            || self.root.borrow().as_path()
                != Path::new(app.get_private_export_directory().as_str())
        {
            app.set_document_export_status(
                "Die Exportauswahl hat sich geändert. Fertige Dateien erneut anzeigen.".into(),
            );
            return;
        }
        let selected = app
            .get_document_file_index()
            .checked_sub(1)
            .and_then(|v| usize::try_from(v).ok())
            .and_then(|v| self.files.borrow().get(v).cloned());
        let Some(selected) = selected else {
            app.set_document_export_status("Eine Exportdatei auswählen.".into());
            return;
        };
        let Ok(file) = selected.open(&self.root.borrow(), &self.output.borrow()) else {
            app.set_document_export_status(
                "Die Exportdatei ist nicht mehr unverändert verfügbar. Dateien erneut anzeigen."
                    .into(),
            );
            return;
        };
        let Some(token) = self.next.get().checked_add(1) else {
            app.set_document_export_status(
                "Dokumentauswahl erst nach App-Neustart wieder verfügbar.".into(),
            );
            return;
        };
        self.next.set(token);
        *self.active.borrow_mut() = Some(Active {
            token,
            generation: self.lifecycle.interruption_count(),
            cancelled: false,
            _file: file,
        });
        app.set_document_export_active(true);
        app.set_document_export_status(
            "Speicherziel in der Dokument-App wählen. Die App-Datei bleibt erhalten.".into(),
        );
        let weak = Rc::downgrade(self);
        let done: Completion = Rc::new(move |outcome| {
            if let Some(ui) = weak.upgrade() {
                ui.finish(token, outcome);
            }
        });
        if self
            .presenter
            .present(app.window(), &selected.path, done)
            .is_err()
        {
            self.finish(token, Outcome::Failed);
        }
    }
    fn finish(&self, token: u64, outcome: Outcome) {
        let active = {
            let mut active = self.active.borrow_mut();
            if active.as_ref().is_none_or(|a| a.token != token) {
                return;
            }
            active.take().unwrap()
        };
        let Some(app) = self.window.upgrade() else {
            self.notify_closed();
            return;
        };
        app.set_document_export_active(false);
        let interrupted = self.lifecycle.is_suspended()
            || active.generation != self.lifecycle.interruption_count();
        let message = if active.cancelled || interrupted || self.closing.get() {
            "Dokumentvorgang beendet. Nach Abbruch oder Unterbrechung das gewählte Ziel prüfen; eine bereits erstellte Kopie bleibt dort erhalten."
        } else {
            match outcome {
                Outcome::Copied => {
                    "Die Dokument-App meldet die Kopie als gespeichert. Die App-Datei bleibt erhalten; der Zielinhalt wurde hier nicht erneut geprüft."
                }
                Outcome::Cancelled => "Dokumentauswahl abgebrochen. Die App-Datei bleibt erhalten.",
                Outcome::Failed => {
                    "Dokumentauswahl nicht verfügbar. Die App-Datei bleibt erhalten."
                }
            }
        };
        app.set_document_export_status(message.into());
        self.notify_closed();
    }
    fn cancel(&self) {
        let cancel = {
            let mut active = self.active.borrow_mut();
            if let Some(a) = active.as_mut() {
                if a.cancelled {
                    false
                } else {
                    a.cancelled = true;
                    true
                }
            } else {
                false
            }
        };
        if cancel {
            if let Some(app) = self.window.upgrade() {
                app.set_document_export_status(
                    "Abbruch wird abgewartet. Das gewählte Ziel anschließend prüfen.".into(),
                );
            }
            // Retain the file and active gate until the actual picker retires.
            self.presenter.cancel();
        }
    }
    /// Close requests retain the event loop while UIKit retires the picker.
    pub(crate) fn request_close(&self) -> bool {
        self.closing.set(true);
        let active = self.active.borrow().is_some();
        if active {
            self.cancel();
        }
        active
    }
    /// The application close owner must also await its actual session join.
    /// The default standalone probe behavior remains quit-after-picker-close.
    pub(crate) fn coordinate_close(&self, ready: Rc<dyn Fn()>) {
        assert!(!self.closing.get() && self.close_ready.borrow().is_none());
        *self.close_ready.borrow_mut() = Some(ready);
    }
    pub(crate) fn closed(&self) -> bool {
        self.closing.get() && self.active.borrow().is_none()
    }
    fn notify_closed(&self) {
        if !self.closed() {
            return;
        }
        let ready = self.close_ready.borrow().clone();
        if let Some(ready) = ready {
            ready();
        } else {
            let _ = slint::quit_event_loop();
        }
    }
}
