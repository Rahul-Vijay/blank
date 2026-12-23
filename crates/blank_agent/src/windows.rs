//! What only Windows needs: finding the programs its installers and npm put in place,
//! running installers and sign-ins, and ending a started program with its children.

use std::path::{Path, PathBuf};

/// The endings a program may have on Windows, in the order looked for: a real program
/// first, then a batch script. The extensionless file npm also writes is a shell script,
/// which Windows cannot start, so it is never chosen.
const ENDINGS: [&str; 3] = [".exe", ".cmd", ".bat"];

/// The folder the person's own programs and settings are kept in.
pub(crate) fn home_folder() -> Option<PathBuf> {
    env_folder("USERPROFILE").or_else(|| env_folder("HOME"))
}

/// A folder named by an environment value on this computer, when it is set and not empty.
fn env_folder(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
}

/// The path of a program named `name` in `folder`, when there is one. A real `.exe` is
/// preferred, then the `.cmd` or `.bat` script makers and npm write.
fn program_in(folder: &Path, name: &str) -> Option<PathBuf> {
    ENDINGS.iter().find_map(|ending| {
        let candidate = folder.join(format!("{name}{ending}"));
        candidate.is_file().then_some(candidate)
    })
}

/// The folders on Windows where installers, npm, and Node version managers put a program
/// for one person, after the search path.
fn tool_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(home) = home_folder() {
        // Claude Code's own Windows installer puts its program here.
        folders.push(home.join(".local").join("bin"));
        // Older Claude Code local installs, and Codex's own folder.
        folders.push(home.join(".claude").join("local"));
        folders.push(home.join(".codex").join("bin"));
    }
    if let Some(appdata) = env_folder("APPDATA") {
        // npm's global folder on Windows.
        folders.push(appdata.join("npm"));
    }
    if let Some(local) = env_folder("LOCALAPPDATA") {
        folders.push(local.join("Microsoft").join("WinGet").join("Links"));
    }
    folders
}

/// Finds Claude Code on Windows: on the search path, then where its own installer, npm,
/// and the Node version managers put programs for one person.
pub(crate) fn claude_program() -> Option<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    folders.extend(tool_folders());
    folders
        .iter()
        .find_map(|folder| program_in(folder, "claude"))
        .and_then(claude_target)
}

/// npm's Windows shim is a `.cmd` script beside the package's own program. Starting that
/// program directly keeps all of Claude Code's arguments, including a multi-line briefing,
/// off `cmd.exe`'s command line.
fn claude_target(path: PathBuf) -> Option<PathBuf> {
    let is_script = path.extension().is_some_and(|ending| {
        ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat")
    });
    if is_script && let Some(folder) = path.parent() {
        let packaged = folder
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code")
            .join("bin")
            .join("claude.exe");
        if packaged.is_file() {
            return Some(packaged);
        }
    }
    Some(path)
}
