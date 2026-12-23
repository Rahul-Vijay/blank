//! Starting an editor program, talking to it and keeping the file safe.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::io::{ErrorKind, Read};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};

use blank_core::APP_ID;
use blank_editor_wire::{
    EDIT_MODE, FileKind, PORT_ENV, SECRET_ENV, ToBlank, ToEditor, WIRE_VERSION, read_from_editor,
    write_to_editor,
};

/// What the window tells a session to open and how the editor's area looks.
#[derive(Clone, Debug)]
pub struct OpenOptions {
    /// The editor program to start.
    pub program: PathBuf,
    /// The file to open in it.
    pub file: PathBuf,
    /// The area's width in points.
    pub width: f32,
    /// The area's height in points.
    pub height: f32,
    /// The screen's scale.
    pub scale: f32,
    /// Whether the screen is dark.
    pub dark: bool,
}

/// Why an editor program was turned away after it connected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The program speaks a different version of the wire than Blank.
    WireVersion {
        /// The version the program said it speaks.
        program: u32,
        /// The version Blank speaks.
        expected: u32,
    },
    /// The program edits another kind of file than the one to open.
    Kind {
        /// The kind the program said it edits.
        program: FileKind,
        /// The kind of the file to open.
        expected: FileKind,
    },
}

/// How opening a file or a running session ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The program said it closed after Blank asked it to, and ended.
    Closed,
    /// The program went away by itself. `output` is the last lines it wrote to error
    /// output, shortened.
    WentAway {
        /// The program's exit code, when there was one.
        code: Option<i32>,
        /// The shortened last lines of its error output.
        output: String,
    },
    /// The program did not connect before the time limit. `output` is the last lines it
    /// wrote to error output, shortened.
    NeverConnected {
        /// The program's exit code, when there was one.
        code: Option<i32>,
        /// The shortened last lines of its error output.
        output: String,
    },
    /// The program connected but speaks another wire version or edits another kind.
    Refused(Refusal),
    /// The program could not be started.
    NotStarted(String),
    /// The file's ending names no kind of file Blank has an editor for.
    UnsupportedFile,
}

/// What a session tells the window, in order. It ends with [`Event::Ended`].
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A message from the editor program other than its first hello and its closed notice.
    Message(ToBlank),
    /// The session ended, and nothing more will come.
    Ended(Ending),
}

/// Where a session's [`Event`]s arrive, in order, for a window to await without polling.
pub struct Events {
    queue: Arc<EventQueue>,
}

/// One wait for the next event of a session.
pub struct Recv<'a> {
    queue: &'a EventQueue,
}

/// The sending side of an [`Events`], held by a session's threads.
pub struct EventSender {
    queue: Arc<EventQueue>,
}

struct EventQueue {
    state: Mutex<QueueState>,
}

struct QueueState {
    events: VecDeque<Event>,
    closed: bool,
    waker: Option<Waker>,
}

impl Events {
    /// Makes a sender and the events it sends to.
    pub fn pair() -> (EventSender, Events) {
        let queue = Arc::new(EventQueue {
            state: Mutex::new(QueueState {
                events: VecDeque::new(),
                closed: false,
                waker: None,
            }),
        });
        (
            EventSender {
                queue: queue.clone(),
            },
            Events { queue },
        )
    }

    /// Waits for the next event. Gives `None` after the session ended and sent
    /// [`Event::Ended`].
    pub fn recv(&mut self) -> Recv<'_> {
        Recv { queue: &self.queue }
    }
}

impl EventSender {
    /// Hands an event to the window in order and wakes it if it is waiting.
    pub fn send(&self, event: Event) {
        let waker = {
            let mut state = lock(&self.queue.state);
            if state.closed {
                return;
            }
            state.events.push_back(event);
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Marks the events finished after everything already sent, and wakes the window.
    pub fn close(&self) {
        let waker = {
            let mut state = lock(&self.queue.state);
            state.closed = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl Future for Recv<'_> {
    type Output = Option<Event>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let mut state = lock(&this.queue.state);
        if let Some(event) = state.events.pop_front() {
            return Poll::Ready(Some(event));
        }
        if state.closed {
            return Poll::Ready(None);
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where a copy of `file` as it is now is kept until a session reports a save.
pub fn kept_path(file: &Path) -> Option<PathBuf> {
    let full = fs::canonicalize(file).unwrap_or_else(|_| {
        if file.is_absolute() {
            file.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|folder| folder.join(file))
                .unwrap_or_else(|_| file.to_path_buf())
        }
    });
    let name = full.file_name()?.to_os_string();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in full.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let folder = app_data_folder()?
        .join(APP_ID)
        .join("editors")
        .join("kept")
        .join(format!("{hash:016x}"));
    Some(folder.join(name))
}

/// Copies `file` to its kept place. Gives the copy's path, or `None` when it could not
/// be made and the file should still be opened.
pub fn keep_copy(file: &Path) -> Option<PathBuf> {
    let kept = kept_path(file)?;
    let parent = kept.parent()?;
    if let Err(error) = fs::create_dir_all(parent) {
        tracing::warn!(%error, "could not make the folder for a file's kept copy");
        return None;
    }
    let temp = parent.join(format!(
        ".{}-{:016x}.tmp",
        std::process::id(),
        rand::random::<u64>()
    ));
    match fs::copy(file, &temp).and_then(|_| fs::rename(&temp, &kept)) {
        Ok(()) => Some(kept),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            tracing::warn!(%error, "could not keep a copy of a file before opening it");
            None
        }
    }
}

/// Removes a kept copy that a session made and that no save kept.
pub fn discard_copy(kept: &Path) {
    if let Err(error) = fs::remove_file(kept)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "could not remove a file's kept copy");
    }
}

/// The computer's folder for app data, following the same rule as `blank`'s store.
fn app_data_folder() -> Option<PathBuf> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        non_empty_var("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    }
    #[cfg(target_os = "windows")]
    {
        non_empty_var("APPDATA").map(PathBuf::from)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    {
        let xdg = non_empty_var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute());
        xdg.or_else(|| non_empty_var("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    }
}

fn non_empty_var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// What a session's threads tell each other and whoever waits for its ending.
pub struct Signals {
    state: Mutex<SignalsState>,
    changed: Condvar,
}

#[derive(Default)]
struct SignalsState {
    closed_said: bool,
    exit: Option<Option<i32>>,
    connection_lost: bool,
    done: bool,
}

impl Signals {
    /// Fresh signals: the program is running, has not closed and has not ended.
    pub fn new() -> Arc<Signals> {
        Arc::new(Signals {
            state: Mutex::new(SignalsState::default()),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, SignalsState> {
        lock(&self.state)
    }

    /// Whether the program said it closed.
    pub fn closed_said(&self) -> bool {
        self.lock().closed_said
    }

    /// Remember that the program said it closed.
    pub fn mark_closed(&self) {
        self.update(|state| state.closed_said = true);
    }

    /// Whether the connection to the program was lost.
    pub fn connection_lost(&self) -> bool {
        self.lock().connection_lost
    }

    /// Remember that the connection to the program was lost.
    pub fn mark_connection_lost(&self) {
        self.update(|state| state.connection_lost = true);
    }

    /// The program's exit code once it ended, or `None` while it still runs.
    pub fn exit(&self) -> Option<Option<i32>> {
        self.lock().exit
    }

    /// Whether the session's ending was handed to the window.
    pub fn is_done(&self) -> bool {
        self.lock().done
    }

    /// Remember that the session's ending was handed to the window.
    pub fn finish(&self) {
        self.update(|state| state.done = true);
    }

    /// Waits until the session's ending was handed to the window.
    pub fn wait_done(&self) {
        let mut state = self.lock();
        while !state.done {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn update(&self, change: impl FnOnce(&mut SignalsState)) {
        let mut state = self.lock();
        change(&mut state);
        self.changed.notify_all();
    }

    fn wait_until<T>(
        &self,
        deadline: Instant,
        mut ready: impl FnMut(&SignalsState) -> Option<T>,
    ) -> Option<T> {
        let mut state = self.lock();
        loop {
            if let Some(value) = ready(&state) {
                return Some(value);
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let remained = deadline.saturating_duration_since(now);
            let (next, _) = self
                .changed
                .wait_timeout(state, remained)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = next;
        }
    }
}

/// How often a started program is checked for having ended.
const PROCESS_STEP: Duration = Duration::from_millis(10);

/// A started editor program, watched until it ends and asked firmly to end when needed.
pub struct Process {
    kill: AtomicBool,
    signals: Arc<Signals>,
}

impl Process {
    /// Starts watching `child` on a thread of its own. Gives `None` when no thread could
    /// be started, after ending the child.
    pub fn start(child: Child, signals: Arc<Signals>) -> Option<Arc<Process>> {
        let process = Arc::new(Process {
            kill: AtomicBool::new(false),
            signals,
        });
        let slot = Arc::new(Mutex::new(Some(child)));
        let watched_slot = slot.clone();
        let watched_process = process.clone();
        let spawned = thread::Builder::new()
            .name("blank-editor-process".to_string())
            .spawn(move || watch_child(watched_slot, watched_process));
        if spawned.is_err() {
            let child = lock(&slot).take();
            if let Some(mut child) = child {
                let _ = child.kill();
                let _ = child.wait();
            }
            return None;
        }
        Some(process)
    }

    /// Asks the program to end, now rather than after its save.
    pub fn kill(&self) {
        self.kill.store(true, Ordering::SeqCst);
    }

    /// The program's exit code when it has ended, or `None` while it still runs.
    pub fn exited(&self) -> Option<Option<i32>> {
        self.signals.exit()
    }

    /// Waits up to `wait` for the program to end, giving its exit code when it does.
    pub fn wait_exit(&self, wait: Duration) -> Option<Option<i32>> {
        let deadline = Instant::now() + wait;
        self.signals.wait_until(deadline, |state| state.exit)
    }
}

fn watch_child(slot: Arc<Mutex<Option<Child>>>, process: Arc<Process>) {
    let Some(mut child) = lock(&slot).take() else {
        return;
    };
    let mut killed = false;
    loop {
        if process.kill.load(Ordering::SeqCst) && !killed {
            let _ = child.kill();
            killed = true;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code();
                drop(child);
                process.signals.update(|state| state.exit = Some(code));
                return;
            }
            Ok(None) => thread::sleep(PROCESS_STEP),
            Err(error) => {
                tracing::warn!(%error, "could not watch an editor program");
                drop(child);
                process.signals.update(|state| state.exit = Some(None));
                return;
            }
        }
    }
}

/// What an editor program writes to its standard output and error output: the last lines
/// of its error output for the ending, and how many readers are still draining its pipes.
pub struct Output {
    tail: Mutex<VecDeque<String>>,
    readers: Mutex<usize>,
    readers_done: Condvar,
}

impl Output {
    /// Makes a place for `readers` output pipes to drain into.
    pub fn new(readers: usize) -> Arc<Output> {
        Arc::new(Output {
            tail: Mutex::new(VecDeque::new()),
            readers: Mutex::new(readers),
            readers_done: Condvar::new(),
        })
    }

    /// Waits up to `wait` for the output pipes to close and their readers to finish.
    pub fn wait(&self, wait: Duration) {
        let deadline = Instant::now() + wait;
        let mut readers = lock(&self.readers);
        while *readers > 0 {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remained = deadline.saturating_duration_since(now);
            let (next, _) = self
                .readers_done
                .wait_timeout(readers, remained)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            readers = next;
        }
    }

    /// The last lines of error output, shortened, joined by newlines.
    pub fn tail_text(&self) -> String {
        let tail = lock(&self.tail);
        tail.iter().cloned().collect::<Vec<_>>().join("\n")
    }

    fn reader_done(&self) {
        let mut readers = lock(&self.readers);
        *readers = readers.saturating_sub(1);
        if *readers == 0 {
            self.readers_done.notify_all();
        }
    }

    fn push_error(&self, line: String) {
        let mut tail = lock(&self.tail);
        tail.push_back(line);
        while tail.len() > TAIL_LINES {
            tail.pop_front();
        }
    }
}

/// How many lines of an editor program's error output are kept for its ending.
const TAIL_LINES: usize = 6;

/// How many characters of one output line are kept or logged.
const LINE_CHARS: usize = 200;

/// The most bytes of one output line are held while waiting for its newline.
const LINE_BYTES: usize = 1024;

/// Starts draining one of an editor program's output pipes on a thread of its own, so the
/// program can never block on a full pipe.
pub fn start_output(pipe: impl Read + Send + 'static, is_error: bool, output: Arc<Output>) {
    let reader_output = output.clone();
    let name = if is_error {
        "blank-editor-err"
    } else {
        "blank-editor-out"
    };
    let spawned = thread::Builder::new()
        .name(name.to_string())
        .spawn(move || read_output(pipe, is_error, reader_output));
    if spawned.is_err() {
        output.reader_done();
    }
}

fn read_output(mut pipe: impl Read, is_error: bool, output: Arc<Output>) {
    let mut line = Vec::new();
    let mut cut = false;
    let mut buffer = [0u8; 4096];
    loop {
        match pipe.read(&mut buffer) {
            Ok(0) => {
                flush_line(&mut line, &mut cut, is_error, &output);
                break;
            }
            Ok(count) => {
                for &byte in &buffer[..count] {
                    if byte == b'\n' {
                        flush_line(&mut line, &mut cut, is_error, &output);
                    } else if byte != b'\r' {
                        if line.len() < LINE_BYTES {
                            line.push(byte);
                        } else {
                            cut = true;
                        }
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                tracing::debug!(%error, "could not read an editor program's output");
                flush_line(&mut line, &mut cut, is_error, &output);
                break;
            }
        }
    }
    output.reader_done();
}

fn flush_line(line: &mut Vec<u8>, cut: &mut bool, is_error: bool, output: &Output) {
    if line.is_empty() && !*cut {
        return;
    }
    let raw = String::from_utf8_lossy(line);
    let mut text: String = raw.chars().take(LINE_CHARS).collect();
    if *cut || raw.chars().count() > LINE_CHARS {
        text.push_str("...");
    }
    line.clear();
    *cut = false;
    let stream = if is_error { "error" } else { "output" };
    tracing::debug!(stream, line = %text, "an editor program wrote a line");
    if is_error {
        output.push_error(text);
    }
}

/// What the window and the session's threads share: what to send, what is happening and
/// who is ending the session.
pub struct Control {
    pub outbound: Mutex<Outbound>,
    pub outbound_cv: Condvar,
    pub events: EventSender,
    pub process: Arc<Process>,
    pub output: Arc<Output>,
    pub socket: TcpStream,
    pub kept: Option<PathBuf>,
    pub saved: AtomicBool,
    pub close_asked: AtomicBool,
    pub signals: Arc<Signals>,
    pub finish_claimed: AtomicBool,
}

pub struct Outbound {
    pub queue: VecDeque<ToEditor>,
    pub sealed: bool,
}

impl Control {
    /// Makes the shared state of one session.
    pub fn new(
        events: EventSender,
        process: Arc<Process>,
        output: Arc<Output>,
        socket: TcpStream,
        kept: Option<PathBuf>,
        signals: Arc<Signals>,
    ) -> Arc<Control> {
        Arc::new(Control {
            outbound: Mutex::new(Outbound {
                queue: VecDeque::new(),
                sealed: false,
            }),
            outbound_cv: Condvar::new(),
            events,
            process,
            output,
            socket,
            kept,
            saved: AtomicBool::new(false),
            close_asked: AtomicBool::new(false),
            signals,
            finish_claimed: AtomicBool::new(false),
        })
    }

    /// Queues a message for the editor without waiting for the connection. A pointer move
    /// may replace the pointer move already waiting at the end of the queue; every other
    /// message is kept in order. Gives `false` when no more messages can be sent.
    pub fn push(&self, message: ToEditor) -> bool {
        if matches!(&message, ToEditor::Close) {
            self.close_asked.store(true, Ordering::SeqCst);
        }
        let mut outbound = lock(&self.outbound);
        if outbound.sealed {
            return false;
        }
        if matches!(&message, ToEditor::PointerMoved { .. })
            && matches!(outbound.queue.back(), Some(ToEditor::PointerMoved { .. }))
        {
            outbound.queue.pop_back();
        }
        outbound.queue.push_back(message);
        drop(outbound);
        self.outbound_cv.notify_one();
        true
    }

    /// Sends nothing more. Messages already waiting are sent in order unless `drop_queued`.
    pub fn seal_outbound(&self, drop_queued: bool) {
        let mut outbound = lock(&self.outbound);
        outbound.sealed = true;
        if drop_queued {
            outbound.queue.clear();
        }
        drop(outbound);
        self.outbound_cv.notify_all();
    }

    /// Claims the one ending of this session; `false` when someone else already claimed it.
    pub fn claim_finish(&self) -> bool {
        !self.finish_claimed.swap(true, Ordering::SeqCst)
    }
}

/// Starts sending queued messages to the editor on a thread of its own.
pub fn start_writer(write_stream: TcpStream, control: Arc<Control>) -> bool {
    let writer_control = control.clone();
    let spawned = thread::Builder::new()
        .name("blank-editor-writer".to_string())
        .spawn(move || write_loop(write_stream, &writer_control));
    if spawned.is_err() {
        let _ = control.socket.shutdown(Shutdown::Both);
        return false;
    }
    true
}

fn write_loop(mut stream: TcpStream, control: &Control) {
    loop {
        let message = {
            let mut outbound = lock(&control.outbound);
            loop {
                if let Some(message) = outbound.queue.pop_front() {
                    break Some(message);
                }
                if outbound.sealed {
                    break None;
                }
                outbound = control
                    .outbound_cv
                    .wait(outbound)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        let Some(message) = message else {
            let _ = stream.shutdown(Shutdown::Write);
            return;
        };
        if write_to_editor(&mut stream, &message).is_err() {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
    }
}

/// How long a program gets to end by itself after its connection is gone.
const DISCONNECT_GRACE: Duration = Duration::from_secs(1);

/// How long a program gets to end after it was ended firmly.
const KILL_WAIT: Duration = Duration::from_secs(2);

/// How long the output readers get to finish after the program ended.
const OUTPUT_GRACE: Duration = Duration::from_millis(200);

/// Starts reading the editor's messages on a thread of its own.
pub fn start_reader(stream: TcpStream, control: Arc<Control>) -> bool {
    let reader_control = control.clone();
    let spawned = thread::Builder::new()
        .name("blank-editor-reader".to_string())
        .spawn(move || read_loop(stream, &reader_control));
    if spawned.is_err() {
        let _ = control.socket.shutdown(Shutdown::Both);
        return false;
    }
    true
}

fn read_loop(mut stream: TcpStream, control: &Control) {
    loop {
        match read_from_editor(&mut stream) {
            Ok(ToBlank::Hello { .. }) => {
                tracing::debug!("an editor program sent hello again");
            }
            Ok(ToBlank::Saved) => {
                control.saved.store(true, Ordering::SeqCst);
                control.events.send(Event::Message(ToBlank::Saved));
            }
            Ok(ToBlank::Closed) => control.signals.mark_closed(),
            Ok(message) => control.events.send(Event::Message(message)),
            Err(error) => {
                tracing::debug!(%error, "an editor connection ended");
                break;
            }
        }
    }
    control.signals.mark_connection_lost();
    if control.claim_finish() {
        finish_went_away(control);
    }
}

/// Ends a session whose connection went away without Blank asking it to close.
fn finish_went_away(control: &Control) {
    let _ = control.socket.shutdown(Shutdown::Both);
    control.seal_outbound(true);
    let code = match control.process.wait_exit(DISCONNECT_GRACE) {
        Some(code) => code,
        None => kill_and_wait(&control.process),
    };
    control.output.wait(OUTPUT_GRACE);
    let output = control.output.tail_text();
    let ending = if control.close_asked.load(Ordering::SeqCst) && control.signals.closed_said() {
        Ending::Closed
    } else {
        Ending::WentAway { code, output }
    };
    complete(control, ending);
}

/// Ends the program now and gives its exit code, if it had one.
fn kill_and_wait(process: &Process) -> Option<i32> {
    if let Some(code) = process.exited() {
        return code;
    }
    process.kill();
    process.wait_exit(KILL_WAIT).flatten()
}

/// Finishes a session once: drops the kept copy when no save came, closes the window's
/// events and marks the session done.
fn complete(control: &Control, ending: Ending) {
    if !control.saved.load(Ordering::SeqCst)
        && let Some(kept) = &control.kept
    {
        discard_copy(kept);
    }
    let _ = control.socket.shutdown(Shutdown::Both);
    control.seal_outbound(true);
    control.events.send(Event::Ended(ending));
    control.events.close();
    control.signals.finish();
}

/// How long a program gets to save, say it closed and end after Blank asks it to close.
const CLOSE_WAIT: Duration = Duration::from_secs(5);

/// One open file in an editor program, talked to over a connection on this computer.
pub struct Session {
    control: Arc<Control>,
}

impl Session {
    /// Starts `options.program`, connects to it, keeps a copy of the file, and asks it to
    /// open the file. Gives the session and where its events arrive, or how the attempt
    /// ended before the file was opened.
    pub fn open(options: OpenOptions) -> Result<(Session, Events), Ending> {
        let Started {
            listener,
            secret,
            kind,
            process,
            output,
            signals,
        } = start_program(&options)?;
        let stream = match connect(listener, &secret, kind, &process) {
            Ok(stream) => stream,
            Err(failure) => return Err(fail_start(failure, &process, &output)),
        };
        let Ok(write_stream) = stream.try_clone() else {
            let _ = stream.shutdown(Shutdown::Both);
            kill_and_wait(&process);
            return Err(Ending::NotStarted(
                "could not share the editor connection".to_string(),
            ));
        };
        let Ok(socket) = stream.try_clone() else {
            let _ = write_stream.shutdown(Shutdown::Both);
            kill_and_wait(&process);
            return Err(Ending::NotStarted(
                "could not share the editor connection".to_string(),
            ));
        };
        let kept = keep_copy(&options.file);
        let (sender, events) = Events::pair();
        let control = Control::new(sender, process, output, socket, kept, signals);
        control.push(ToEditor::Open {
            path: options.file.to_string_lossy().into_owned(),
            width: options.width,
            height: options.height,
            scale: options.scale,
            dark: options.dark,
        });
        if !start_writer(write_stream, control.clone()) || !start_reader(stream, control.clone()) {
            control.seal_outbound(true);
            let _ = control.socket.shutdown(Shutdown::Both);
            kill_and_wait(&control.process);
            if let Some(kept) = &control.kept {
                discard_copy(kept);
            }
            control.output.wait(OUTPUT_GRACE);
            return Err(Ending::NotStarted(
                "could not start the editor's threads".to_string(),
            ));
        }
        Ok((Session { control }, events))
    }

    /// Queues a message for the editor and returns at once. Mouse moves may be merged;
    /// every other message is sent in order. Gives `false` when the session has ended.
    pub fn send(&self, message: ToEditor) -> bool {
        self.control.push(message)
    }

    /// Asks the editor to save and close, waits for it to say it closed and end, and ends
    /// it firmly after the time limit. Consumes the session.
    pub fn close(self) {
        let control = self.control.clone();
        if control.claim_finish() {
            requested_shutdown(&control);
        } else {
            control.signals.wait_done();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let control = self.control.clone();
        if control.signals.is_done() {
            return;
        }
        let runner = control.clone();
        let spawned = thread::Builder::new()
            .name("blank-editor-stop".to_string())
            .spawn(move || {
                if runner.claim_finish() {
                    requested_shutdown(&runner);
                }
            });
        if spawned.is_err() {
            tracing::warn!("could not start the thread that closes an editor");
            if control.claim_finish() {
                requested_shutdown(&control);
            }
        }
    }
}

fn requested_shutdown(control: &Control) {
    control.close_asked.store(true, Ordering::SeqCst);
    control.push(ToEditor::Close);
    control.seal_outbound(false);
    let deadline = Instant::now() + CLOSE_WAIT;
    let _ = control.signals.wait_until(deadline, |state| {
        ((state.closed_said && state.exit.is_some()) || state.connection_lost).then_some(())
    });
    if control.process.exited().is_none() {
        if control.signals.connection_lost() {
            let _ = control.process.wait_exit(Duration::from_millis(300));
        }
        if control.process.exited().is_none() {
            control.process.kill();
            let _ = control.process.wait_exit(KILL_WAIT);
        }
    }
    let code = control.process.exited().flatten();
    control.output.wait(OUTPUT_GRACE);
    let output = control.output.tail_text();
    let ending = if control.signals.closed_said() {
        Ending::Closed
    } else {
        Ending::WentAway { code, output }
    };
    complete(control, ending);
}

/// What a connection that arrived at a session turned out to be.
pub enum Handshake {
    /// It sent the right secret, wire version and kind; here is the connection.
    Accepted(TcpStream),
    /// It spoke another wire version or edits another kind of file.
    Refused(Refusal),
}

/// Reads the first message on a connection that just arrived. Sends [`Handshake::Accepted`]
/// or [`Handshake::Refused`] for the listener to act on; a wrong secret or a first message
/// that is not hello is dropped quietly and nothing is sent.
pub fn handshake(
    mut stream: TcpStream,
    secret: &str,
    kind: FileKind,
    wait: Duration,
    results: mpsc::Sender<Handshake>,
) {
    if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(wait)).is_err() {
        return;
    }
    let _ = stream.set_nodelay(true);
    match read_from_editor(&mut stream) {
        Ok(ToBlank::Hello {
            secret: sent,
            wire_version,
            kind: sent_kind,
            version,
        }) => {
            if sent.as_str() != secret {
                tracing::debug!("an editor connection gave the wrong secret");
                return;
            }
            if wire_version != WIRE_VERSION {
                let _ = results.send(Handshake::Refused(Refusal::WireVersion {
                    program: wire_version,
                    expected: WIRE_VERSION,
                }));
                return;
            }
            if sent_kind != kind {
                let _ = results.send(Handshake::Refused(Refusal::Kind {
                    program: sent_kind,
                    expected: kind,
                }));
                return;
            }
            if stream.set_read_timeout(None).is_err() {
                return;
            }
            tracing::debug!(%version, "an editor connected");
            let _ = results.send(Handshake::Accepted(stream));
        }
        Ok(_) => tracing::debug!("an editor connection did not start with hello"),
        Err(error) => tracing::debug!(%error, "an editor connection failed before hello"),
    }
}

/// How long an editor program gets to connect and say hello after it starts.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// How long a connection that arrived gets to send its hello.
const HELLO_WAIT: Duration = Duration::from_secs(2);

/// How long accepting waits between checks for an arrival or the program's end.
const ACCEPT_STEP: Duration = Duration::from_millis(5);

/// Why starting a session did not get as far as a connection.
pub enum StartFailure {
    /// The program connected but speaks another wire version or edits another kind.
    Refused(Refusal),
    /// The program did not connect before the time limit or ended before it did.
    NeverConnected,
    /// The listener could not be made ready.
    NotStarted(String),
}

/// Accepts connections until one sends the right secret first and a matching wire version
/// and file kind, within [`CONNECT_WAIT`], then stops listening.
pub fn connect(
    listener: TcpListener,
    secret: &str,
    kind: FileKind,
    process: &Process,
) -> Result<TcpStream, StartFailure> {
    listener
        .set_nonblocking(true)
        .map_err(|error| StartFailure::NotStarted(error.to_string()))?;
    let deadline = Instant::now() + CONNECT_WAIT;
    let (sender, results) = mpsc::channel::<Handshake>();
    loop {
        if let Ok(result) = results.try_recv() {
            match result {
                Handshake::Accepted(stream) => return Ok(ready_stream(stream)),
                Handshake::Refused(refusal) => return Err(StartFailure::Refused(refusal)),
            }
        }
        if process.exited().is_some() {
            return match results.recv_timeout(Duration::from_millis(50)) {
                Ok(Handshake::Accepted(stream)) => Ok(ready_stream(stream)),
                Ok(Handshake::Refused(refusal)) => Err(StartFailure::Refused(refusal)),
                Err(_) => Err(StartFailure::NeverConnected),
            };
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(StartFailure::NeverConnected);
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let wait = deadline
                    .saturating_duration_since(Instant::now())
                    .min(HELLO_WAIT);
                let sender = sender.clone();
                let secret = secret.to_string();
                let _ = thread::Builder::new()
                    .name("blank-editor-hello".to_string())
                    .spawn(move || handshake(stream, &secret, kind, wait, sender));
            }
            Err(error)
                if error.kind() == ErrorKind::WouldBlock
                    || error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                tracing::warn!(%error, "could not accept a connection from an editor");
                return Err(StartFailure::NotStarted(error.to_string()));
            }
        }
        let now = Instant::now();
        if now < deadline {
            thread::sleep(ACCEPT_STEP.min(deadline - now));
        }
    }
}

fn ready_stream(stream: TcpStream) -> TcpStream {
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    stream
}

/// Environment values of an enclosing agent session that must not reach an editor program.
const STRIPPED: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS",
    "CLAUDE_CODE_TASK_LIST_ID",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
];

/// A fresh secret for one editor program, from the system's random source.
fn new_secret() -> String {
    format!(
        "{:032x}{:032x}",
        rand::random::<u128>(),
        rand::random::<u128>()
    )
}

/// Starts `command` without any console window showing on Windows.
#[cfg(target_os = "windows")]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Starts `command` normally on systems without a console window flag.
#[cfg(not(target_os = "windows"))]
fn hide_console(_command: &mut Command) {}

/// An editor program that was started, listened for and watched, before any connection came.
pub struct Started {
    pub listener: TcpListener,
    pub secret: String,
    pub kind: FileKind,
    pub process: Arc<Process>,
    pub output: Arc<Output>,
    pub signals: Arc<Signals>,
}

/// Listens on a free port of 127.0.0.1 and starts the editor program in its edit mode,
/// with the port and a fresh secret in its environment, its input held open and its
/// output drained. The program is still waiting to connect.
pub fn start_program(options: &OpenOptions) -> Result<Started, Ending> {
    let kind = FileKind::from_path(&options.file).ok_or(Ending::UnsupportedFile)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| {
        tracing::warn!(%error, "could not listen for an editor program");
        Ending::NotStarted(error.to_string())
    })?;
    let port = listener
        .local_addr()
        .map_err(|error| Ending::NotStarted(error.to_string()))?
        .port();
    let secret = new_secret();
    let mut command = Command::new(&options.program);
    command.arg(EDIT_MODE);
    for name in STRIPPED {
        command.env_remove(name);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("BLANK_") {
            command.env_remove(&name);
        }
    }
    command
        .env(PORT_ENV, port.to_string())
        .env(SECRET_ENV, &secret);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let mut child = command.spawn().map_err(|error| {
        tracing::warn!(%error, "could not start an editor program");
        Ending::NotStarted(error.to_string())
    })?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let readers = usize::from(stdout.is_some()) + usize::from(stderr.is_some());
    let output = Output::new(readers);
    if let Some(pipe) = stdout {
        start_output(pipe, false, output.clone());
    }
    if let Some(pipe) = stderr {
        start_output(pipe, true, output.clone());
    }
    let signals = Signals::new();
    let Some(process) = Process::start(child, signals.clone()) else {
        output.wait(OUTPUT_GRACE);
        return Err(Ending::NotStarted(
            "could not watch the editor program".to_string(),
        ));
    };
    Ok(Started {
        listener,
        secret,
        kind,
        process,
        output,
        signals,
    })
}

fn fail_start(failure: StartFailure, process: &Process, output: &Output) -> Ending {
    match failure {
        StartFailure::Refused(refusal) => {
            kill_and_wait(process);
            Ending::Refused(refusal)
        }
        StartFailure::NotStarted(message) => {
            kill_and_wait(process);
            Ending::NotStarted(message)
        }
        StartFailure::NeverConnected => {
            let code = kill_and_wait(process);
            output.wait(OUTPUT_GRACE);
            Ending::NeverConnected {
                code,
                output: output.tail_text(),
            }
        }
    }
}
