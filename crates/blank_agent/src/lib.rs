//! Running an AI for Blank. Every AI has an adapter here that knows how to start it, hand
//! it a request and tell how the request goes. The rest of Blank sees only a [`Session`].

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use blank_core::{AiStanding, AiState};

mod claude;
mod http;
mod scripted;
mod session;
mod setup;

pub use session::{Ending, Event, How, Session, Start, Tools, TurnInput};
pub use setup::{Offers, offers};

/// The name of the stand-in for an AI. It follows a script and reaches no real AI.
pub const SCRIPTED: &str = "scripted";

/// The name of Claude Code, run as an AI on this computer.
pub const CLAUDE: &str = "claude";

/// Tells a look at how an AI stands to give up. Clones share the same word.
#[derive(Clone, Debug, Default)]
pub struct LookStop {
    stopped: Arc<AtomicBool>,
}

impl LookStop {
    /// A stop that has not been told to give up yet.
    pub fn new() -> LookStop {
        LookStop::default()
    }

    /// Tells a look that is under way to give up. A look told before it starts starts no
    /// program.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    /// Whether a look was told to give up.
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

/// Says how the AI named `agent` stands on this computer, without opening a session or
/// asking an AI model anything. `None` for an AI this copy of Blank cannot run. When
/// `program` is given, the adapter looks at that program instead of the one it would
/// normally find. Blocks, so it is not for a runtime's own threads.
pub fn standing(agent: &str, program: Option<&Path>) -> Option<AiStanding> {
    standing_until(agent, program, &LookStop::new())
}

/// Says how the AI named `agent` stands on this computer, like [`standing`], but gives up
/// when `stop` says so and then gives `None`. Blocks, so it is not for a runtime's own
/// threads.
pub fn standing_until(agent: &str, program: Option<&Path>, stop: &LookStop) -> Option<AiStanding> {
    if stop.stopped() {
        return None;
    }
    match agent {
        SCRIPTED => Some(AiStanding {
            adapter: SCRIPTED.to_string(),
            name: scripted::NAME.to_string(),
            state: AiState::Ready,
            version: None,
            sign_in: None,
            setup_page: None,
        }),
        CLAUDE => claude::standing(program, stop),
        _ => None,
    }
}

/// Opens a session with the AI named `agent`. `None` for an AI this copy of Blank cannot
/// run. The session works on a task of its own, so this must be called on a Tokio runtime.
pub fn open(agent: &str, start: Start) -> Option<Session> {
    match agent {
        SCRIPTED => Some(scripted::open(start)),
        CLAUDE => Some(claude::open(start)),
        _ => None,
    }
}
