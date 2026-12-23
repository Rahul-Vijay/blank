//! Updating a Mac copy of Blank that sits in a folder the person may write to.

use std::path::{Path, PathBuf};

use super::{Install, SelfUpdate, is_writable};

/// The app bundle this copy of Blank runs from, when it sits in one.
fn running_app() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos = exe.parent()?;
    if macos.file_name()? != "MacOS" {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name()? != "Contents" {
        return None;
    }
    let app = contents.parent()?;
    let name = app.file_name()?.to_str()?;
    if !name.ends_with(".app") || !app.is_dir() {
        return None;
    }
    Some(app.to_path_buf())
}

/// Whether the app sits on a mounted disk image or in a translocation folder.
fn is_disk_image_or_translocated(app: &Path) -> bool {
    let text = app.to_string_lossy();
    text.starts_with("/Volumes/") || text.split('/').any(|part| part == "AppTranslocation")
}

pub fn can_update_self() -> SelfUpdate {
    let Some(app) = running_app() else {
        return SelfUpdate::NotInstalled;
    };
    if is_disk_image_or_translocated(&app) {
        return SelfUpdate::NotInstalled;
    }
    let Some(parent) = app.parent() else {
        return SelfUpdate::NotInstalled;
    };
    if !is_writable(parent) {
        return SelfUpdate::NotWritable;
    }
    SelfUpdate::Possible(Install::Mac { app })
}
