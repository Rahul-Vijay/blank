//! Updating a Linux copy of Blank that runs from an AppImage.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{Install, InstallError, SelfUpdate, is_writable};
use crate::CheckedDownload;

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

pub fn install(download: &CheckedDownload, _reopen: Option<&Path>) -> Result<(), InstallError> {
    let appimage = appimage_path().ok_or(InstallError::NotInstalled)?;
    let parent = appimage.parent().ok_or(InstallError::NotInstalled)?;
    if !is_writable(parent) {
        return Err(InstallError::NotWritable);
    }
    let serial = std::process::id();
    let temp = parent.join(format!(".blank-update.{serial}.tmp"));
    let _ = fs::remove_file(&temp);
    if let Err(error) = fs::copy(&download.path, &temp) {
        tracing::warn!(?error, "could not copy the new Blank beside the old one");
        let _ = fs::remove_file(&temp);
        return Err(InstallError::WriteFailed);
    }
    if let Err(error) = fs::set_permissions(&temp, fs::Permissions::from_mode(0o755)) {
        tracing::warn!(?error, "could not mark the new Blank as a program");
        let _ = fs::remove_file(&temp);
        return Err(InstallError::WriteFailed);
    }
    let backup = parent.join(format!(".blank-old.{serial}"));
    let _ = fs::remove_file(&backup);
    if let Err(error) = fs::rename(&appimage, &backup) {
        tracing::warn!(?error, "could not move the old Blank aside");
        let _ = fs::remove_file(&temp);
        return Err(InstallError::WriteFailed);
    }
    if let Err(error) = fs::rename(&temp, &appimage) {
        tracing::warn!(?error, "could not put the new Blank in place");
        let _ = fs::rename(&backup, &appimage);
        let _ = fs::remove_file(&temp);
        return Err(InstallError::WriteFailed);
    }
    let _ = fs::remove_file(&backup);
    Ok(())
}
