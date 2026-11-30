//! Read-only admission of files in the current completed private export.
use std::{
    fs::{self, File, Metadata},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone)]
pub(super) struct Candidate {
    pub path: PathBuf,
    pub label: String,
    bytes: u64,
    modified: SystemTime,
}

fn checked(path: &Path) -> Result<Metadata, ()> {
    let text = path.to_str().ok_or(())?;
    if !path.is_absolute()
        || text.len() > 4096
        || text.contains('\0')
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(());
    }
    let m = fs::symlink_metadata(path).map_err(|_| ())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(());
        }
    }
    if m.file_type().is_symlink()
        || (!m.is_dir() && !m.is_file())
        || fs::canonicalize(path).map_err(|_| ())? != path
    {
        return Err(());
    }
    Ok(m)
}

fn directory(path: &Path) -> Result<(), ()> {
    if checked(path)?.is_dir() {
        Ok(())
    } else {
        Err(())
    }
}

pub(super) fn catalog(root: &Path, output: &Path) -> Result<Vec<Candidate>, ()> {
    directory(root)?;
    let relative = output.strip_prefix(root).map_err(|_| ())?;
    if relative.as_os_str().is_empty() {
        return Err(());
    }
    // Every ancestor must still be an ordinary directory, including Windows
    // reparse points. Do not enumerate the archive, profile or other exports.
    let mut at = root.to_owned();
    for part in relative.components() {
        if !matches!(part, Component::Normal(_)) {
            return Err(());
        }
        at.push(part);
        directory(&at)?;
    }
    let mut files = Vec::new();
    let mut budget = 512usize;
    fn walk(
        root: &Path,
        at: &Path,
        depth: usize,
        budget: &mut usize,
        out: &mut Vec<Candidate>,
    ) -> Result<(), ()> {
        if depth > 10 {
            return Err(());
        }
        for entry in fs::read_dir(at).map_err(|_| ())? {
            *budget = budget.checked_sub(1).ok_or(())?;
            let path = entry.map_err(|_| ())?.path();
            let m = checked(&path)?;
            if m.is_dir() {
                walk(root, &path, depth + 1, budget, out)?;
            } else {
                if out.len() == 256 {
                    return Err(());
                }
                let label = path
                    .strip_prefix(root)
                    .map_err(|_| ())?
                    .to_str()
                    .ok_or(())?
                    .to_owned();
                if label.chars().any(char::is_control) {
                    return Err(());
                }
                out.push(Candidate {
                    path,
                    label,
                    bytes: m.len(),
                    modified: m.modified().map_err(|_| ())?,
                });
            }
        }
        Ok(())
    }
    walk(output, output, 0, &mut budget, &mut files)?;
    files.sort_by(|a, b| a.label.cmp(&b.label));
    if files.is_empty() {
        return Err(());
    }
    Ok(files)
}

impl Candidate {
    // Revalidate the bounded tree and selected metadata immediately before
    // UIKit sees the URL. Hold a real file handle until the picker retires.
    // This does not claim protection against arbitrary concurrent FS writers.
    pub fn open(&self, root: &Path, output: &Path) -> Result<File, ()> {
        let current = catalog(root, output)?
            .into_iter()
            .find(|f| f.path == self.path)
            .ok_or(())?;
        if current.bytes != self.bytes || current.modified != self.modified {
            return Err(());
        }
        let file = File::open(&self.path).map_err(|_| ())?;
        let m = file.metadata().map_err(|_| ())?;
        if !m.is_file() || m.len() != self.bytes || m.modified().map_err(|_| ())? != self.modified {
            return Err(());
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let own = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(own.path()).unwrap();
        let output = root.join("complete");
        fs::create_dir(&output).unwrap();
        (own, root, output)
    }
    #[test]
    fn only_completed_subtree_is_read_and_selection_retains_original_bytes() {
        let (_own, root, output) = setup();
        fs::write(root.join("other-export"), b"untouched").unwrap();
        fs::create_dir(output.join("participant")).unwrap();
        let path = output.join("participant/ÄΩ.wav");
        fs::write(&path, b"synthetic original export").unwrap();
        fs::write(output.join("metadata.json"), b"metadata").unwrap();
        let files = catalog(&root, &output).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(Path::new(&files[1].label), Path::new("participant/ÄΩ.wav"));
        let selected = files[1].open(&root, &output).unwrap();
        assert_eq!(selected.metadata().unwrap().len(), 25);
        assert_eq!(fs::read(path).unwrap(), b"synthetic original export");
        assert_eq!(fs::read(root.join("other-export")).unwrap(), b"untouched");
    }
    #[test]
    fn missing_empty_root_outside_and_dot_paths_are_rejected_without_creation() {
        let (_own, root, output) = setup();
        let missing = root.join("missing");
        assert!(catalog(&root, &missing).is_err());
        assert!(!missing.exists());
        assert!(catalog(&root, &output).is_err());
        fs::write(output.join("one.wav"), b"one").unwrap();
        assert!(catalog(&root, &root).is_err());
        assert!(catalog(&output, &root).is_err());
        assert!(catalog(&root, &output.join("..")).is_err());
        assert!(catalog(&root, Path::new("relative")).is_err());
    }
    #[test]
    fn changed_selected_file_and_excessive_tree_require_new_explicit_selection() {
        let (_own, root, output) = setup();
        let path = output.join("one.wav");
        fs::write(&path, b"one").unwrap();
        let files = catalog(&root, &output).unwrap();
        fs::write(&path, b"changed file").unwrap();
        assert!(files[0].open(&root, &output).is_err());
        for n in 0..256 {
            fs::write(output.join(format!("{n}.json")), b"own").unwrap();
        }
        assert!(catalog(&root, &output).is_err());
        assert_eq!(fs::read(path).unwrap(), b"changed file");
    }
    #[test]
    fn nested_depth_is_bounded_without_touching_other_exports() {
        let (_own, root, output) = setup();
        let mut at = output.clone();
        for _ in 0..11 {
            at.push("child");
            fs::create_dir(&at).unwrap();
        }
        fs::write(at.join("one.wav"), b"deep").unwrap();
        assert!(catalog(&root, &output).is_err());
        assert_eq!(fs::read(at.join("one.wav")).unwrap(), b"deep");
    }
}
