//! App-owned folders below the OS-resolved Documents directory. No picker,
//! external file access, media work or automatic archive selection.
use super::{Command, StudioWindow, folder_picker::FolderPicker, submit};
use localtake_native_core::Error;
use slint::ComponentHandle;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    rc::Rc,
};
use tokio::sync::mpsc;

#[derive(Clone)]
pub(crate) struct Folders {
    documents: PathBuf,
}

fn ordinary(path: &Path) -> Result<(), Error> {
    let metadata = fs::symlink_metadata(path).map_err(|_| Error::Storage)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(Error::Storage);
        }
    }
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(Error::Storage);
    }
    Ok(())
}

impl Folders {
    pub(crate) fn new(documents: &Path) -> Result<Self, Error> {
        let text = documents.to_str().ok_or(Error::Storage)?;
        if !documents.is_absolute()
            || text.len() > 4096
            || text.contains('\0')
            || documents
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err(Error::Storage);
        }
        // The OS container is resolved afresh. Only its existing canonical
        // Documents anchor is trusted; no HOME/temp/cache fallback.
        ordinary(documents)?;
        Ok(Self {
            documents: fs::canonicalize(documents).map_err(|_| Error::Storage)?,
        })
    }
    pub(crate) fn originals(&self) -> PathBuf {
        self.documents.join("LocalTake/originals")
    }
    fn create(&self, originals: bool) -> Result<PathBuf, Error> {
        ordinary(&self.documents)?;
        let mut path = self.documents.clone();
        for name in ["LocalTake", if originals { "originals" } else { "exports" }] {
            path.push(name);
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(Error::Storage),
            }
            ordinary(&path)?;
            if fs::canonicalize(&path).map_err(|_| Error::Storage)? != path {
                return Err(Error::Storage);
            }
        }
        Ok(path)
    }
}

pub(crate) fn bind(
    app: &StudioWindow,
    sender: mpsc::Sender<Command>,
    folders: Folders,
    owner: Rc<FolderPicker>,
) {
    app.set_private_storage_only(true);
    let (weak, tx, archive_folders, archive_owner) =
        (app.as_weak(), sender, folders.clone(), owner.clone());
    app.on_use_private_archive(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if archive_owner.closing()
            || app.get_connected()
            || app.get_busy()
            || app.get_export_running()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
        {
            return;
        }
        match archive_folders.create(true) {
            Ok(directory) => {
                submit(
                    &weak,
                    &tx,
                    Command::Archive {
                        directory: Some(directory),
                    },
                    true,
                );
            }
            Err(_) => app.set_error(
                "Interne Originalablage nicht verfügbar. Vorhandene Dateien bleiben erhalten."
                    .into(),
            ),
        }
    });
    let weak = app.as_weak();
    app.on_use_private_export(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing()
            || app.get_connected()
            || app.get_busy()
            || app.get_export_running()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
        {
            return;
        }
        match folders.create(false) {
            Ok(directory) => {
                let text = directory.to_string_lossy();
                app.set_private_export_directory(text.as_ref().into());
                app.set_export_destination(text.as_ref().into());
                app.set_error("".into());
            }
            Err(_) => app.set_error(
                "App-Exportordner nicht verfügbar. Vorhandene Dateien bleiben erhalten.".into(),
            ),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolution_is_read_only_and_each_explicit_folder_preserves_the_other() {
        let own = tempfile::tempdir().unwrap();
        let folders = Folders::new(own.path()).unwrap();
        assert!(!own.path().join("LocalTake").exists());
        let originals = folders.create(true).unwrap();
        fs::write(originals.join("synthetic-original"), b"keep original").unwrap();
        assert!(!originals.parent().unwrap().join("exports").exists());
        let exports = folders.create(false).unwrap();
        fs::write(exports.join("synthetic-export"), b"keep export").unwrap();
        assert_eq!(folders.create(true).unwrap(), originals);
        assert_eq!(folders.create(false).unwrap(), exports);
        assert_eq!(
            fs::read(originals.join("synthetic-original")).unwrap(),
            b"keep original"
        );
        assert_eq!(
            fs::read(exports.join("synthetic-export")).unwrap(),
            b"keep export"
        );
    }
    #[test]
    fn invalid_anchors_and_non_directory_children_do_not_fall_back_or_overwrite() {
        let own = tempfile::tempdir().unwrap();
        assert!(Folders::new(Path::new("relative")).is_err());
        assert!(Folders::new(&own.path().join("..")).is_err());
        assert!(Folders::new(&own.path().join("missing")).is_err());
        let folders = Folders::new(own.path()).unwrap();
        fs::write(own.path().join("LocalTake"), b"keep file").unwrap();
        assert!(folders.create(true).is_err());
        assert!(folders.create(false).is_err());
        assert_eq!(
            fs::read(own.path().join("LocalTake")).unwrap(),
            b"keep file"
        );
    }
}
