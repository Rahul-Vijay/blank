//! Talking to an editor program's `mcp` mode: its tools, over standard input and output.
//!
//! The program is started with the folders it may read and write, and speaks one JSON-RPC
//! message per line.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use blank_editor_wire::MCP_MODE;
use serde_json::{Value, json};

/// Why a request to an editor program did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolError {
    /// The program did not start, went away, or said an answer that was not the protocol's.
    Stopped,
}

/// A running editor program in its `mcp` mode, with its tools.
pub struct ToolClient {
    child: Child,
    stdin: Option<ChildStdin>,
    reader: BufReader<ChildStdout>,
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
        let mut client = ToolClient {
            child,
            stdin: Some(stdin),
            reader: BufReader::new(stdout),
            next_id: 1,
        };
        if let Err(error) = client.handshake() {
            client.end();
            return Err(error);
        }
        Ok(client)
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
        loop {
            let mut line = String::new();
            let read = self
                .reader
                .read_line(&mut line)
                .map_err(|_| ToolError::Stopped)?;
            if read == 0 {
                return Err(ToolError::Stopped);
            }
            if line.trim().is_empty() {
                continue;
            }
            let Ok(reply) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if reply.get("id").and_then(Value::as_u64) == Some(id) {
                return Ok(reply);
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
