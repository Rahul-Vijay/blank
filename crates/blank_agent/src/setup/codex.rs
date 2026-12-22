//! Setting up Codex: finding its program and saying how it stands on this computer.

use std::path::{Path, PathBuf};

use blank_core::{AiStanding, AiState};

use crate::LookStop;

/// What a person calls Codex.
const NAME: &str = "Codex";

/// The line a person types in a terminal to sign in to Codex.
const SIGN_IN: &str = "codex login";

/// The address of the web page that tells how to install Codex.
const SETUP_PAGE: &str = "https://developers.openai.com/codex/cli/";

/// Says how Codex stands on this computer, without opening a session or asking an AI model
/// anything. `given` names the program to look at instead of the real one. Gives `None` when
/// `stop` tells it to give up. Blocks.
pub(crate) fn standing(given: Option<&Path>, stop: &LookStop) -> Option<AiStanding> {
    if stop.stopped() {
        return None;
    }
    let Some(_path) = super::codex_program(given) else {
        return Some(standing_of(AiState::NotInstalled, None));
    };
    if stop.stopped() {
        return None;
    }
    Some(standing_of(AiState::Unknown, None))
}

/// The standing of Codex with this state and version.
fn standing_of(state: AiState, version: Option<String>) -> AiStanding {
    AiStanding {
        adapter: crate::CODEX.to_string(),
        name: NAME.to_string(),
        state,
        version,
        sign_in: Some(SIGN_IN.to_string()),
        setup_page: Some(SETUP_PAGE.to_string()),
    }
}

/// The path of the `codex` program, or `None` when this computer has none. `given` names the
/// program to look at instead of the real one.
pub(crate) fn program(given: Option<&Path>) -> Option<PathBuf> {
    if let Some(given) = given {
        return given.is_file().then(|| given.to_path_buf());
    }
    for folder in folders() {
        let candidate = folder.join("codex");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// The folders where `codex` may sit, in the order looked in: the search path, the
/// usual places a program is installed, and where Node version managers, Homebrew and npm
/// put global programs.
fn folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        for relative in [
            ".local/bin",
            ".claude/local",
            ".codex/bin",
            ".npm-global/bin",
            ".npm/bin",
            ".volta/bin",
            ".bun/bin",
            ".asdf/shims",
            ".local/share/fnm/aliases/default/bin",
            ".nvm/current/bin",
        ] {
            folders.push(home.join(relative));
        }
        if let Ok(versions) = std::fs::read_dir(home.join(".nvm/versions/node")) {
            let mut bins: Vec<PathBuf> = versions
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path().join("bin"))
                .collect();
            bins.sort();
            bins.reverse();
            folders.extend(bins);
        }
    }
    for place in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        folders.push(PathBuf::from(place));
    }
    folders
}
