//! Whether Blank can update itself, and putting a checked download in place.

use std::path::{Path, PathBuf};

use crate::CheckedDownload;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "windows")]
mod windows;

/// Where this copy of Blank sits when it can update itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    Mac { app: PathBuf },
    Windows,
    Linux { appimage: PathBuf },
}

/// Whether this copy of Blank can update itself, and why not when it cannot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelfUpdate {
    Possible(Install),
    NotInstalled,
    NotWritable,
}

/// Why putting a checked download in place failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallError {
    NotInstalled,
    NotWritable,
    UnpackFailed,
    BadSignature,
    TeamMismatch,
    SwapFailed,
    StartFailed,
    WriteFailed,
}

/// Whether this copy of Blank can update itself, and how.
pub fn can_update_self() -> SelfUpdate {
    #[cfg(target_os = "macos")]
    {
        mac::can_update_self()
    }
    #[cfg(target_os = "windows")]
    {
        windows::can_update_self()
    }
    #[cfg(target_os = "linux")]
    {
        linux::can_update_self()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        SelfUpdate::NotInstalled
    }
}

/// Put the checked download in place and arrange for Blank to start again.
///
/// When `reopen` is given, the new Blank opens that file. Returns after the start is
/// arranged; the caller then quits Blank. On failure the running version is left usable.
pub fn install(download: &CheckedDownload, reopen: Option<&Path>) -> Result<(), InstallError> {
    #[cfg(target_os = "macos")]
    {
        mac::install(download, reopen)
    }
    #[cfg(target_os = "windows")]
    {
        windows::install(download, reopen)
    }
    #[cfg(target_os = "linux")]
    {
        linux::install(download, reopen)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (download, reopen);
        Err(InstallError::NotInstalled)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn is_writable(folder: &Path) -> bool {
    use std::fs::OpenOptions;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..16 {
        let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!(
            ".blank-write-check.{}.{serial}",
            std::process::id()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => {
                let _ = std::fs::remove_file(&path);
                return true;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        }
    }
    false
}
