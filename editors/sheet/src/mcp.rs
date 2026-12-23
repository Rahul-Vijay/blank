//! The `mcp` mode: GridCraft's own AI tools over standard input and output, without a window.
//!
//! The AI's tool calls may only open and save files inside the folders given with `--root`.
//! Standard output carries the newline-delimited JSON-RPC protocol, so nothing is printed there.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use gridcraft_engine::file_access::{Access, AutomationRoots};
use gridcraft_mcp::{Backend, Headless, Server};
use serde_json::Value;

/// Serve the tools until standard input closes. `args` are the arguments after `mcp`.
/// Returns the process exit code.
pub fn run(args: impl Iterator<Item = OsString>) -> i32 {
    let folders = match parse_roots(args) {
        Ok(folders) => folders,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let mut roots = Vec::new();
    for folder in &folders {
        match AutomationRoots::new(Some(folder), Some(folder)) {
            Ok(Some(confined)) => roots.push(confined),
            Ok(None) => {}
            Err(message) => {
                eprintln!("{message}");
                return 2;
            }
        }
    }
    if roots.is_empty() {
        eprintln!("This mode needs a folder: start with `mcp --root <folder>`.");
        return 2;
    }
    match serve(roots) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

fn parse_roots(args: impl Iterator<Item = OsString>) -> Result<Vec<PathBuf>, String> {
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
    if roots.is_empty() {
        return Err(
            "This mode needs a folder: start with `mcp --root <folder>` so files are only opened and saved inside it."
                .into(),
        );
    }
    Ok(roots)
}

/// A headless GridCraft session whose file access is confined to one of several `--root`
/// folders. GridCraft's roots hold one folder at a time, so each call is given the folder
/// its `path` argument names (or the folder of the workbook last opened or saved).
struct Confined {
    roots: Vec<Arc<AutomationRoots>>,
    headless: Option<Headless>,
    active: usize,
}

impl Confined {
    fn new(roots: Vec<Arc<AutomationRoots>>) -> Self {
        Self {
            roots,
            headless: Some(Headless::new()),
            active: 0,
        }
    }

    fn choose(&self, params: &Value) -> (usize, bool) {
        let mut paths = Vec::new();
        path_arguments(params, &mut paths);
        for path in paths {
            if let Some(index) = self.root_of(path) {
                return (index, true);
            }
        }
        (self.active, false)
    }

    fn root_of(&self, path: &str) -> Option<usize> {
        self.roots
            .iter()
            .position(|root| root.check(path, Access::Read).is_ok())
    }
}

impl Backend for Confined {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let (index, named_path) = self.choose(&params);
        let Some(headless) = self.headless.take() else {
            return Err("the AI tools are not running".into());
        };
        let mut headless = headless.with_automation_roots(Some(self.roots[index].clone()));
        let answer = Backend::call(&mut headless, method, params);
        self.headless = Some(headless.with_automation_roots(None));
        if answer.is_ok() && named_path {
            self.active = index;
        }
        answer
    }

    fn has_ui(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        let folders: Vec<String> = self
            .roots
            .iter()
            .filter_map(|root| root.read_root().map(|p| p.display().to_string()))
            .collect();
        format!(
            "headless (in-process engine, no window; confined to {})",
            folders.join(", ")
        )
    }
}

/// Every string given under a `path` key, at any depth.
fn path_arguments<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(path)) = map.get("path") {
                out.push(path);
            }
            for item in map.values() {
                path_arguments(item, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                path_arguments(item, out);
            }
        }
        _ => {}
    }
}

fn serve(roots: Vec<Arc<AutomationRoots>>) -> Result<(), String> {
    let backend = Confined::new(roots);
    let stdin = io::stdin();
    let stdout = io::stdout();
    Server::new(Box::new(backend))
        .serve(stdin.lock(), stdout.lock())
        .map_err(|error| format!("The AI tools stopped: {error}"))
}
