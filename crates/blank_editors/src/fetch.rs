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
use serde::Deserialize;

/// The file beside a program that records which wire version it speaks.
const MARKER_FILE: &str = "editor.json";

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
