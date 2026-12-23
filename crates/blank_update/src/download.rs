//! Downloading an offered update and keeping it under Blank's data folder.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use blank_core::APP_ID;
use blank_editors::fetch::{DownloadRequest, FetchOutcome, download_file};
use reqwest::Url;
use semver::Version;
use sha2::{Digest, Sha256};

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

fn matches_file(path: &Path, size: u64, sha256: &str) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() != size {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => hasher.update(&buffer[..count]),
            Err(_) => return false,
        }
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    digest == sha256.to_ascii_lowercase()
}

fn remove_leftover(path: &Path) {
    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(error) = result
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::debug!(?error, "could not remove an old update file");
    }
}

fn prune_folder(folder: &Path, keep: &OsStr) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name() != keep {
            remove_leftover(&entry.path());
        }
    }
}

/// Download the offered update and check it against the list.
///
/// A download already under the updates folder that is complete and matching is not
/// fetched again; older leftovers beside it are removed. `progress` receives bytes done
/// and bytes in all, at most twenty times a second. Setting `cancel` from another thread
/// stops the download and leaves nothing behind.
pub fn download(
    offer: &UpdateOffer,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<CheckedDownload, DownloadError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(DownloadError::Cancelled);
    }
    if offer.size == 0 || offer.size > MAX_UPDATE_BYTES {
        return Err(DownloadError::BrokenOff);
    }
    let Some(updates) = updates_folder() else {
        return Err(DownloadError::WriteFailed);
    };
    let version_name = offer.version.to_string();
    let version_folder = updates.join(&version_name);
    if let Err(error) = fs::create_dir_all(&version_folder) {
        tracing::warn!(?error, "could not make an updates folder");
        return Err(DownloadError::WriteFailed);
    }
    let file_name = file_name_for(&offer.url);
    let dest = version_folder.join(&file_name);
    prune_folder(&updates, OsStr::new(&version_name));
    prune_folder(&version_folder, OsStr::new(&file_name));
    let sha256 = offer.sha256.to_ascii_lowercase();
    if matches_file(&dest, offer.size, &sha256) {
        return Ok(CheckedDownload {
            version: offer.version.clone(),
            target: offer.target.clone(),
            path: dest,
            size: offer.size,
            sha256,
        });
    }
    remove_leftover(&dest);
    let Some(rule) = host_rule() else {
        return Err(DownloadError::NoConnection);
    };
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
        sha256,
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
