//! How an AI stands on this computer: whether its program is installed and somebody is
//! signed in.

use serde::{Deserialize, Serialize};

/// How an AI stands on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiState {
    /// It is installed and somebody is signed in.
    Ready,
    /// It is installed and nobody is signed in.
    NotSignedIn,
    /// Its program was not found on this computer.
    NotInstalled,
    /// It could not be found out.
    Unknown,
}

impl AiState {
    /// The state as a fixed word, for logs and the wire.
    pub fn code(self) -> &'static str {
        match self {
            AiState::Ready => "ready",
            AiState::NotSignedIn => "not_signed_in",
            AiState::NotInstalled => "not_installed",
            AiState::Unknown => "unknown",
        }
    }
}

/// How an AI stands on this computer, as its adapter tells it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiStanding {
    /// The name of the adapter that runs it, such as `claude`.
    pub adapter: String,
    /// The AI's name as a person knows it, such as `Claude Code`.
    pub name: String,
    /// How it stands.
    pub state: AiState,
    /// Its program's version, when it is installed and says one.
    #[serde(default)]
    pub version: Option<String>,
    /// The line a person types in a terminal to sign in, when the adapter names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<String>,
    /// The address of the web page that tells how to install it, when the adapter names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_page: Option<String>,
}
