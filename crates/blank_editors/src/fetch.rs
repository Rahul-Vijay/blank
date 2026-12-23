//! Finding, downloading and keeping editor programs on this computer.
//!
//! # The list of editors
//!
//! Blank reads `editors.json` from
//! `https://github.com/runblank/blank/releases/download/editors/editors.json`
//! (or from `BLANK_EDITORS_URL` when that is set and not empty). It is a JSON object with
//! an `editors` array; every entry has exactly these fields:
//!
//! ```json
//! {
//!   "editors": [
//!     {
//!       "kind": "sheet",
//!       "target": "aarch64-apple-darwin",
//!       "wire_version": 1,
//!       "build": 3,
//!       "url": "https://github.com/runblank/blank/releases/download/editors/sheet-aarch64-apple-darwin-3.gz",
//!       "size": 24171234,
//!       "sha256": "64 lowercase hex digits of the .gz file"
//!     }
//!   ]
//! }
//! ```
//!
//! `kind` is the wire crate's key (`sheet`, `word` or `pdf`), `target` one of
//! `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`,
//! `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `wire_version` the wire version
//! the program speaks, `build` a number where higher is newer, `url` the gzip-compressed
//! program file, `size` that download's exact byte count, and `sha256` its SHA-256.
//! An entry with an unknown field, an unknown kind, another target or wire version, a bad
//! size or hash, or an address not allowed below is skipped, never an error. For a kind
//! Blank takes the matching entry with the highest `build`.
//!
//! The default list address must be `https`, and download addresses must be `https` on
//! `github.com`, a host ending in `.github.com`, or a host ending in `.githubusercontent.com`;
//! redirects follow only such addresses and at most ten hops. When `BLANK_EDITORS_URL` names
//! a list, plain `http` is also allowed if its host is `127.0.0.1` or `localhost`, and
//! downloads may then come from that same host.
//!
//! Limits: a list is refused above 1 MiB, a download above 256 MiB or not matching the
//! entry's `size`, and an unpacked program above 512 MiB.
//!
//! # Where programs are kept
//!
//! Under Blank's own data folder, beside the workspace and Postgres:
//! `<app data>/dev.blank.app/editors/<kind>/<build number>/<program file>`.
//! The app data folder is the one `crates/blank/src/store.rs` (`data_folder`) and
//! `blank_db::DbConfig::for_app` use: `~/Library/Application Support` on macOS, `%APPDATA%`
//! on Windows, and `$XDG_DATA_HOME` (when absolute) or `~/.local/share` on Linux.
//!
//! A build folder also holds `editor.json`, `{"wire_version":1}`, written as the program is
//! put in place; a program without a matching marker is ignored. A download
//! becomes visible under its final name only after its SHA-256 matches, it is unpacked to a
//! temporary file, marked executable on macOS and Linux, and hard-linked into place. The
//! update check's last time is kept in `<kind>/checked-at` as Unix seconds.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use blank_core::APP_ID;
use blank_editor_wire::{FileKind, WIRE_VERSION};
use flate2::read::GzDecoder;
use reqwest::Url;
use reqwest::blocking::Client;
use reqwest::redirect::Policy;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The file beside a program that records which wire version it speaks.
const MARKER_FILE: &str = "editor.json";

/// Where the list of downloadable editor programs lives.
const LIST_URL: &str = "https://github.com/runblank/blank/releases/download/editors/editors.json";

/// A developer's replacement for the list's address, for editors built on this computer.
const LIST_URL_ENV: &str = "BLANK_EDITORS_URL";

/// The largest list Blank will read, in bytes (1 MiB).
const MAX_LIST_BYTES: u64 = 1024 * 1024;

/// The largest download Blank will accept, in bytes (256 MiB).
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

/// The largest unpacked program Blank will write, in bytes (512 MiB).
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;

/// Counter that keeps temporary file names apart within one process.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The shortest time between two progress reports (twenty a second at most).
const PROGRESS_INTERVAL: Duration = Duration::from_millis(50);

/// How long Blank waits before asking the list for a newer editor again.
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

/// The file beside a kind's builds holding the last completed check, in Unix seconds.
const CHECK_FILE: &str = "checked-at";

/// The most redirects Blank follows for one request.
const MAX_REDIRECTS: usize = 10;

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

use self::FetchOutcome::{
    BrokenOff, Cancelled, Done, NoConnection, NoEditor, WriteFailed, WrongHash,
};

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

/// Resolve a list's address, allowing an environment value to replace it.
///
/// The default address must be `https`; a replaced address may also be plain `http` on
/// `127.0.0.1` or `localhost`. Returns the address and whether it was replaced.
pub fn resolve_list_url(default_url: &str, env_name: &str) -> Result<(Url, bool), FetchOutcome> {
    let override_url = non_empty_var(env_name);
    let from_override = override_url.is_some();
    let text = match override_url {
        Some(value) => value.to_string_lossy().into_owned(),
        None => default_url.to_string(),
    };
    let Ok(url) = Url::parse(&text) else {
        tracing::warn!("the list address is not a web address");
        return Err(FetchOutcome::NoConnection);
    };
    let Some(host) = url.host_str() else {
        tracing::warn!("the list address has no host");
        return Err(FetchOutcome::NoConnection);
    };
    let local_http =
        from_override && url.scheme() == "http" && matches!(host, "127.0.0.1" | "localhost");
    if url.scheme() != "https" && !local_http {
        tracing::warn!("the list address must use https");
        return Err(FetchOutcome::NoConnection);
    }
    Ok((url, from_override))
}

/// The address of the editor list, and whether a developer set it with `BLANK_EDITORS_URL`.
fn editor_list_url() -> Result<(Url, bool), FetchOutcome> {
    resolve_list_url(LIST_URL, LIST_URL_ENV)
}

/// The address Blank currently reads the editor list from.
pub fn list_address() -> Result<String, FetchOutcome> {
    editor_list_url().map(|(url, _)| url.to_string())
}

/// Which download hosts the list may name.
#[derive(Clone)]
pub struct HostRule {
    /// The host of a list address a developer gave, which may also serve its downloads.
    dev_host: Option<String>,
    /// Whether that developer address is plain `http` on this computer.
    dev_http: bool,
}

impl HostRule {
    /// The rule for a list at `url`, which a developer gave when `overridden` is true.
    pub fn for_list(url: &Url, overridden: bool) -> Self {
        Self {
            dev_host: overridden.then(|| url.host_str().unwrap_or_default().to_ascii_lowercase()),
            dev_http: overridden && url.scheme() == "http",
        }
    }

    fn from_list_url() -> Result<Self, FetchOutcome> {
        Self::from_env().map(|(_, rule)| rule)
    }

    fn from_env() -> Result<(Url, Self), FetchOutcome> {
        let (url, overridden) = editor_list_url()?;
        let rule = Self::for_list(&url, overridden);
        Ok((url, rule))
    }

    /// Whether `url` is an address Blank may download a program from.
    pub fn allows(&self, url: &Url) -> bool {
        let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
            return false;
        };
        let github = url.scheme() == "https"
            && (host == "github.com"
                || host.ends_with(".github.com")
                || host.ends_with(".githubusercontent.com"));
        let dev_host = self.dev_host.as_deref() == Some(host.as_str());
        let dev =
            dev_host && (url.scheme() == "https" || (url.scheme() == "http" && self.dev_http));
        github || dev
    }
}

/// One editor program the list offers for this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorOffer {
    pub kind: FileKind,
    pub target: String,
    pub wire_version: u32,
    pub build: u64,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    kind: String,
    target: String,
    wire_version: u32,
    build: u64,
    url: String,
    size: u64,
    sha256: String,
}

impl RawEntry {
    fn into_offer(self, rule: &HostRule) -> Option<EditorOffer> {
        let kind = FileKind::from_key(&self.kind)?;
        if Some(self.target.as_str()) != current_target()
            || self.wire_version != WIRE_VERSION
            || self.size == 0
            || self.size > MAX_DOWNLOAD_BYTES
            || !valid_sha256(&self.sha256)
        {
            return None;
        }
        let url = Url::parse(&self.url).ok()?;
        if !rule.allows(&url) {
            tracing::warn!(url = %self.url, "skipping an editor download from a disallowed address");
            return None;
        }
        Some(EditorOffer {
            kind,
            target: self.target,
            wire_version: self.wire_version,
            build: self.build,
            url: self.url,
            size: self.size,
            sha256: self.sha256.to_ascii_lowercase(),
        })
    }
}

fn valid_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The entries in an `editors.json` list that fit this computer and this wire version.
///
/// An entry that is not understood or carries a field not in the format is skipped.
pub fn offers_from_list(list_json: &str) -> Result<Vec<EditorOffer>, FetchOutcome> {
    parse_offers(list_json, &HostRule::from_list_url()?)
}

fn parse_offers(list_json: &str, rule: &HostRule) -> Result<Vec<EditorOffer>, FetchOutcome> {
    let Ok(list) = serde_json::from_str::<serde_json::Value>(list_json) else {
        tracing::warn!("the editor list is not JSON");
        return Err(FetchOutcome::NoEditor);
    };
    let Some(entries) = list.get("editors").and_then(serde_json::Value::as_array) else {
        tracing::warn!("the editor list has no editors array");
        return Err(FetchOutcome::NoEditor);
    };
    let offers = entries
        .iter()
        .filter_map(|entry| {
            let raw = serde_json::from_value::<RawEntry>(entry.clone()).ok()?;
            raw.into_offer(rule)
        })
        .collect();
    Ok(offers)
}

/// A client that follows redirects only where the host rule allows them.
pub fn web_client(rule: &HostRule) -> Option<Client> {
    let rule = rule.clone();
    let policy = Policy::custom(move |attempt| {
        if attempt.previous().len() > MAX_REDIRECTS || !rule.allows(attempt.url()) {
            tracing::warn!(url = %attempt.url(), "refusing an editor redirect");
            attempt.error("redirect not allowed")
        } else {
            attempt.follow()
        }
    });
    match Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(20))
        .build()
    {
        Ok(client) => Some(client),
        Err(error) => {
            tracing::warn!(?error, "could not build the web client");
            None
        }
    }
}

/// The newest editor program the list offers for `kind` on this computer.
pub fn available_editor(kind: FileKind) -> Result<EditorOffer, FetchOutcome> {
    let (url, rule) = HostRule::from_env()?;
    let client = web_client(&rule).ok_or(FetchOutcome::NoConnection)?;
    let response = match client.get(url).timeout(Duration::from_secs(30)).send() {
        Ok(response) => response,
        Err(error) => {
            tracing::warn!(?error, "could not reach the editor list");
            return Err(FetchOutcome::NoConnection);
        }
    };
    if !response.status().is_success() {
        tracing::warn!(status = %response.status(), "the editor list could not be read");
        return Err(FetchOutcome::BrokenOff);
    }
    let mut body = Vec::new();
    if let Err(error) = response.take(MAX_LIST_BYTES + 1).read_to_end(&mut body) {
        tracing::warn!(?error, "could not read the editor list");
        return Err(FetchOutcome::NoConnection);
    }
    if body.len() as u64 > MAX_LIST_BYTES {
        tracing::warn!("the editor list is too large");
        return Err(FetchOutcome::BrokenOff);
    }
    let Ok(text) = String::from_utf8(body) else {
        return Err(FetchOutcome::NoEditor);
    };
    let offers = parse_offers(&text, &rule)?;
    pick_offer(offers, kind).ok_or(FetchOutcome::NoEditor)
}

/// The matching offer with the highest build number.
fn pick_offer(offers: Vec<EditorOffer>, kind: FileKind) -> Option<EditorOffer> {
    offers
        .into_iter()
        .filter(|offer| offer.kind == kind)
        .max_by_key(|offer| offer.build)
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

struct TempPath(PathBuf);

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn temp_file(folder: &Path, tag: &str) -> io::Result<(TempPath, File)> {
    for _ in 0..16 {
        let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!(".{tag}.{}.{serial}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((TempPath(path), file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

fn failed(outcome: FetchOutcome, error: impl std::fmt::Debug, what: &str) -> FetchOutcome {
    tracing::warn!(?error, "{what}");
    outcome
}

/// One file Blank may download: where it comes from, where it goes, and what it must hold.
pub struct DownloadRequest<'a> {
    pub url: &'a str,
    pub path: &'a Path,
    pub size: u64,
    pub sha256: &'a str,
    pub limit: u64,
}

/// Download one file, checking its exact size and SHA-256.
///
/// Addresses are checked against `rule`, and redirects follow only allowed addresses.
/// The bytes are written to a temporary file beside `request.path` and moved into place
/// only when all of them arrived and matched `request.sha256`. `progress` receives bytes
/// done and bytes in all, at most twenty times a second. Setting `cancel` from another
/// thread stops the download and leaves nothing behind.
pub fn download_file(
    rule: &HostRule,
    request: &DownloadRequest<'_>,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), FetchOutcome> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let url = Url::parse(request.url).map_err(|_| BrokenOff)?;
    if !rule.allows(&url) {
        tracing::warn!(
            url = request.url,
            "refusing a download from a disallowed address"
        );
        return Err(BrokenOff);
    }
    let folder = request
        .path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let client = web_client(rule).ok_or(NoConnection)?;
    let check = DownloadCheck {
        size: request.size,
        sha256: request.sha256,
        limit: request.limit,
    };
    let temp = download_to_temp(&client, url, folder, check, progress, cancel)?;
    fs::rename(&temp.0, request.path)
        .map_err(|e| failed(WriteFailed, e, "could not place the download"))?;
    Ok(())
}

struct DownloadCheck<'a> {
    size: u64,
    sha256: &'a str,
    limit: u64,
}

fn download_to_temp(
    client: &Client,
    url: Url,
    folder: &Path,
    check: DownloadCheck<'_>,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<TempPath, FetchOutcome> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    if check.size == 0 || check.size > check.limit || !valid_sha256(check.sha256) {
        return Err(BrokenOff);
    }
    let mut response = client
        .get(url)
        .send()
        .map_err(|e| failed(NoConnection, e, "could not reach the download"))?;
    if !response.status().is_success() {
        tracing::warn!(status = %response.status(), "the download failed");
        return Err(BrokenOff);
    }
    let (temp, mut file) = temp_file(folder, "download")
        .map_err(|e| failed(WriteFailed, e, "could not write the download"))?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut last_report = Instant::now();
    progress(0, check.size);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let count = match response.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) => return Err(failed(BrokenOff, error, "the download stopped early")),
        };
        done = done.saturating_add(count as u64);
        if done > check.size {
            return Err(BrokenOff);
        }
        file.write_all(&buffer[..count])
            .map_err(|e| failed(WriteFailed, e, "could not write the download"))?;
        hasher.update(&buffer[..count]);
        if last_report.elapsed() >= PROGRESS_INTERVAL {
            progress(done, check.size);
            last_report = Instant::now();
        }
    }
    if done != check.size {
        return Err(BrokenOff);
    }
    progress(done, check.size);
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest != check.sha256.to_ascii_lowercase() {
        tracing::warn!("the download did not match its SHA-256");
        return Err(WrongHash);
    }
    drop(file);
    Ok(temp)
}

fn download_entry(
    entry: &EditorOffer,
    folder: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, FetchOutcome> {
    let final_path = folder.join(entry.kind.program_file());
    if final_path.is_file() && speaks_this_wire(folder) {
        return Ok(final_path);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let url = Url::parse(&entry.url).map_err(|_| NoEditor)?;
    let (_, rule) = HostRule::from_env()?;
    let client = web_client(&rule).ok_or(NoConnection)?;
    let gz = download_to_temp(
        &client,
        url,
        folder,
        DownloadCheck {
            size: entry.size,
            sha256: &entry.sha256,
            limit: MAX_DOWNLOAD_BYTES,
        },
        progress,
        cancel,
    )?;
    let mut buffer = [0u8; 64 * 1024];
    let mut decoder = GzDecoder::new(
        File::open(&gz.0).map_err(|e| failed(WriteFailed, e, "could not read an editor"))?,
    );
    let (program, mut program_file) = temp_file(folder, "program")
        .map_err(|e| failed(WriteFailed, e, "could not write an editor"))?;
    let mut unpacked = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let count = match decoder.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) => return Err(failed(BrokenOff, error, "the editor is not good gzip")),
        };
        unpacked = unpacked.saturating_add(count as u64);
        if unpacked > MAX_UNPACKED_BYTES {
            return Err(BrokenOff);
        }
        program_file
            .write_all(&buffer[..count])
            .map_err(|e| failed(WriteFailed, e, "could not write an editor"))?;
    }
    drop(program_file);
    #[cfg(unix)]
    fs::set_permissions(&program.0, fs::Permissions::from_mode(0o755))
        .map_err(|e| failed(WriteFailed, e, "could not mark an editor"))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let linked = match fs::hard_link(&program.0, &final_path) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => false,
        Err(error) => return Err(failed(WriteFailed, error, "could not place an editor")),
    };
    if !speaks_this_wire(folder) {
        let marker = format!("{{\"wire_version\":{WIRE_VERSION}}}\n");
        if let Err(error) = fs::write(folder.join(MARKER_FILE), marker) {
            if linked {
                let _ = fs::remove_file(&final_path);
            }
            return Err(failed(
                WriteFailed,
                error,
                "could not write an editor marker",
            ));
        }
    }
    Ok(final_path)
}

/// Make sure the editor program for `kind` is on this computer and return its path.
///
/// `progress` receives bytes done and bytes in all, at most twenty times a second.
/// Setting `cancel` from another thread stops the download and leaves nothing behind.
pub fn get(
    kind: FileKind,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> FetchOutcome {
    if cancel.load(Ordering::Relaxed) {
        return Cancelled;
    }
    let Some(editors) = editors_folder() else {
        return WriteFailed;
    };
    let entry = match available_editor(kind) {
        Ok(entry) => entry,
        Err(outcome) => return outcome,
    };
    if cancel.load(Ordering::Relaxed) {
        return Cancelled;
    }
    let kind_folder = editors.join(kind.key());
    let folder = kind_folder.join(entry.build.to_string());
    if let Err(error) = fs::create_dir_all(&folder) {
        return failed(WriteFailed, error, "could not make an editor folder");
    }
    let outcome = match download_entry(&entry, &folder, progress, cancel) {
        Ok(path) => Done(path),
        Err(outcome) => outcome,
    };
    if !matches!(outcome, Done(_)) {
        let _ = fs::remove_dir(&folder);
        let _ = fs::remove_dir(&kind_folder);
        let _ = fs::remove_dir(&editors);
    }
    outcome
}

/// Whether this kind was checked for a newer build within the last day.
fn checked_recently(folder: &Path, now: u64) -> bool {
    fs::read_to_string(folder.join(CHECK_FILE))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .is_some_and(|then| now >= then && now - then < CHECK_INTERVAL_SECS)
}

/// Look for a newer build of `kind`'s editor, at most once a day for each kind.
///
/// Only does anything when a program for `kind` is already here. A newer build is
/// downloaded quietly beside it and its path returned; the next file opened uses it.
/// The old build's folder is removed the next time [`installed`] is asked.
pub fn check_for_update(kind: FileKind) -> Option<PathBuf> {
    let current = installed(kind)?;
    let current_build = current
        .parent()?
        .file_name()?
        .to_str()?
        .parse::<u64>()
        .ok()?;
    let kind_folder = editors_folder()?.join(kind.key());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    if checked_recently(&kind_folder, now) {
        return None;
    }
    if let Err(error) = fs::write(kind_folder.join(CHECK_FILE), now.to_string()) {
        tracing::debug!(?error, "could not remember the editor check time");
    }
    let entry = match available_editor(kind) {
        Ok(entry) => entry,
        Err(outcome) => {
            tracing::debug!(?outcome, "could not check for a newer editor");
            return None;
        }
    };
    if entry.build <= current_build {
        return None;
    }
    let folder = kind_folder.join(entry.build.to_string());
    if let Err(error) = fs::create_dir_all(&folder) {
        tracing::warn!(?error, "could not make a folder for a newer editor");
        return None;
    }
    let mut ignore = |_: u64, _: u64| {};
    let cancel = AtomicBool::new(false);
    match download_entry(&entry, &folder, &mut ignore, &cancel) {
        Ok(path) => Some(path),
        Err(outcome) => {
            tracing::warn!(?outcome, "could not download a newer editor");
            let _ = fs::remove_dir(&folder);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_highest_matching_offer_and_skips_bad_entries() {
        let Some(target) = current_target() else {
            return;
        };
        let sha = "a".repeat(64);
        let json = format!(
            r#"{{"editors":[
              {{"kind":"sheet","target":"{target}","wire_version":{WIRE_VERSION},"build":2,"url":"https://github.com/runblank/blank/releases/download/a.gz","size":10,"sha256":"{sha}"}},
              {{"kind":"sheet","target":"{target}","wire_version":{WIRE_VERSION},"build":5,"url":"https://github.com/runblank/blank/releases/download/b.gz","size":10,"sha256":"{sha}"}},
              {{"kind":"sheet","target":"{target}","wire_version":{WIRE_VERSION},"build":9,"url":"https://github.com/runblank/blank/releases/download/c.gz","size":10,"sha256":"{sha}","extra":true}},
              {{"kind":"word","target":"{target}","wire_version":{WIRE_VERSION},"build":7,"url":"https://github.com/runblank/blank/releases/download/d.gz","size":10,"sha256":"{sha}"}},
              {{"kind":"sheet","target":"other","wire_version":{WIRE_VERSION},"build":8,"url":"https://github.com/runblank/blank/releases/download/e.gz","size":10,"sha256":"{sha}"}},
              {{"kind":"sheet","target":"{target}","wire_version":{WIRE_VERSION},"build":10,"url":"http://github.com/e.gz","size":10,"sha256":"{sha}"}}
            ]}}"#
        );
        let rule = HostRule {
            dev_host: None,
            dev_http: false,
        };
        let offers = parse_offers(&json, &rule).unwrap();
        assert_eq!(offers.len(), 3);
        assert_eq!(
            pick_offer(offers.clone(), FileKind::Sheet).unwrap().build,
            5
        );
        assert_eq!(pick_offer(offers, FileKind::Word).unwrap().build, 7);
    }
}
