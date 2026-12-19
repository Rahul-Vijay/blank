//! Running an AI for Blank. Every AI has an adapter here that knows how to start it, hand
//! it a request and tell how the request goes. The rest of Blank sees only a [`Session`].

mod claude;
mod http;
mod scripted;
mod session;

pub use session::{Ending, Event, How, Session, Start, Tools, TurnInput};

/// The name of the stand-in for an AI. It follows a script and reaches no real AI.
pub const SCRIPTED: &str = "scripted";

/// The name of Claude Code, run as an AI on this computer.
pub const CLAUDE: &str = "claude";

/// Opens a session with the AI named `agent`. `None` for an AI this copy of Blank cannot
/// run. The session works on a task of its own, so this must be called on a Tokio runtime.
pub fn open(agent: &str, start: Start) -> Option<Session> {
    match agent {
        SCRIPTED => Some(scripted::open(start)),
        CLAUDE => Some(claude::open(start)),
        _ => None,
    }
}
