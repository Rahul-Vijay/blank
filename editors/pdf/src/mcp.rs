//! The AI tool mode: the PDF editor's tools over standard input and output.

use std::io::{BufRead, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pdfcraft_automation::Automation;
use pdfcraft_automation::file_access::{Access, AutomationRoots};
use pdfcraft_automation::mcp::{MAX_LINE_BYTES, McpServer, Sessions};

/// The folders the AI's files live in, and the one the call in hand belongs to.
struct Routing {
    roots: Vec<PathBuf>,
    limits: Vec<Arc<AutomationRoots>>,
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

/// Standard input, noting the folder each complete request names before the server runs it.
struct RoutedInput<R> {
    inner: R,
    routing: Arc<Mutex<Routing>>,
    line: Vec<u8>,
    oversized: bool,
}

impl<R: BufRead> Read for RoutedInput<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl<R: BufRead> BufRead for RoutedInput<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        let bytes = self
            .inner
            .fill_buf()
            .map(|chunk| chunk[..amount.min(chunk.len())].to_vec())
            .unwrap_or_default();
        self.inner.consume(amount);
        for byte in bytes {
            if self.oversized {
                self.oversized = byte != b'\n';
            } else if byte == b'\n' {
                let line = std::mem::take(&mut self.line);
                if let Ok(text) = std::str::from_utf8(&line) {
                    route_line(text, &self.routing);
                }
            } else if self.line.len() >= MAX_LINE_BYTES {
                self.line.clear();
                self.oversized = true;
            } else {
                self.line.push(byte);
            }
        }
    }
}

/// Send the next call to a folder one of its paths lies in, else to the folder last used.
fn route_line(line: &str, routing: &Mutex<Routing>) {
    let Ok(mut routing) = routing.lock() else {
        return;
    };
    for path in path_values(line) {
        if let Some(index) = routing
            .limits
            .iter()
            .position(|limit| limit.check(&path, Access::Read).is_ok())
        {
            routing.active = index;
            return;
        }
    }
}

/// Every string the request gives under a `"path"` key.
fn path_values(line: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("\"path\"") {
        rest = &rest[at + 6..];
        let Some(value) = rest
            .trim_start()
            .strip_prefix(':')
            .and_then(|v| v.trim_start().strip_prefix('"'))
        else {
            continue;
        };
        let mut text = String::new();
        let mut chars = value.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => break,
                '\\' => match chars.next() {
                    Some('\\') => text.push('\\'),
                    Some('"') => text.push('"'),
                    Some('/') => text.push('/'),
                    Some('n') => text.push('\n'),
                    Some('r') => text.push('\r'),
                    Some('t') => text.push('\t'),
                    Some(_) => {}
                    None => break,
                },
                ch => text.push(ch),
            }
        }
        values.push(text);
    }
    values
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
    let limit = AutomationRoots::new(Some(&root), Some(&root))
        .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?
        .ok_or_else(|| format!("The folder {} cannot be used.", folder.display()))?;
    let automation = Automation::new()
        .with_root(&root)
        .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?;
    let routing = Arc::new(Mutex::new(Routing {
        roots: vec![root],
        limits: vec![limit],
        active: 0,
    }));
    let folders = Folders {
        routing: Arc::clone(&routing),
        automation: Some(automation),
        current: Some(0),
    };
    let mut server = McpServer::routed(folders).with_compact(true);
    let input = RoutedInput {
        inner: std::io::stdin().lock(),
        routing,
        line: Vec::new(),
        oversized: false,
    };
    server
        .serve(input, std::io::stdout().lock())
        .map_err(|error| format!("The tools could not run: {error}"))
}
