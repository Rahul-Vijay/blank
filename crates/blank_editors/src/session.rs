//! Starting an editor program, talking to it and keeping the file safe.

use std::collections::VecDeque;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

use blank_editor_wire::{FileKind, ToBlank};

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
