//! The AI tool mode: the PDF editor's tools over standard input and output.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pdfcraft_automation::Automation;
use pdfcraft_automation::mcp::{McpServer, Sessions};

/// The folders the AI's files live in, and the one the call in hand belongs to.
struct Routing {
    roots: Vec<PathBuf>,
    active: usize,
}

/// A session of the editor's tools that works in whichever folder `Routing` picks.
struct Folders {
    routing: Arc<Mutex<Routing>>,
    automation: Option<Automation>,
    current: Option<usize>,
}

impl Sessions for Folders {
    fn session(&mut self) -> Result<&mut Automation, String> {
        let (active, root) = {
            let routing = self
                .routing
                .lock()
                .map_err(|_| "The folders could not be read.".to_string())?;
            (routing.active, routing.roots[routing.active].clone())
        };
        if self.current != Some(active) {
            let automation = self
                .automation
                .take()
                .ok_or_else(|| "The AI tools are not running.".to_string())?;
            self.automation = Some(automation.with_root(&root).map_err(|error| {
                format!("The folder {} cannot be used: {error}", root.display())
            })?);
            self.current = Some(active);
        }
        self.automation
            .as_mut()
            .ok_or_else(|| "The AI tools are not running.".to_string())
    }
}

/// Serve the editor's AI tools over standard input and output.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut roots = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--root" {
            let dir = args
                .get(index + 1)
                .ok_or_else(|| "--root needs a folder.".to_string())?;
            roots.push(PathBuf::from(dir));
            index += 2;
        } else if let Some(dir) = arg.strip_prefix("--root=") {
            if dir.is_empty() {
                return Err("--root needs a folder.".to_string());
            }
            roots.push(PathBuf::from(dir));
            index += 1;
        } else {
            return Err(format!("Unknown option `{arg}`. Use --root <folder>."));
        }
    }
    if roots.is_empty() {
        return Err("This program needs a folder with --root <folder>.".to_string());
    }
    if roots.len() > 1 {
        return Err("Only one folder can be given with --root.".to_string());
    }
    let folder = &roots[0];
    let root = std::fs::canonicalize(folder)
        .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?;
    if !root.is_dir() {
        return Err(format!(
            "The folder {} cannot be used: it is not a folder.",
            folder.display()
        ));
    }
    let automation = Automation::new()
        .with_root(&root)
        .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?;
    let routing = Arc::new(Mutex::new(Routing {
        roots: vec![root],
        active: 0,
    }));
    let folders = Folders {
        routing,
        automation: Some(automation),
        current: Some(0),
    };
    let mut server = McpServer::routed(folders).with_compact(true);
    server
        .serve(std::io::stdin().lock(), std::io::stdout().lock())
        .map_err(|error| format!("The tools could not run: {error}"))
}
