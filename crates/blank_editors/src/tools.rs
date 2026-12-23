//! Talking to an editor program's `mcp` mode: its tools, over standard input and output.
//!
//! The program is started with the folders it may read and write, and speaks one JSON-RPC
//! message per line. Every wait has a time limit, its error output is drained and logged
//! shortened, and it is ended when its client is dropped.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use blank_editor_wire::MCP_MODE;
use serde_json::{Value, json};

/// How long one request to an editor program may take.
const REQUEST_WAIT: Duration = Duration::from_secs(30);

/// How long a program gets to end by itself after its standard input closes.
const CLOSE_GRACE: Duration = Duration::from_secs(1);

/// How long a program gets to end after it was ended firmly.
const KILL_WAIT: Duration = Duration::from_secs(2);

/// How often a started program is checked for having ended while it is ended.
const END_STEP: Duration = Duration::from_millis(10);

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
    child: Mutex<Option<Child>>,
    writer: Mutex<Option<Sender<Vec<u8>>>>,
    receiver: Receiver<Value>,
    next_id: AtomicU64,
    op: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl ToolClient {
    /// Starts `program` in its `mcp` mode with `roots` as the folders it may read and write,
    /// and does the protocol's handshake. Every wait has a time limit.
    pub fn start(program: &Path, roots: &[PathBuf]) -> Result<ToolClient, ToolError> {
        let client = ToolClient::launch(program, roots)?;
        if let Err(error) = client.handshake() {
            client.end();
            return Err(error);
        }
        Ok(client)
    }

    /// Lists the tools the editor program offers, as the program lists them.
    pub fn list(&self) -> Result<Vec<Value>, ToolError> {
        let reply = self.request("tools/list", json!({}))?;
        let result = reply.get("result").ok_or(ToolError::Stopped)?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or(ToolError::Stopped)?;
        Ok(tools.clone())
    }

    /// Runs one tool of the editor program and gives what it said.
    pub fn call(&self, tool: &str, arguments: Value) -> Result<ToolAnswer, ToolError> {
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

    /// Ends the editor program: closes its standard input, waits a moment for it to end by
    /// itself, then ends it firmly. It is safe to call more than once.
    pub fn end(&self) {
        // Dropping the sender closes the program's standard input.
        let _ = lock(&self.writer).take();
        if self.wait_exit(CLOSE_GRACE) {
            return;
        }
        {
            let mut child = lock(&self.child);
            let Some(running) = child.as_mut() else {
                return;
            };
            let _ = running.kill();
        }
        if self.wait_exit(KILL_WAIT) {
            return;
        }
        let mut child = lock(&self.child);
        if let Some(mut last) = child.take() {
            let _ = last.kill();
            let _ = last.wait();
        }
    }

    /// Launches the program and starts draining its output and error output.
    fn launch(program: &Path, roots: &[PathBuf]) -> Result<ToolClient, ToolError> {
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
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let (lines, receiver) = mpsc::channel::<Value>();
        let (writer, messages) = mpsc::channel::<Vec<u8>>();
        let started = match (stdin, stdout) {
            (Some(stdin), Some(stdout)) => {
                start_writer(stdin, messages) && start_reader(stdout, lines)
            }
            _ => false,
        };
        if !started {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ToolError::Stopped);
        }
        Ok(ToolClient {
            child: Mutex::new(Some(child)),
            writer: Mutex::new(Some(writer)),
            receiver,
            next_id: AtomicU64::new(1),
            op: Mutex::new(()),
        })
    }

    /// Does the protocol's handshake: initialize, then the initialized notice.
    fn handshake(&self) -> Result<(), ToolError> {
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

    /// Sends one request and waits for its answer, within [`REQUEST_WAIT`].
    fn request(&self, method: &str, params: Value) -> Result<Value, ToolError> {
        let _one_at_a_time = lock(&self.op);
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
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
            match self.receiver.recv_timeout(left) {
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
    fn send(&self, message: &Value) -> Result<(), ToolError> {
        let line = serde_json::to_vec(message).map_err(|_| ToolError::Stopped)?;
        let writer = lock(&self.writer);
        let Some(writer) = writer.as_ref() else {
            return Err(ToolError::Stopped);
        };
        writer.send(line).map_err(|_| ToolError::Stopped)
    }

    /// Waits up to `wait` for the program to end, reaping it when it does.
    fn wait_exit(&self, wait: Duration) -> bool {
        let deadline = Instant::now() + wait;
        loop {
            {
                let mut child = lock(&self.child);
                let Some(running) = child.as_mut() else {
                    return true;
                };
                match running.try_wait() {
                    Ok(Some(_)) => {
                        *child = None;
                        return true;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(%error, "could not watch an editor program");
                        return false;
                    }
                }
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(END_STEP);
        }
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

/// Sends queued messages to the program's standard input on a thread of its own. Dropping
/// the sending side closes the program's standard input.
fn start_writer(mut stdin: ChildStdin, messages: Receiver<Vec<u8>>) -> bool {
    let spawned = thread::Builder::new()
        .name("blank-editor-tools-write".to_string())
        .spawn(move || {
            while let Ok(mut line) = messages.recv() {
                line.push(b'\n');
                if stdin.write_all(&line).and_then(|_| stdin.flush()).is_err() {
                    break;
                }
            }
        });
    match spawned {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "could not start an editor program's writer");
            false
        }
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
