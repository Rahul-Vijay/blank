//! The AI tool mode: the editor's tools over standard input and output.

use std::path::PathBuf;

use wordcraft_engine::file_access::AutomationRoots;
use wordcraft_mcp::{Headless, Server};

const USAGE: &str = "Usage: blank-editor-word mcp --root <folder>";

/// Serve the editor's tools until standard input closes.
pub fn serve(args: impl Iterator<Item = String>) -> Result<(), (i32, String)> {
    let folders = roots(args)?;
    let folder = &folders[0];
    let root = AutomationRoots::new(Some(folder), Some(folder))
        .map_err(|error| (2, format!("This editor could not use a folder: {error}")))?
        .ok_or_else(|| (2, "This editor could not use a folder.".to_string()))?;
    let backend = Headless::default().with_automation_roots(Some(root));
    let mut server = Server::new(Box::new(backend));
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
        if !roots.is_empty() {
            return Err((2, format!("Pass one --root folder.\n{USAGE}")));
        }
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
