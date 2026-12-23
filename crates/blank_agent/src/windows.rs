//! What only Windows needs: finding the programs its installers and npm put in place,
//! running installers and sign-ins, and ending a started program with its children.

use std::{
    ffi::OsStr,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use crate::{LookStop, SetupEnd};

/// The endings a program may have on Windows, in the order looked for: a real program
/// first, then a batch script. The extensionless file npm also writes is a shell script,
/// which Windows cannot start, so it is never chosen.
const ENDINGS: [&str; 3] = [".exe", ".cmd", ".bat"];

/// How long an installer may take.
const INSTALL_WAIT: Duration = Duration::from_secs(15 * 60);

const STEP: Duration = Duration::from_millis(10);

/// The line Anthropic publishes to install Claude Code on Windows.
const CLAUDE_INSTALL_LINE: &str = "irm https://claude.ai/install.ps1 | iex";

/// How long an AI's own sign-in may take.
const SIGN_IN_WAIT: Duration = Duration::from_secs(10 * 60);

/// The line PowerShell runs to install Codex, with OpenAI's own non-interactive switch so
/// it asks nothing and starts nothing.
const CODEX_INSTALL_LINE: &str =
    "$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex";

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
        // Node version managers that put shims in the person's folder.
        folders.push(home.join(".volta").join("bin"));
        folders.push(home.join(".bun").join("bin"));
        folders.push(home.join(".asdf").join("shims"));
        folders.push(home.join("scoop").join("shims"));
    }
    if let Some(appdata) = env_folder("APPDATA") {
        // npm's global folder on Windows, and the Node managers that use it.
        folders.push(appdata.join("npm"));
        folders.push(appdata.join("fnm").join("aliases").join("default"));
        folders.extend(newest_folders(appdata.join("nvm")));
    }
    if let Some(local) = env_folder("LOCALAPPDATA") {
        folders.push(local.join("pnpm"));
        folders.push(local.join("Microsoft").join("WinGet").join("Links"));
    }
    if let Some(volta) = env_folder("VOLTA_HOME") {
        folders.push(volta.join("bin"));
    }
    if let Some(bun) = env_folder("BUN_INSTALL") {
        folders.push(bun.join("bin"));
    }
    if let Some(symlink) = env_folder("NVM_SYMLINK") {
        folders.push(symlink);
    }
    if let Some(nvm) = env_folder("NVM_HOME") {
        folders.extend(newest_folders(nvm));
    }
    folders
}

/// The folders under a Node version manager's folder, newest name first.
fn newest_folders(folder: PathBuf) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders.reverse();
    folders
}

/// Finds Claude Code on Windows: on the search path, then where its own installer, npm,
/// and the Node version managers put programs for one person.
pub(crate) fn claude_program() -> Option<PathBuf> {
    find_installed(&[], "claude").and_then(claude_target)
}

/// Finds Codex on Windows: on the search path, then where its own installer, npm, and the
/// Node version managers put programs for one person.
pub(crate) fn codex_program() -> Option<PathBuf> {
    let mut extra = Vec::new();
    if let Some(local) = env_folder("LOCALAPPDATA") {
        // OpenAI's Windows installer puts Codex here.
        extra.push(
            local
                .join("Programs")
                .join("OpenAI")
                .join("Codex")
                .join("bin"),
        );
    }
    find_installed(&extra, "codex")
}

/// Finds `name` on the search path, then in `extra`, then in the tool folders.
fn find_installed(extra: &[PathBuf], name: &str) -> Option<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    folders.extend(extra.iter().cloned());
    folders.extend(tool_folders());
    folders.iter().find_map(|folder| program_in(folder, name))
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

/// Ends `child` and every program it started. Ending the `cmd.exe` that ran a batch script
/// alone would leave the program the script started running.
pub(crate) fn end_program(child: &mut Child) {
    let pid = child.id().to_string();
    let mut kill = Command::new("taskkill.exe");
    kill.arg("/PID")
        .arg(pid)
        .arg("/T")
        .arg("/F")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::setup::hide_console(&mut kill);
    let _ = kill.status();
    let _ = child.kill();
}

/// Runs `program` with no input until it ends, its tree is ended, `wait` is up, or `stop` says to give up.
fn run(
    program: &Path,
    args: &[&str],
    folder: Option<&Path>,
    envs: &[(&str, &OsStr)],
    wait: Duration,
    stop: &LookStop,
    keep_input_open: bool,
) -> SetupEnd {
    if stop.stopped() {
        return SetupEnd::Stopped;
    }
    let mut command = Command::new(program);
    command.args(args);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    for name in crate::claude::STRIPPED {
        command.env_remove(name);
    }
    for (name, value) in envs {
        command.env(name, value);
    }
    if keep_input_open {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if program
        .parent()
        .is_some_and(|folder| !folder.as_os_str().is_empty())
    {
        crate::setup::add_program_folder(&mut command, program);
    }
    crate::setup::hide_console(&mut command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => return SetupEnd::NotStarted,
    };
    let held = if keep_input_open {
        child.stdin.take()
    } else {
        None
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if (keep_input_open && held.is_none()) || stdout.is_none() || stderr.is_none() {
        end_tree(&mut child);
        return SetupEnd::NotStarted;
    }
    let _held = held;
    if let Some(stdout) = stdout {
        discard(stdout);
    }
    if let Some(stderr) = stderr {
        discard(stderr);
    }
    let deadline = Instant::now() + wait;
    loop {
        if stop.stopped() {
            end_tree(&mut child);
            return SetupEnd::Stopped;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    SetupEnd::Done
                } else {
                    SetupEnd::Failed
                };
            }
            Ok(None) => {}
            Err(_) => {
                end_tree(&mut child);
                return SetupEnd::Failed;
            }
        }
        if Instant::now() >= deadline {
            end_tree(&mut child);
            return SetupEnd::TookTooLong;
        }
        std::thread::sleep(STEP);
    }
}

/// Ends a program with everything it started and collects its exit status.
fn end_tree(child: &mut Child) {
    end_program(child);
    let _ = child.wait();
}

/// Reads `stream` to its end and throws away what it says.
fn discard(mut stream: impl Read + Send + 'static) {
    drop(std::thread::spawn(move || {
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    }));
}

/// Installs Claude Code with Anthropic's own Windows installer.
pub(crate) fn claude_install(installer: Option<&Path>, stop: &LookStop) -> SetupEnd {
    if stop.stopped() {
        return SetupEnd::Stopped;
    }
    let home = home_folder();
    match installer {
        Some(program) => run(
            program,
            &[],
            home.as_deref(),
            &[],
            INSTALL_WAIT,
            stop,
            false,
        ),
        None => run_powershell(CLAUDE_INSTALL_LINE, home.as_deref(), INSTALL_WAIT, stop),
    }
}

/// Runs PowerShell with `line`, with no profile or execution policy in the way. Windows
/// PowerShell finds its own modules first, even when Blank was started from PowerShell 7
/// with that shell's module path in its environment.
fn run_powershell(line: &str, home: Option<&Path>, wait: Duration, stop: &LookStop) -> SetupEnd {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut modules = PathBuf::from(root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("Modules")
        .into_os_string();
    if let Some(existing) = std::env::var_os("PSModulePath") {
        modules.push(";");
        modules.push(existing);
    }
    let envs = [("PSModulePath", modules.as_os_str())];
    run(
        Path::new("powershell.exe"),
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            line,
        ],
        home,
        &envs,
        wait,
        stop,
        false,
    )
}

/// Makes a new empty folder named for `kind` under the system's folder for temporary files.
fn new_run_folder(kind: &str) -> Option<PathBuf> {
    let base = std::env::temp_dir();
    for _ in 0..16 {
        let folder = base.join(format!(
            "blank-{kind}-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        ));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Some(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// Starts Claude Code's own sign-in in a new empty folder of its own, and removes that
/// folder when the run is over however it ended. Blocks.
pub(crate) fn claude_sign_in(given: Option<&Path>, stop: &LookStop) -> SetupEnd {
    if stop.stopped() {
        return SetupEnd::Stopped;
    }
    let Some(path) = crate::claude::find_program(given) else {
        return SetupEnd::NotStarted;
    };
    let Some(folder) = new_run_folder("claude-sign-in") else {
        return SetupEnd::NotStarted;
    };
    let ended = run(
        &path,
        &["auth", "login"],
        Some(&folder),
        &[],
        SIGN_IN_WAIT,
        stop,
        true,
    );
    let _ = std::fs::remove_dir_all(&folder);
    ended
}

/// Installs Codex with OpenAI's own Windows installer, or with `installer` when it is
/// given. Blocks.
pub(crate) fn codex_install(installer: Option<&Path>, stop: &LookStop) -> SetupEnd {
    if stop.stopped() {
        return SetupEnd::Stopped;
    }
    let home = home_folder();
    match installer {
        Some(program) => run(
            program,
            &[],
            home.as_deref(),
            &[],
            INSTALL_WAIT,
            stop,
            false,
        ),
        None => run_powershell(CODEX_INSTALL_LINE, home.as_deref(), INSTALL_WAIT, stop),
    }
}

/// Starts Codex's own sign-in in a new empty folder of its own, and removes that folder
/// when the run is over however it ended. Blocks.
pub(crate) fn codex_sign_in(given: Option<&Path>, stop: &LookStop) -> SetupEnd {
    if stop.stopped() {
        return SetupEnd::Stopped;
    }
    let Some(path) = crate::setup::codex_program(given) else {
        return SetupEnd::NotStarted;
    };
    let Some(folder) = new_run_folder("codex-sign-in") else {
        return SetupEnd::NotStarted;
    };
    let ended = run(
        &path,
        &["login"],
        Some(&folder),
        &[],
        SIGN_IN_WAIT,
        stop,
        true,
    );
    let _ = std::fs::remove_dir_all(&folder);
    ended
}
