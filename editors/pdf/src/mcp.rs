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

impl<R: BufRead> RoutedInput<R> {
    fn end_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        if !self.oversized
            && let Ok(text) = std::str::from_utf8(&line)
        {
            route_line(text, &self.routing);
        }
    }
}

impl<R: BufRead> BufRead for RoutedInput<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.inner.fill_buf()?.is_empty() {
            self.end_line();
        }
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
                self.end_line();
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

/// Every path the request gives, under a key that names one.
fn path_values(line: &str) -> Vec<String> {
    let mut scan = Scan {
        bytes: line.as_bytes(),
        at: 0,
        values: Vec::new(),
    };
    let _ = scan.value(false);
    scan.values
}

struct Scan<'a> {
    bytes: &'a [u8],
    at: usize,
    values: Vec<String>,
}

impl Scan<'_> {
    fn space(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }

    fn value(&mut self, wanted: bool) -> Option<()> {
        self.space();
        match *self.bytes.get(self.at)? {
            b'"' => {
                let (text, next) = json_string(self.bytes, self.at)?;
                self.at = next;
                if wanted {
                    self.values.push(text);
                }
            }
            b'[' => {
                self.at += 1;
                self.space();
                if self.bytes.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Some(());
                }
                loop {
                    self.value(wanted)?;
                    self.space();
                    match self.bytes.get(self.at)? {
                        b',' => self.at += 1,
                        b']' => break,
                        _ => return None,
                    }
                }
                self.at += 1;
            }
            b'{' => {
                self.at += 1;
                self.space();
                if self.bytes.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Some(());
                }
                loop {
                    self.space();
                    let (key, next) = json_string(self.bytes, self.at)?;
                    self.at = next;
                    self.space();
                    if self.bytes.get(self.at) != Some(&b':') {
                        return None;
                    }
                    self.at += 1;
                    self.value(is_path_key(&key))?;
                    self.space();
                    match self.bytes.get(self.at)? {
                        b',' => self.at += 1,
                        b'}' => break,
                        _ => return None,
                    }
                }
                self.at += 1;
            }
            _ => {
                let start = self.at;
                while self.at < self.bytes.len()
                    && !matches!(
                        self.bytes[self.at],
                        b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
                    )
                {
                    self.at += 1;
                }
                if self.at == start {
                    return None;
                }
            }
        }
        Some(())
    }
}

fn is_path_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let keys = "path paths out folder file files input output directories original";
    keys.split(' ').any(|name| name == key)
        || key.ends_with("_path")
        || key.ends_with("_paths")
        || key.ends_with("_dir")
}

/// The text of the JSON string at `start`, and the index after its closing quote.
fn json_string(bytes: &[u8], start: usize) -> Option<(String, usize)> {
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut raw = Vec::new();
    let mut at = start + 1;
    loop {
        let byte = *bytes.get(at)?;
        at += 1;
        match byte {
            b'"' => return Some((String::from_utf8(raw).ok()?, at)),
            b'\\' => {
                let escaped = *bytes.get(at)?;
                at += 1;
                match escaped {
                    b'"' | b'\\' | b'/' => raw.push(escaped),
                    b'b' => raw.push(8),
                    b'f' => raw.push(12),
                    b'n' => raw.push(b'\n'),
                    b'r' => raw.push(b'\r'),
                    b't' => raw.push(b'\t'),
                    b'u' => {
                        let code = hex4(bytes, &mut at)?;
                        let scalar = if (0xD800..0xDC00).contains(&code) {
                            if bytes.get(at..at + 2)? != b"\\u" {
                                return None;
                            }
                            at += 2;
                            let low = hex4(bytes, &mut at)?;
                            if !(0xDC00..0xE000).contains(&low) {
                                return None;
                            }
                            0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00)
                        } else {
                            code
                        };
                        let mut buffer = [0u8; 4];
                        raw.extend_from_slice(
                            char::from_u32(scalar)?.encode_utf8(&mut buffer).as_bytes(),
                        );
                    }
                    _ => return None,
                }
            }
            byte if byte < 0x20 => return None,
            byte => raw.push(byte),
        }
    }
}

fn hex4(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let digits = bytes.get(*at..*at + 4)?;
    *at += 4;
    digits.iter().try_fold(0, |code, digit| {
        Some(code * 16 + (*digit as char).to_digit(16)?)
    })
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
    let mut limits = Vec::new();
    for folder in &mut roots {
        let limit = AutomationRoots::new(Some(folder.as_path()), Some(folder.as_path()))
            .map_err(|error| format!("The folder {} cannot be used: {error}", folder.display()))?
            .ok_or_else(|| format!("The folder {} cannot be used.", folder.display()))?;
        *folder = limit
            .read_root()
            .ok_or_else(|| format!("The folder {} cannot be used.", folder.display()))?
            .to_path_buf();
        limits.push(limit);
    }
    let routing = Arc::new(Mutex::new(Routing {
        roots,
        limits,
        active: 0,
    }));
    let folders = Folders {
        routing: Arc::clone(&routing),
        automation: Some(Automation::new()),
        current: None,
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
