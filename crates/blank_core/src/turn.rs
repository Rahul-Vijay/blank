//! A turn: what a person asked the AI for, and what became of it. Plain data, filled in by
//! whatever keeps the turns.

use serde::{Deserialize, Serialize};

/// Where a turn stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    /// It waits for the AI to be free.
    Queued,
    /// The AI works on it.
    Running,
    /// The AI finished it.
    Completed,
    /// A person stopped it, or Blank closed before it was done.
    Stopped,
    /// It could not be done. The turn says why.
    Failed,
}

impl TurnState {
    /// Whether the turn is over.
    pub fn is_over(self) -> bool {
        matches!(
            self,
            TurnState::Completed | TurnState::Stopped | TurnState::Failed
        )
    }

    /// The state as the database and the wire write it.
    pub fn code(self) -> &'static str {
        match self {
            TurnState::Queued => "queued",
            TurnState::Running => "running",
            TurnState::Completed => "completed",
            TurnState::Stopped => "stopped",
            TurnState::Failed => "failed",
        }
    }

    /// Reads a state from its code. `None` for a code that is not one.
    pub fn from_code(code: &str) -> Option<TurnState> {
        match code {
            "queued" => Some(TurnState::Queued),
            "running" => Some(TurnState::Running),
            "completed" => Some(TurnState::Completed),
            "stopped" => Some(TurnState::Stopped),
            "failed" => Some(TurnState::Failed),
            _ => None,
        }
    }
}

/// Why a turn did not complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnFailure {
    /// The AI's program is not on this computer.
    NotInstalled,
    /// The AI is not signed in.
    NotSignedIn,
    /// The AI's plan allows no more work for now.
    Limit,
    /// The AI ended the turn with an error of its own.
    Agent,
    /// Blank closed before the turn was done.
    Restarted,
}

impl TurnFailure {
    /// The reason as the database and the wire write it.
    pub fn code(self) -> &'static str {
        match self {
            TurnFailure::NotInstalled => "not_installed",
            TurnFailure::NotSignedIn => "not_signed_in",
            TurnFailure::Limit => "limit",
            TurnFailure::Agent => "agent",
            TurnFailure::Restarted => "restarted",
        }
    }

    /// Reads a reason from its code. `None` for a code that is not one.
    pub fn from_code(code: &str) -> Option<TurnFailure> {
        match code {
            "not_installed" => Some(TurnFailure::NotInstalled),
            "not_signed_in" => Some(TurnFailure::NotSignedIn),
            "limit" => Some(TurnFailure::Limit),
            "agent" => Some(TurnFailure::Agent),
            "restarted" => Some(TurnFailure::Restarted),
            _ => None,
        }
    }
}

/// One turn: what a person asked the AI for, and what became of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub id: i64,
    /// The conversation it belongs to. A later turn in the same thread goes on where this
    /// one stopped.
    pub thread: i64,
    pub state: TurnState,
    /// When the AI began to work on it, in seconds since 1970 (UTC). `None` while the turn
    /// still waits its own turn.
    pub started: Option<u64>,
    /// What the AI is doing right now, as a short code such as `read`. Only while it runs.
    pub activity: Option<String>,
    /// The AI's last words, once it completed.
    pub summary: Option<String>,
    /// Why it did not complete, when there is a reason. A turn a person stopped has none.
    pub failure: Option<TurnFailure>,
    /// The same in the AI's own words, when it gave any.
    pub error: Option<String>,
}

impl Turn {
    /// Keeps what only the server knows from `known`, the turn it held before. The
    /// database keeps none of it.
    pub fn keep_server_side(&mut self, known: &Turn) {
        self.started = self.started.or(known.started);
    }
}
