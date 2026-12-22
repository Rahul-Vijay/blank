//! The line to Codex: running `codex app-server` and speaking its dialect of JSON-RPC over
//! standard input and output, one JSON object per line and without a `jsonrpc` field.

#![expect(dead_code, reason = "the model list starts the line in later commits")]

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStderr, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread::JoinHandle,
    time::Duration,
};

/// The name Blank gives Codex in its environment, so Codex's own logs and its model catalog
/// know which program is driving it.
const ORIGINATOR: &str = "Blank";

/// How long Codex gets to stop by itself after its input is closed, before it is killed.
const END_WAIT: Duration = Duration::from_secs(2);

/// How often the thread that watches Codex checks whether it has ended.
const WATCH_WAIT: Duration = Duration::from_millis(200);

/// The most characters of one line of Codex's error output kept in Blank's log.
const LOG_MOST: usize = 200;

/// A running `codex app-server` and the pipes that talk to it. Dropping it stops Codex,
/// politely at first and then firmly.
pub(crate) struct CodexWire {
    /// The child, shared so it can be killed while the watcher watches it.
    child: Arc<Mutex<Child>>,
    /// Where lines for Codex's standard input go. `None` once its input is closed.
    to_codex: Option<mpsc::Sender<String>>,
    /// Told once when Codex has ended and been collected.
    exited: Option<mpsc::Receiver<()>>,
    /// The threads that write to Codex, read from it and wait for it.
    threads: Vec<JoinHandle<()>>,
}

impl CodexWire {
    /// Starts `codex app-server` from `program`, in `folder` when given, and keeps its
    /// output off the screen. Codex's error output is logged, shortened. Blocks only while
    /// the program starts.
    pub(crate) fn start(program: &Path, folder: Option<&Path>) -> std::io::Result<CodexWire> {
        let mut command = Command::new(program);
        command.args(["app-server", "-c", "thread_unload_delay_secs=0"]);
        if let Some(folder) = folder {
            command.current_dir(folder);
        }
        command.env("CODEX_INTERNAL_ORIGINATOR_OVERRIDE", ORIGINATOR);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::other("Codex's pipes could not be opened."));
        };
        let (to_codex, from_codex) = mpsc::channel::<String>();
        let writer = std::thread::spawn(move || write_loop(stdin, from_codex));
        drop(std::thread::spawn(move || stderr_loop(stderr)));
        let child = Arc::new(Mutex::new(child));
        let (exit_tx, exited) = mpsc::channel::<()>();
        let waiter = {
            let child = Arc::clone(&child);
            std::thread::spawn(move || watch_loop(child, exit_tx))
        };
        // Read Codex's answers to their end so that a full pipe never stops it.
        let reader = std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                match reader.read_until(b'\n', &mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        });
        Ok(CodexWire {
            child,
            to_codex: Some(to_codex),
            exited: Some(exited),
            threads: vec![writer, reader, waiter],
        })
    }
}

/// Writes lines to Codex's standard input until the line closes or Codex stops reading.
fn write_loop(mut stdin: ChildStdin, lines: mpsc::Receiver<String>) {
    for line in lines {
        if stdin.write_all(line.as_bytes()).is_err() {
            break;
        }
        if stdin.flush().is_err() {
            break;
        }
    }
}

/// Reads Codex's error output to its end and logs each line, shortened.
fn stderr_loop(stderr: ChildStderr) {
    let mut reader = BufReader::new(stderr);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        eprintln!("codex: {}", shortened(line, LOG_MOST));
    }
}

/// `line` cut to at most `most` characters, marked with three dots when it was cut.
fn shortened(line: &str, most: usize) -> String {
    match line.char_indices().nth(most) {
        Some((at, _)) => format!("{}...", &line[..at]),
        None => line.to_string(),
    }
}

/// Waits for Codex to end and tells `exited` once it has.
fn watch_loop(child: Arc<Mutex<Child>>, exited: mpsc::Sender<()>) {
    loop {
        let status = lock(&child).try_wait();
        match status {
            Ok(Some(_)) => {
                let _ = exited.send(());
                break;
            }
            Ok(None) => std::thread::sleep(WATCH_WAIT),
            Err(_) => break,
        }
    }
}

/// Locks `mutex`, even when a thread that held it broke down.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl Drop for CodexWire {
    fn drop(&mut self) {
        // Close Codex's input so it can stop by itself.
        self.to_codex.take();
        let ended = self
            .exited
            .take()
            .is_some_and(|exited| exited.recv_timeout(END_WAIT).is_ok());
        if !ended {
            let mut child = lock(&self.child);
            if let Ok(None) = child.try_wait() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}
