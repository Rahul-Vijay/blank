//! A session with an AI: one conversation, which takes one request at a time.

use std::path::PathBuf;

use blank_core::TurnFailure;
use tokio::sync::mpsc;

/// What a session is opened with. It has no `Debug`, so that what lets an AI use Blank's
/// tools is never printed by accident.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// The AI's own name for a conversation to pick up again. `None` starts a new one.
    pub session: Option<String>,
    /// Where the AI reaches Blank's tools. `None` gives it none.
    pub tools: Option<Tools>,
    /// The folder the AI's program is started in. It is the same folder every time for a
    /// workspace, so the AI can pick a conversation up again. `None` starts it where Blank
    /// itself runs.
    pub folder: Option<PathBuf>,
    /// What the AI is told before any request: who it works for and how to work. Empty
    /// tells it nothing.
    pub briefing: String,
    /// The AI's program, when it is not the one found on this computer. Blank's own checks
    /// use it to run a stand-in program. `None` looks for the real one.
    pub program: Option<PathBuf>,
    /// The model to ask the AI to use, by the id its adapter listed. `None` lets its adapter
    /// choose, or fall back to what the environment names.
    pub model: Option<String>,
    /// The effort to ask the AI to use, by the id its adapter listed. `None` lets its adapter
    /// choose.
    pub effort: Option<String>,
}

/// Where an AI reaches Blank's tools, and what it shows there to be let in. It has no
/// `Debug`, so that the secret is never printed by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Tools {
    /// The address of the endpoint, on this computer: `http://127.0.0.1:50123/mcp`.
    pub url: String,
    /// What the AI shows as a bearer token. It lets in this session and no other.
    pub secret: String,
}

/// One request for the AI. It has no `Debug`, so that what a person typed is never printed
/// by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct TurnInput {
    /// The person's own words.
    pub said: String,
    /// What the person was looking at, as JSON text (a list).
    pub context: String,
    /// What the person was looking at, in words written for the AI. Empty when there is
    /// nothing to say.
    pub view: String,
}

/// What a session is told.
pub(crate) enum Command {
    /// Work on this request.
    Turn(TurnInput),
    /// Stop working on the request under way.
    Interrupt,
}

/// What a session tells while it works on a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// What the AI is doing now, as a short code such as `read`.
    Activity(String),
    /// The AI's own name for the conversation. A later session can pick it up again.
    Named(String),
    /// The request is over.
    Ended(Ending),
    /// The AI's program just sent something, so it is alive.
    Alive,
}

/// How a request ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending {
    pub how: How,
    /// The AI's last words when it completed, or what went wrong in its own words.
    pub words: Option<String>,
    /// Whether the session can take another request.
    pub reusable: bool,
}

/// The ways a request ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The AI finished it.
    Completed,
    /// It was interrupted.
    Stopped,
    /// It could not be done.
    Failed(TurnFailure),
}

/// A session with an AI. Dropping it closes the session.
pub struct Session {
    commands: mpsc::UnboundedSender<Command>,
    events: mpsc::UnboundedReceiver<Event>,
}

/// An adapter's side of a session.
pub(crate) struct Wires {
    /// What the session is told.
    pub(crate) commands: mpsc::UnboundedReceiver<Command>,
    /// Where the adapter tells how the request goes.
    pub(crate) events: mpsc::UnboundedSender<Event>,
}

impl Session {
    /// A session, and the side of it an adapter works on.
    pub(crate) fn pair() -> (Session, Wires) {
        let (commands, told) = mpsc::unbounded_channel();
        let (events, heard) = mpsc::unbounded_channel();
        (
            Session {
                commands,
                events: heard,
            },
            Wires {
                commands: told,
                events,
            },
        )
    }

    /// Whether the session still takes requests. False once the AI is gone.
    pub fn is_open(&self) -> bool {
        !self.commands.is_closed()
    }

    /// Hands the AI a request. One at a time: the next one only after `Event::Ended`.
    /// False when the session is gone.
    pub fn turn(&self, input: TurnInput) -> bool {
        self.commands.send(Command::Turn(input)).is_ok()
    }

    /// Tells the AI to stop working on the request under way, which then ends as
    /// `How::Stopped` unless it ended first. False when the session is gone.
    pub fn interrupt(&self) -> bool {
        self.commands.send(Command::Interrupt).is_ok()
    }

    /// What the session tells next. `None` once the session is gone.
    pub async fn next(&mut self) -> Option<Event> {
        self.events.recv().await
    }
}
