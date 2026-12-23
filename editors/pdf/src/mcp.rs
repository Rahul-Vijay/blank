//! The AI tool mode: the PDF editor's tools over standard input and output.

use std::path::PathBuf;

use pdfcraft_automation::Automation;
use pdfcraft_automation::mcp::McpServer;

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
    let automation = Automation::new()
        .with_root(folder)
        .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?;
    let mut server = McpServer::new(automation).with_compact(true);
    server
        .serve(std::io::stdin().lock(), std::io::stdout().lock())
        .map_err(|error| format!("The tools could not run: {error}"))
}
