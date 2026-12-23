//! Updating a Linux copy of Blank that runs from an AppImage.

use std::path::PathBuf;

use super::{Install, SelfUpdate, is_writable};

fn appimage_path() -> Option<PathBuf> {
    let value = std::env::var_os("APPIMAGE").filter(|value| !value.is_empty())?;
    let path = PathBuf::from(value);
    if path.is_file() { Some(path) } else { None }
}

pub fn can_update_self() -> SelfUpdate {
    let Some(appimage) = appimage_path() else {
        return SelfUpdate::NotInstalled;
    };
    let Some(parent) = appimage.parent() else {
        return SelfUpdate::NotInstalled;
    };
    if !is_writable(parent) {
        return SelfUpdate::NotWritable;
    }
    SelfUpdate::Possible(Install::Linux { appimage })
}
