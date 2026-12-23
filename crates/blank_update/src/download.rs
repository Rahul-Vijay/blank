//! Downloading an offered update and keeping it under Blank's data folder.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use blank_core::APP_ID;
use blank_editors::fetch::{DownloadRequest, FetchOutcome, download_file};
use reqwest::Url;
use semver::Version;

use crate::list::{MAX_UPDATE_BYTES, UpdateOffer, host_rule};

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

impl From<FetchOutcome> for DownloadError {
    fn from(outcome: FetchOutcome) -> Self {
        match outcome {
            FetchOutcome::NoConnection => Self::NoConnection,
            FetchOutcome::BrokenOff | FetchOutcome::NoEditor => Self::BrokenOff,
            FetchOutcome::WrongHash => Self::WrongHash,
            FetchOutcome::WriteFailed => Self::WriteFailed,
            FetchOutcome::Cancelled => Self::Cancelled,
            FetchOutcome::Done(_) => Self::BrokenOff,
        }
    }
}

fn file_name_for(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut parts| parts.next_back().map(str::to_string))
        })
        .filter(|name| !name.is_empty() && !name.contains(['/', '\\']))
        .unwrap_or_else(|| "download".to_string())
}

/// Download the offered update and check it against the list.
///
/// `progress` receives bytes done and bytes in all, at most twenty times a second.
/// Setting `cancel` from another thread stops the download and leaves nothing behind.
pub fn download(
    offer: &UpdateOffer,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<CheckedDownload, DownloadError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(DownloadError::Cancelled);
    }
    let Some(updates) = updates_folder() else {
        return Err(DownloadError::WriteFailed);
    };
    let version_folder = updates.join(offer.version.to_string());
    if let Err(error) = fs::create_dir_all(&version_folder) {
        tracing::warn!(?error, "could not make an updates folder");
        return Err(DownloadError::WriteFailed);
    }
    let dest = version_folder.join(file_name_for(&offer.url));
    let _ = fs::remove_file(&dest);
    let Some(rule) = host_rule() else {
        return Err(DownloadError::NoConnection);
    };
    if offer.size == 0 || offer.size > MAX_UPDATE_BYTES {
        return Err(DownloadError::BrokenOff);
    }
    let request = DownloadRequest {
        url: &offer.url,
        path: &dest,
        size: offer.size,
        sha256: &offer.sha256,
        limit: MAX_UPDATE_BYTES,
    };
    download_file(&rule, &request, progress, cancel)?;
    Ok(CheckedDownload {
        version: offer.version.clone(),
        target: offer.target.clone(),
        path: dest,
        size: offer.size,
        sha256: offer.sha256.to_ascii_lowercase(),
    })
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
