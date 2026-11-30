//! UI-thread-only platform adapter. A synchronous native modal retains its
//! owner until return; room/filesystem workers keep their independent threads.
use std::{cell::Cell, path::PathBuf};

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[path = "folder_picker/mac_contract.rs"]
mod mac_contract;
#[cfg(target_os = "macos")]
#[path = "folder_picker/macos.rs"]
mod macos;

#[derive(Default)]
pub(crate) struct FolderPicker {
    closing: Cell<bool>,
    open: Cell<bool>,
    #[cfg(windows)]
    dialog: std::cell::RefCell<Option<windows::Win32::UI::Shell::IFileOpenDialog>>,
    #[cfg(target_os = "macos")]
    mac_dialog: std::cell::RefCell<Option<objc2::rc::Retained<objc2_app_kit::NSOpenPanel>>>,
}

impl FolderPicker {
    pub(crate) fn supported(&self) -> bool {
        cfg!(any(windows, target_os = "macos"))
    }
    pub(crate) fn closing(&self) -> bool {
        self.closing.get()
    }
    /// Called on the owning UI thread before hiding the owner window.
    /// A result arriving during application shutdown must not change storage.
    pub(crate) fn shutdown(&self) {
        self.closing.set(true);
        #[cfg(target_os = "macos")]
        macos::cancel(self);
        #[cfg(windows)]
        {
            let dialog = self.dialog.borrow().clone();
            if let Some(dialog) = dialog {
                // Close is allowed from a callback in Show's modal loop.
                let _ = unsafe { dialog.Close(platform::cancelled()) };
            }
        }
    }
    pub(crate) fn select(
        &self,
        window: &slint::Window,
        current: &str,
        title: &str,
    ) -> Result<Option<PathBuf>, String> {
        self.select_with(|| {
            #[cfg(windows)]
            {
                platform::select(self, window, current, title)
            }
            #[cfg(target_os = "macos")]
            {
                macos::select(self, window, current, title)
            }
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                let _ = (window, current, title);
                Err(
                    "Die native Ordnerauswahl ist auf dieser Plattform noch nicht verfügbar."
                        .into(),
                )
            }
        })
    }
    // The same guard covers both native dialogs, including all nested modal
    // callbacks. Never accept a result/error produced during shutdown.
    fn select_with(
        &self,
        native: impl FnOnce() -> Result<Option<PathBuf>, String>,
    ) -> Result<Option<PathBuf>, String> {
        if self.closing() {
            return Ok(None);
        }
        if self.open.replace(true) {
            return Err("Eine Ordnerauswahl ist bereits geöffnet.".into());
        }
        struct Open<'a>(&'a Cell<bool>);
        impl Drop for Open<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _open = Open(&self.open);
        let result = native();
        if self.closing() { Ok(None) } else { result }
    }
}

#[cfg(test)]
#[path = "folder_picker/tests.rs"]
mod tests;

#[cfg(windows)]
mod platform {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{ERROR_CANCELLED, HWND},
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            UI::Shell::{
                FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
                FOS_NOTESTFILECREATE, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
                IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
            },
        },
        core::{HRESULT, HSTRING, PWSTR, w},
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // Balanced even when CoInitializeEx returned S_FALSE.
            unsafe { CoUninitialize() };
        }
    }
    struct ShellText(PWSTR);
    impl Drop for ShellText {
        fn drop(&mut self) {
            unsafe { CoTaskMemFree(Some(self.0.0.cast())) };
        }
    }
    pub(super) fn cancelled() -> HRESULT {
        HRESULT::from_win32(ERROR_CANCELLED.0)
    }
    fn native_error(error: windows::core::Error) -> String {
        format!(
            "Die Windows-Ordnerauswahl ist fehlgeschlagen (0x{:08X}). Die bisherige Ablage bleibt erhalten.",
            error.code().0 as u32
        )
    }

    pub(super) fn select(
        picker: &FolderPicker,
        window: &slint::Window,
        current: &str,
        title: &str,
    ) -> Result<Option<PathBuf>, String> {
        // Keep the persistent Slint handle alive until the modal has returned.
        let owner = window.window_handle();
        let raw = owner
            .window_handle()
            .map_err(|_| "Das Anwendungsfenster ist noch nicht bereit.".to_string())?;
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return Err("Kein Windows-Anwendungsfenster für die Ordnerauswahl.".into());
        };
        let owner = HWND(raw.hwnd.get() as *mut _);
        // All COM interfaces stay on this UI thread. A different existing
        // apartment is an error, never silently changed or uninitialized.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(native_error)?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }
                .map_err(native_error)?;
        unsafe {
            dialog
                .SetOptions(
                    dialog.GetOptions().map_err(native_error)?
                        | FOS_PICKFOLDERS
                        | FOS_FORCEFILESYSTEM
                        | FOS_PATHMUSTEXIST
                        | FOS_FILEMUSTEXIST
                        | FOS_NOCHANGEDIR
                        | FOS_DONTADDTORECENT
                        | FOS_NOTESTFILECREATE,
                )
                .map_err(native_error)?;
            dialog
                .SetTitle(&HSTRING::from(title))
                .map_err(native_error)?;
            dialog
                .SetOkButtonLabel(w!("Ordner verwenden"))
                .map_err(native_error)?;
            if !current.is_empty()
                && !current.contains('\0')
                && current.encode_utf16().count() < 32768
            {
                // A missing saved path is only a failed initial location. It
                // must not be created, activated or replace the saved choice.
                if let Ok(folder) =
                    SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(current), None)
                {
                    let _ = dialog.SetFolder(&folder);
                }
            }
        }
        picker.dialog.replace(Some(dialog.clone()));
        let result = unsafe { dialog.Show(Some(owner)) };
        picker.dialog.take();
        if picker.closing() {
            return Ok(None);
        }
        match result {
            Err(error) if error.code() == cancelled() => return Ok(None),
            Err(error) => return Err(native_error(error)),
            Ok(()) => {}
        }
        let text = ShellText(
            unsafe {
                dialog
                    .GetResult()
                    .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
            }
            .map_err(native_error)?,
        );
        let path = unsafe { text.0.to_string() }
            .map_err(|_| "Der gewählte Ordnerpfad kann nicht gespeichert werden.".to_string())?;
        if path.is_empty() || !PathBuf::from(&path).is_absolute() {
            return Err("Bitte einen vorhandenen lokalen Ordner auswählen.".into());
        }
        Ok(Some(PathBuf::from(path)))
    }
}
