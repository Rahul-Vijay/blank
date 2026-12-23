//! Talking to an editor program's `mcp` mode: its tools, over standard input and output.
//!
//! The program is started with the folders it may read and write, and speaks one JSON-RPC
//! message per line.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use blank_editor_wire::MCP_MODE;
use serde_json::{Value, json};

/// How long one request to an editor program may take.
const REQUEST_WAIT: Duration = Duration::from_secs(30);

/// The most bytes of one standard output line are read.
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

/// The note left where a picture in an answer was.
const PICTURE_NOTE: &str = "(A picture in the answer was left out.)";

/// The note left where another kind of block in an answer was.
const OTHER_NOTE: &str = "(Part of the answer was left out.)";

/// Why a request to an editor program did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolError {
    /// The program did not start, went away, or said an answer that was not the protocol's.
    Stopped,
    /// The program did not answer in time.
    TimedOut,
}

/// What one tool of an editor program said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolAnswer {
    /// The text of the tool's answer, with pictures left out.
    pub text: String,
    /// Whether the tool itself reported an error.
    pub is_error: bool,
}

/// A running editor program in its `mcp` mode, with its tools.
pub struct ToolClient {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Value>,
    next_id: u64,
}

impl ToolClient {
    /// Starts `program` in its `mcp` mode with `roots` as the folders it may read and write,
    /// and does the protocol's handshake.
    pub fn start(program: &Path, roots: &[PathBuf]) -> Result<ToolClient, ToolError> {
        let mut command = Command::new(program);
        command.arg(MCP_MODE);
        for folder in roots {
            command.arg("--root").arg(folder);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|error| {
            tracing::warn!(%error, "could not start an editor program for its tools");
            ToolError::Stopped
        })?;
        let stdin = child.stdin.take().ok_or(ToolError::Stopped)?;
        let stdout = child.stdout.take().ok_or(ToolError::Stopped)?;
        let (sender, lines) = mpsc::channel::<Value>();
        if !start_reader(stdout, sender) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ToolError::Stopped);
        }
        let mut client = ToolClient {
            child,
            stdin: Some(stdin),
            lines,
            next_id: 1,
        };
        if let Err(error) = client.handshake() {
            client.end();
            return Err(error);
        }
        Ok(client)
    }

    /// Lists the tools the editor program offers, as the program lists them.
    pub fn list(&mut self) -> Result<Vec<Value>, ToolError> {
        let reply = self.request("tools/list", json!({}))?;
        let result = reply.get("result").ok_or(ToolError::Stopped)?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or(ToolError::Stopped)?;
        Ok(tools.clone())
    }

    /// Runs one tool of the editor program and gives what it said.
    pub fn call(&mut self, tool: &str, arguments: Value) -> Result<ToolAnswer, ToolError> {
        let arguments = if arguments.is_null() {
            json!({})
        } else {
            arguments
        };
        let reply = self.request(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        )?;
        if let Some(error) = reply.get("error") {
            let text = error
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Ok(ToolAnswer {
                text,
                is_error: true,
            });
        }
        let result = reply.get("result").ok_or(ToolError::Stopped)?;
        Ok(answer_of(result))
    }

    /// Ends the editor program.
    pub fn end(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Does the protocol's handshake: initialize, then the initialized notice.
    fn handshake(&mut self) -> Result<(), ToolError> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {
                    "name": "blank",
                    "version": env!("CARGO_PKG_VERSION"),
                },
            }),
        )?;
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
    }

    /// Sends one request and waits for its answer.
    fn request(&mut self, method: &str, params: Value) -> Result<Value, ToolError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;
        let deadline = Instant::now() + REQUEST_WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ToolError::TimedOut);
            }
            match self.lines.recv_timeout(left) {
                Ok(reply) => {
                    if reply.get("id").and_then(Value::as_u64) == Some(id) {
                        return Ok(reply);
                    }
                }
                Err(RecvTimeoutError::Timeout) => return Err(ToolError::TimedOut),
                Err(RecvTimeoutError::Disconnected) => return Err(ToolError::Stopped),
            }
        }
    }

    /// Sends one JSON-RPC message to the program.
    fn send(&mut self, message: &Value) -> Result<(), ToolError> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(ToolError::Stopped);
        };
        let line = serde_json::to_string(message).map_err(|_| ToolError::Stopped)?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|_| ToolError::Stopped)
    }
}

impl Drop for ToolClient {
    fn drop(&mut self) {
        self.end();
    }
}

/// Turns one `tools/call` result into the text the AI reads.
fn answer_of(result: &Value) -> ToolAnswer {
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut parts = Vec::new();
    if let Some(content) = result.get("content").and_then(Value::as_array) {
        for block in content {
            let block_type = block
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let picture = block_type == "image"
                || block
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .is_some_and(|mime| mime.starts_with("image/"));
            if picture {
                parts.push(PICTURE_NOTE.to_string());
            } else if let Some(text) = block.get("text").and_then(Value::as_str) {
                parts.push(text.to_string());
            } else {
                parts.push(OTHER_NOTE.to_string());
            }
        }
    } else if let Some(structured) = result.get("structuredContent") {
        parts.push(structured.to_string());
    } else if !result.is_null() {
        parts.push(result.to_string());
    }
    ToolAnswer {
        text: parts.join("\n"),
        is_error,
    }
}

/// Reads the program's standard output lines and sends the JSON messages to the client.
fn start_reader(stdout: ChildStdout, lines: Sender<Value>) -> bool {
    let spawned = thread::Builder::new()
        .name("blank-editor-tools-read".to_string())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            loop {
                line.clear();
                match read_line(&mut reader, &mut line, MAX_LINE_BYTES) {
                    Ok(ReadLine::Eof) => return,
                    Ok(ReadLine::Line) => {
                        if line.iter().all(|byte| byte.is_ascii_whitespace()) {
                            continue;
                        }
                        match serde_json::from_slice::<Value>(&line) {
                            Ok(message) => {
                                if lines.send(message).is_err() {
                                    return;
                                }
                            }
                            Err(error) => {
                                tracing::debug!(%error, "an editor program wrote a line that is not JSON");
                            }
                        }
                    }
                    Ok(ReadLine::TooLong) => {
                        tracing::debug!("an editor program wrote a line that is too long");
                    }
                    Err(error) => {
                        tracing::debug!(%error, "could not read an editor program's output");
                        return;
                    }
                }
            }
        });
    match spawned {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "could not start an editor program's reader");
            false
        }
    }
}

/// What reading one line of standard output ended as.
enum ReadLine {
    /// A whole line is in the buffer.
    Line,
    /// The line was over the limit and was consumed and dropped.
    TooLong,
    /// The program closed its standard output.
    Eof,
}

/// Reads up to and including a newline, holding at most `most` bytes. A longer line is
/// consumed to its newline and reported as [`ReadLine::TooLong`].
fn read_line(reader: &mut impl BufRead, out: &mut Vec<u8>, most: usize) -> io::Result<ReadLine> {
    let mut too_long = false;
    loop {
        let available = match reader.fill_buf() {
            Ok(available) => available,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if available.is_empty() {
            return Ok(if too_long {
                ReadLine::TooLong
            } else if out.is_empty() {
                ReadLine::Eof
            } else {
                ReadLine::Line
            });
        }
        let found = available.iter().position(|&byte| byte == b'\n');
        let take = found.map_or(available.len(), |at| at + 1);
        if !too_long {
            if out.len() + take <= most {
                out.extend_from_slice(&available[..take]);
            } else {
                too_long = true;
            }
        }
        reader.consume(take);
        if found.is_some() {
            return Ok(if too_long {
                ReadLine::TooLong
            } else {
                ReadLine::Line
            });
        }
    }
}
