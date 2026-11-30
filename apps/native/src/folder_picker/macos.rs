//! App-modal directory selection for the current direct desktop client.
//! No persisted sandbox permission is inferred from a returned path.
use super::{FolderPicker, mac_contract};
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{NSOpenPanel, NSView};
use objc2_foundation::{NSString, NSURL};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{path::PathBuf, ptr::NonNull};

pub(super) fn cancel(picker: &FolderPicker) {
    // FolderPicker owns a main-thread-only NSOpenPanel, is !Send/!Sync and is
    // used by the Slint UI owner. Drop the RefCell borrow before re-entering OS.
    let dialog = picker.mac_dialog.borrow().clone();
    if let Some(dialog) = dialog {
        unsafe {
            dialog.cancel(None);
        }
    }
}

pub(super) fn select(
    picker: &FolderPicker,
    window: &slint::Window,
    current: &str,
    title: &str,
) -> Result<Option<PathBuf>, String> {
    let main = MainThreadMarker::new()
        .ok_or("Die macOS-Ordnerauswahl benötigt den AppKit-Hauptthread.")?;
    mac_contract::allow_path_storage(crate::macos_security::entitlement(
        "com.apple.security.app-sandbox",
    ))?;
    if !mac_contract::text_allowed(title) {
        return Err("Der Titel der Ordnerauswahl ist ungültig.".into());
    }
    autoreleasepool(|_| select_on_main(picker, window, current, title, main))
}

fn select_on_main(
    picker: &FolderPicker,
    window: &slint::Window,
    current: &str,
    title: &str,
    main: MainThreadMarker,
) -> Result<Option<PathBuf>, String> {
    // App-modal, not a sheet: retain Slint's persistent handle and its actual
    // NSWindow throughout the nested modal loop and all result validation.
    let owner = window.window_handle();
    let handle = owner
        .window_handle()
        .map_err(|_| "Das Anwendungsfenster ist noch nicht bereit.")?;
    let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
        return Err("Kein AppKit-Anwendungsfenster für die Ordnerauswahl.".into());
    };
    let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
    let _native_window = view
        .window()
        .ok_or("Das AppKit-Anwendungsfenster ist nicht mehr verfügbar.")?;
    let panel = NSOpenPanel::openPanel(main);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(false);
    panel.setCanCreateDirectories(false);
    panel.setTreatsFilePackagesAsDirectories(false);
    panel.setTitle(Some(&NSString::from_str(title)));
    panel.setPrompt(Some(&NSString::from_str("Ordner verwenden")));
    if mac_contract::initial_path(current) {
        let path = PathBuf::from(current);
        // Only an existing initial location; never create it or replace the
        // saved root when the old location is unavailable.
        if path.is_dir() {
            let initial = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(current), true);
            panel.setDirectoryURL(Some(&initial));
        }
    }
    picker.mac_dialog.replace(Some(panel.clone()));
    struct Active<'a>(&'a FolderPicker);
    impl Drop for Active<'_> {
        fn drop(&mut self) {
            self.0.mac_dialog.take();
        }
    }
    let _active = Active(picker);
    let response = panel.runModal();
    if picker.closing() || !mac_contract::accepted(response)? {
        return Ok(None);
    }
    let urls = panel.URLs();
    if urls.count() != 1 {
        return Err("Bitte genau einen vorhandenen Dateisystemordner auswählen.".into());
    }
    let url = urls
        .firstObject()
        .ok_or("Die Ordnerauswahl lieferte keinen Dateisystempfad.")?;
    if !url.isFileURL() {
        return Err(
            "Bitte einen Dateisystemordner auswählen. Die bisherige Ablage bleibt erhalten.".into(),
        );
    }
    let mut bytes = vec![0u8; mac_contract::PATH_BYTES];
    let converted = unsafe {
        url.getFileSystemRepresentation_maxLength(
            NonNull::new(bytes.as_mut_ptr().cast()).expect("nonempty path buffer"),
            bytes.len(),
        )
    };
    let path = mac_contract::selected_path(urls.count(), url.isFileURL(), converted, &bytes)?;
    let path = PathBuf::from(path);
    if !path.is_absolute() || !path.is_dir() {
        return Err(
            "Der gewählte Ordner ist nicht mehr verfügbar. Die bisherige Ablage bleibt erhalten."
                .into(),
        );
    }
    if picker.closing() {
        return Ok(None);
    }
    Ok(Some(path))
}
