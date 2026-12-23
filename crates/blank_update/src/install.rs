//! Whether Blank can update itself, and putting a checked download in place.

use std::path::{Path, PathBuf};

use crate::CheckedDownload;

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
    SelfUpdate::NotInstalled
}

/// Put the checked download in place and arrange for Blank to start again.
///
/// When `reopen` is given, the new Blank opens that file. Returns after the start is
/// arranged; the caller then quits Blank. On failure the running version is left usable.
pub fn install(download: &CheckedDownload, reopen: Option<&Path>) -> Result<(), InstallError> {
    let _ = (download, reopen);
    Err(InstallError::NotInstalled)
}
