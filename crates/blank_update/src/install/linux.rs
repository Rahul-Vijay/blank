//! Updating a Linux copy of Blank that runs from an AppImage.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

const WAIT_SCRIPT: &str = r#"pid="$1"
app="$2"
file="$3"
while kill -0 "$pid" 2>/dev/null; do
  sleep 0.2
done
if [ -n "$file" ]; then
  "$app" "$file" >/dev/null 2>&1 &
else
  "$app" >/dev/null 2>&1 &
fi
"#;

fn start_helper(app: &Path, reopen: Option<&Path>) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;

    let pid = std::process::id().to_string();
    let file = reopen
        .map(|path| path.as_os_str().to_os_string())
        .unwrap_or_default();
    Command::new("/bin/sh")
        .arg("-c")
        .arg(WAIT_SCRIPT)
        .arg("blank-update-wait")
        .arg(pid)
        .arg(app)
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
}

pub fn install(download: &CheckedDownload, reopen: Option<&Path>) -> Result<(), InstallError> {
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
    if let Err(error) = start_helper(&appimage, reopen) {
        tracing::warn!(?error, "could not start the waiting helper");
        let _ = fs::remove_file(&appimage);
        let _ = fs::rename(&backup, &appimage);
        return Err(InstallError::StartFailed);
    }
    let _ = fs::remove_file(&backup);
    Ok(())
}
