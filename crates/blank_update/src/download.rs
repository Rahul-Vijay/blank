//! Downloading an offered update and keeping it under Blank's data folder.

use std::ffi::OsString;
use std::path::PathBuf;

use blank_core::APP_ID;
use semver::Version;

/// A download Blank fetched and checked against the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedDownload {
    pub version: Version,
    pub target: String,
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// Why downloading an update failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadError {
    NoConnection,
    BrokenOff,
    WrongHash,
    WriteFailed,
    Cancelled,
}

/// Blank's updates folder: `<app data>/<APP_ID>/updates`.
pub fn updates_folder() -> Option<PathBuf> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let data = non_empty_var("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"))?;
    #[cfg(target_os = "windows")]
    let data = non_empty_var("APPDATA").map(PathBuf::from)?;
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    let data = {
        let xdg = non_empty_var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute());
        xdg.or_else(|| non_empty_var("HOME").map(|home| PathBuf::from(home).join(".local/share")))?
    };
    Some(data.join(APP_ID).join("updates"))
}

/// An environment variable's value when it is set and not empty.
fn non_empty_var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}
