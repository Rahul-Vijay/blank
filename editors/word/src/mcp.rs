//! The AI tool mode: the editor's tools over standard input and output.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use wordcraft_engine::file_access::{self, Access, AutomationRoots};
use wordcraft_mcp::{Backend, Headless, Server};

const USAGE: &str = "Usage: blank-editor-word mcp --root <folder> [--root <folder>...]";

/// Serve the editor's tools until standard input closes.
pub fn serve(args: impl Iterator<Item = String>) -> Result<(), (i32, String)> {
    let folders = roots(args)?;
    let mut confined = Vec::new();
    for folder in folders {
        let root = AutomationRoots::new(Some(&folder), Some(&folder))
            .map_err(|error| (2, format!("This editor could not use a folder: {error}")))?
            .ok_or_else(|| (2, "This editor could not use a folder.".to_string()))?;
        confined.push(root);
    }
    let backend: Box<dyn Backend> = if let [root] = confined.as_slice() {
        Box::new(Headless::default().with_automation_roots(Some(root.clone())))
    } else {
        Box::new(Folders {
            headless: Headless::default(),
            roots: confined,
        })
    };
    let mut server = Server::new(backend);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    match server.serve(stdin.lock(), stdout.lock()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err((
            1,
            format!("The editor's tools could not be served: {error}"),
        )),
    }
}

fn roots(args: impl Iterator<Item = String>) -> Result<Vec<PathBuf>, (i32, String)> {
    let mut roots = Vec::new();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let value = if arg == "--root" {
            args.next()
        } else if let Some(value) = arg.strip_prefix("--root=") {
            Some(value.to_string())
        } else {
            return Err((2, format!("Unknown option `{arg}`.\n{USAGE}")));
        };
        let Some(value) = value.filter(|value| !value.is_empty()) else {
            return Err((2, format!("Each --root needs a folder.\n{USAGE}")));
        };
        roots.push(PathBuf::from(value));
    }
    if roots.is_empty() {
        return Err((
            2,
            format!("This editor needs a folder to work in.\n{USAGE}"),
        ));
    }
    Ok(roots)
}

/// A session working in several folders: each call runs confined to the folder its paths name.
struct Folders {
    headless: Headless,
    roots: Vec<Arc<AutomationRoots>>,
}

impl Folders {
    fn root_for(&self, params: &Value) -> usize {
        let mut paths = Vec::new();
        path_values(params, &mut paths);
        if paths.is_empty()
            && let Some(active) = self
                .headless
                .session
                .path
                .as_deref()
                .and_then(|path| path.to_str())
        {
            paths.push(active);
        }
        for path in paths {
            if let Some(index) = self.roots.iter().position(|root| {
                root.check(path, Access::Read).is_ok() || root.check(path, Access::Write).is_ok()
            }) {
                return index;
            }
        }
        0
    }
}

impl Backend for Folders {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let root = self.roots[self.root_for(&params)].clone();
        file_access::confine(Some(&root), || self.headless.call(method, params))
    }

    fn has_ui(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        self.headless.describe()
    }
}

fn path_values<'a>(value: &'a Value, paths: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                if let Some(text) = item.as_str() {
                    let key = key.to_ascii_lowercase();
                    if key == "path" || key.ends_with("path") || key == "original" {
                        paths.push(text);
                    }
                }
                path_values(item, paths);
            }
        }
        Value::Array(items) => {
            for item in items {
                path_values(item, paths);
            }
        }
        _ => {}
    }
}
