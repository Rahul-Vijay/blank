//! The files a request may read and change, and the editor programs that do it.

use std::path::{Path, PathBuf};

/// The folder that holds the file at `path`, when `path` is absolute and its folder is there.
pub(crate) fn folder_of(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return None;
    }
    let folder = path.parent()?;
    if !folder.is_dir() {
        return None;
    }
    Some(folder.to_path_buf())
}
