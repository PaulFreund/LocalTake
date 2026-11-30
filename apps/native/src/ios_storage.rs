//! App-private profile and lock roots. No archive choice, media directory,
//! permission request or fallback location is created by this resolver.
use localtake_native_core::Error;
use std::path::{Component, Path, PathBuf};

pub(crate) fn below_support(support: &Path) -> Result<PathBuf, Error> {
    checked_root(support)?;
    Ok(support.join("LocalTake/native"))
}

fn checked_root(support: &Path) -> Result<(), Error> {
    let text = support.to_str().ok_or(Error::Storage)?;
    if !support.is_absolute()
        || text.len() > 4096
        || text.contains('\0')
        || support
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(Error::Storage);
    }
    Ok(())
}

#[cfg(target_os = "ios")]
pub(crate) fn application_directory() -> Result<PathBuf, Error> {
    below_support(&system_directory(
        objc2_foundation::NSSearchPathDirectory::ApplicationSupportDirectory,
    )?)
}

#[cfg(target_os = "ios")]
pub(crate) fn documents_directory() -> Result<PathBuf, Error> {
    system_directory(objc2_foundation::NSSearchPathDirectory::DocumentDirectory)
}

#[cfg(target_os = "ios")]
fn system_directory(kind: objc2_foundation::NSSearchPathDirectory) -> Result<PathBuf, Error> {
    use objc2::{MainThreadMarker, rc::autoreleasepool};
    use objc2_foundation::{NSSearchPathDomainMask, NSSearchPathForDirectoriesInDomains};
    MainThreadMarker::new().ok_or(Error::Storage)?;
    autoreleasepool(|_| {
        let paths =
            NSSearchPathForDirectoriesInDomains(kind, NSSearchPathDomainMask::UserDomainMask, true);
        if paths.count() != 1 {
            return Err(Error::Storage);
        }
        let path = PathBuf::from(paths.objectAtIndex(0).to_string());
        checked_root(&path)?;
        Ok(path)
    })
}

#[cfg(test)]
#[path = "ios_storage_tests.rs"]
mod tests;
