//! The `mcp` mode: GridCraft's own AI tools over standard input and output, without a window.
//!
//! The AI's tool calls may only open and save files inside the folders given with `--root`.
//! Standard output carries the newline-delimited JSON-RPC protocol, so nothing is printed there.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use gridcraft_engine::file_access::AutomationRoots;
use gridcraft_mcp::{Headless, Server};

/// Serve the tools until standard input closes. `args` are the arguments after `mcp`.
/// Returns the process exit code.
pub fn run(args: impl Iterator<Item = OsString>) -> i32 {
    let root = match single_root(args) {
        Ok(root) => root,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let confined = match AutomationRoots::new(Some(&root), Some(&root)) {
        Ok(Some(roots)) => roots,
        Ok(None) => AutomationRoots::none(),
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    match serve(confined) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

fn single_root(args: impl Iterator<Item = OsString>) -> Result<PathBuf, String> {
    let mut roots = Vec::new();
    let mut expecting = false;
    for arg in args {
        if expecting {
            roots.push(PathBuf::from(arg));
            expecting = false;
            continue;
        }
        match arg.to_str() {
            Some("--root") => expecting = true,
            Some(text) => match text.strip_prefix("--root=") {
                Some(folder) if !folder.is_empty() => roots.push(PathBuf::from(folder)),
                Some(_) => return Err("Missing folder after `--root`.".into()),
                None => return Err(format!("Unknown option `{text}`. Use `--root <folder>`.")),
            },
            None => {
                return Err(format!(
                    "Unknown option `{}`. Use `--root <folder>`.",
                    arg.to_string_lossy()
                ));
            }
        }
    }
    if expecting {
        return Err("Missing folder after `--root`.".into());
    }
    let Some(root) = roots.into_iter().next() else {
        return Err(
            "This mode needs a folder: start with `mcp --root <folder>` so files are only opened and saved inside it."
                .into(),
        );
    };
    Ok(root)
}

fn serve(roots: Arc<AutomationRoots>) -> Result<(), String> {
    let backend = Headless::new().with_automation_roots(Some(roots));
    let stdin = io::stdin();
    let stdout = io::stdout();
    Server::new(Box::new(backend))
        .serve(stdin.lock(), stdout.lock())
        .map_err(|error| format!("The AI tools stopped: {error}"))
}
