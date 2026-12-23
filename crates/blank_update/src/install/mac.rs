//! Updating a Mac copy of Blank that sits in a folder the person may write to.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Install, InstallError, SelfUpdate, is_writable};
use crate::CheckedDownload;

static COUNTER: AtomicU64 = AtomicU64::new(0);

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

struct FreshFolder(PathBuf);

impl Drop for FreshFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fresh_folder(parent: &Path) -> std::io::Result<PathBuf> {
    for _ in 0..16 {
        let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".blank-update.{}.{serial}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no free folder name",
    ))
}

fn single_app(folder: &Path) -> Option<PathBuf> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let name = entry.file_name();
        let text = name.to_str()?;
        if text == "__MACOSX" || text.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !text.ends_with(".app") || !path.is_dir() {
            return None;
        }
        apps.push(path);
    }
    if apps.len() == 1 { apps.pop() } else { None }
}

fn codesign_verifies(app: &Path) -> bool {
    match Command::new("/usr/bin/codesign")
        .arg("--verify")
        .arg("--deep")
        .arg("--strict")
        .arg(app)
        .status()
    {
        Ok(status) => status.success(),
        Err(error) => {
            tracing::warn!(?error, "could not start codesign");
            false
        }
    }
}

fn team_identifier(app: &Path) -> Option<String> {
    let output = Command::new("/usr/bin/codesign")
        .arg("-dv")
        .arg(app)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stderr.lines().chain(stdout.lines()) {
        if let Some(value) = line.strip_prefix("TeamIdentifier=") {
            let value = value.trim();
            if !value.is_empty() && value != "not set" {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn aside_path(parent: &Path) -> Option<PathBuf> {
    for _ in 0..16 {
        let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".blank-old.{}.{serial}", std::process::id()));
        if !path.exists() {
            return Some(path);
        }
    }
    None
}

const WAIT_SCRIPT: &str = r#"pid="$1"
old="$2"
app="$3"
file="$4"
while kill -0 "$pid" 2>/dev/null; do
  sleep 0.2
done
if [ -n "$file" ]; then
  /usr/bin/open -a "$app" "$file" >/dev/null 2>&1
else
  /usr/bin/open -a "$app" >/dev/null 2>&1
fi
rm -rf "$old"
"#;

fn start_helper(old_aside: &Path, app: &Path, reopen: Option<&Path>) -> std::io::Result<()> {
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
        .arg(old_aside)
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
    let app = running_app().ok_or(InstallError::NotInstalled)?;
    if is_disk_image_or_translocated(&app) {
        return Err(InstallError::NotInstalled);
    }
    let parent = app.parent().ok_or(InstallError::NotInstalled)?;
    if !is_writable(parent) {
        return Err(InstallError::NotWritable);
    }
    let fresh = fresh_folder(parent).map_err(|error| {
        tracing::warn!(?error, "could not make a folder for the new Blank");
        InstallError::NotWritable
    })?;
    let _fresh = FreshFolder(fresh.clone());
    let status = Command::new("/usr/bin/ditto")
        .arg("-x")
        .arg("-k")
        .arg(&download.path)
        .arg(&fresh)
        .status()
        .map_err(|error| {
            tracing::warn!(?error, "could not start ditto");
            InstallError::UnpackFailed
        })?;
    if !status.success() {
        tracing::warn!(?status, "could not unpack the new Blank");
        return Err(InstallError::UnpackFailed);
    }
    let new_app = single_app(&fresh).ok_or_else(|| {
        tracing::warn!("the new Blank's zip does not hold exactly one app");
        InstallError::UnpackFailed
    })?;
    if !codesign_verifies(&new_app) {
        tracing::warn!("the new Blank's signature is not good");
        return Err(InstallError::BadSignature);
    }
    if let Some(team) = team_identifier(&app)
        && team_identifier(&new_app).as_deref() != Some(team.as_str())
    {
        tracing::warn!("the new Blank is signed by another team");
        return Err(InstallError::TeamMismatch);
    }
    let old_aside = aside_path(parent).ok_or(InstallError::NotWritable)?;
    if let Err(error) = fs::rename(&app, &old_aside) {
        tracing::warn!(?error, "could not move the running Blank aside");
        return Err(InstallError::SwapFailed);
    }
    if let Err(error) = fs::rename(&new_app, &app) {
        tracing::warn!(?error, "could not move the new Blank into place");
        let _ = fs::rename(&old_aside, &app);
        return Err(InstallError::SwapFailed);
    }
    if let Err(error) = start_helper(&old_aside, &app, reopen) {
        tracing::warn!(?error, "could not start the waiting helper");
        let _ = fs::rename(&app, &new_app);
        let _ = fs::rename(&old_aside, &app);
        return Err(InstallError::StartFailed);
    }
    Ok(())
}
