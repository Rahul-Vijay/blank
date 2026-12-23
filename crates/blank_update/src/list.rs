//! The update list: its address, its entries and which version is newer.

use blank_core::APP_VERSION;
use blank_editors::fetch::{HostRule, resolve_list_url};
use reqwest::Url;
use semver::Version;
use serde::Deserialize;

/// Where the list of newer Blank downloads lives.
const LIST_URL: &str = "https://github.com/runblank/blank/releases/download/updates/updates.json";

/// A developer's replacement for the updates list address.
const LIST_URL_ENV: &str = "BLANK_UPDATES_URL";

/// The largest Blank download Blank will accept, in bytes (1 GiB).
pub(crate) const MAX_UPDATE_BYTES: u64 = 1024 * 1024 * 1024;

/// One newer Blank offered for this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateOffer {
    pub version: Version,
    pub target: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
struct RawList {
    version: String,
    downloads: Vec<RawDownload>,
}

#[derive(Deserialize)]
struct RawDownload {
    target: String,
    url: String,
    size: u64,
    sha256: String,
}

fn valid_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn parse_offer(list_json: &str, target: &str, rule: &HostRule) -> Option<UpdateOffer> {
    let Ok(list) = serde_json::from_str::<RawList>(list_json) else {
        tracing::warn!("the updates list is not the expected JSON");
        return None;
    };
    let Ok(version) = Version::parse(&list.version) else {
        tracing::warn!("the updates list has no good version");
        return None;
    };
    let download = list.downloads.into_iter().find(|raw| {
        if raw.target != target
            || raw.size == 0
            || raw.size > MAX_UPDATE_BYTES
            || !valid_sha256(&raw.sha256)
        {
            return false;
        }
        let Ok(url) = Url::parse(&raw.url) else {
            return false;
        };
        if !rule.allows(&url) {
            tracing::warn!(url = %raw.url, "skipping an update download from a disallowed address");
            return false;
        }
        true
    })?;
    Some(UpdateOffer {
        version,
        target: download.target,
        url: download.url,
        size: download.size,
        sha256: download.sha256.to_ascii_lowercase(),
    })
}

/// Pick the download for `target` from an updates list.
///
/// Returns `None` when the list cannot be understood or has no good download for `target`.
pub fn offer_from_list(list_json: &str, target: &str) -> Option<UpdateOffer> {
    let (url, overridden) = resolve_list_url(LIST_URL, LIST_URL_ENV).ok()?;
    let rule = HostRule::for_list(&url, overridden);
    parse_offer(list_json, target, &rule)
}

/// Whether `version` is newer than the running Blank by the rules of semantic versions.
pub fn is_newer_than_current(version: &Version) -> bool {
    Version::parse(APP_VERSION).is_ok_and(|current| *version > current)
}
