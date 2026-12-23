//! Finding, downloading and keeping editor programs on this computer.
//!
//! # Where programs are kept
//!
//! Under Blank's own data folder, beside the workspace and Postgres:
//! `<app data>/dev.blank.app/editors/<kind>/<build number>/<program file>`.
//! The app data folder is the one `crates/blank/src/store.rs` (`data_folder`) and
//! `blank_db::DbConfig::for_app` use: `~/Library/Application Support` on macOS, `%APPDATA%`
//! on Windows, and `$XDG_DATA_HOME` (when absolute) or `~/.local/share` on Linux.
//!
//! A build folder also holds `editor.json`, `{"wire_version":1}`, written before the program
//! file appears, so a program left from another wire version is never used.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use blank_core::APP_ID;
use blank_editor_wire::{FileKind, WIRE_VERSION};
use reqwest::Url;
use serde::Deserialize;

/// The file beside a program that records which wire version it speaks.
const MARKER_FILE: &str = "editor.json";

/// Where the list of downloadable editor programs lives.
const LIST_URL: &str = "https://github.com/runblank/blank/releases/download/editors/editors.json";

/// A developer's replacement for the list's address, for editors built on this computer.
const LIST_URL_ENV: &str = "BLANK_EDITORS_URL";

/// How a getting or checking for an editor ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchOutcome {
    /// The program is on this computer at this path.
    Done(PathBuf),
    /// Blank could not reach the list or the download.
    NoConnection,
    /// The list has no editor for this kind on this computer.
    NoEditor,
    /// A download stopped part way or did not hold what the list promised.
    BrokenOff,
    /// The download's SHA-256 did not match the list.
    WrongHash,
    /// The program or its files could not be written to disk.
    WriteFailed,
    /// The person cancelled the download.
    Cancelled,
}

/// The Rust target triple of the system this copy of Blank runs on, if it is one of the
/// systems editors are built for.
pub fn current_target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        _ => None,
    }
}

/// The address of the editor list, and whether a developer set it with `BLANK_EDITORS_URL`.
fn resolve_list_url() -> Result<(Url, bool), FetchOutcome> {
    let override_url = non_empty_var(LIST_URL_ENV);
    let from_override = override_url.is_some();
    let text = match override_url.and_then(|value| value.into_string().ok()) {
        Some(value) => value,
        None => LIST_URL.to_string(),
    };
    let Ok(url) = Url::parse(&text) else {
        tracing::warn!("the editor list address is not a web address");
        return Err(FetchOutcome::NoConnection);
    };
    let Some(host) = url.host_str() else {
        tracing::warn!("the editor list address has no host");
        return Err(FetchOutcome::NoConnection);
    };
    let local_http =
        from_override && url.scheme() == "http" && matches!(host, "127.0.0.1" | "localhost");
    if url.scheme() != "https" && !local_http {
        tracing::warn!("the editor list address must use https");
        return Err(FetchOutcome::NoConnection);
    }
    Ok((url, from_override))
}

/// The address Blank currently reads the editor list from.
pub fn list_address() -> Result<String, FetchOutcome> {
    resolve_list_url().map(|(url, _)| url.to_string())
}

/// Blank's editor folder: `<app data>/<APP_ID>/editors`.
pub fn editors_folder() -> Option<PathBuf> {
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
    Some(data.join(APP_ID).join("editors"))
}

/// An environment variable's value when it is set and not empty.
fn non_empty_var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstalledMarker {
    wire_version: u32,
}

/// Whether the build folder at `folder` holds a program for this wire version.
fn speaks_this_wire(folder: &std::path::Path) -> bool {
    fs::read_to_string(folder.join(MARKER_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<InstalledMarker>(&text).ok())
        .is_some_and(|marker| marker.wire_version == WIRE_VERSION)
}

/// The build number in a build folder's name, if it has one.
fn build_number(name: &std::ffi::OsStr) -> Option<u64> {
    name.to_str()?.parse().ok()
}

/// The newest program for `kind` already on this computer that speaks this wire version.
///
/// Older build folders beside the newest one are removed as far as the system allows; a
/// running program (on Windows) is left for the next time.
pub fn installed(kind: FileKind) -> Option<PathBuf> {
    let root = editors_folder()?.join(kind.key());
    let mut newest: Option<(u64, PathBuf)> = None;
    for entry in fs::read_dir(&root).ok()?.flatten() {
        let Some(build) = build_number(&entry.file_name()) else {
            continue;
        };
        let folder = entry.path();
        if !folder.is_dir()
            || !folder.join(kind.program_file()).is_file()
            || !speaks_this_wire(&folder)
        {
            continue;
        }
        if newest.as_ref().is_none_or(|(best, _)| build > *best) {
            newest = Some((build, folder));
        }
    }
    let (best, folder) = newest?;
    remove_older_builds(&root, best);
    Some(folder.join(kind.program_file()))
}

/// Remove build folders older than `best`, ignoring any that cannot be removed yet.
fn remove_older_builds(root: &std::path::Path, best: u64) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(build) = build_number(&entry.file_name()) else {
            continue;
        };
        if build < best
            && entry.path().is_dir()
            && let Err(error) = fs::remove_dir_all(entry.path())
        {
            tracing::debug!(?error, "could not remove old editor build yet");
        }
    }
}
