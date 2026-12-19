//! What calls are asked with, what they answer, and what the server says unasked.

use blank_core::{ListSummary, Sheet, TodayItem};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Asked with nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nothing {}

/// Where the server stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub workspace: WorkspacePhase,
}

/// Where opening the workspace stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum WorkspacePhase {
    Opening,
    Open,
    /// It could not be opened. `reason` says why.
    Failed {
        reason: String,
    },
}

/// What Today shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodayRows {
    /// The day as Today's title says it: `Friday, December 18`. `None` when it could not
    /// be read.
    pub day: Option<String>,
    pub items: Vec<TodayItem>,
}

/// The workspace's lists, in the order the top bar shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lists {
    pub lists: Vec<ListSummary>,
}

/// Which rows of a list to read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowsOf {
    /// The list's id.
    pub list: String,
    /// The process whose rows to read. `None` reads the whole list.
    #[serde(default)]
    pub scope: Option<String>,
    /// How many rows to read at most.
    pub limit: u32,
    /// How many rows to skip first.
    #[serde(default)]
    pub offset: u32,
}

/// One thing's sheet. `None` when there is no such thing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetFound {
    pub sheet: Option<Sheet>,
}

/// A decision about a prepared row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    /// The row's id.
    pub proposal: i64,
}

/// How a decision went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decided {
    /// False when the workspace refused it. The row then says why.
    pub done: bool,
}

/// Something the server says without being asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// What the workspace holds may have changed: read again what is shown.
    Changed,
    /// The server's own state changed. This is the new one.
    Status(Status),
}

impl Notice {
    /// The notice's name on the wire.
    pub fn name(&self) -> &'static str {
        match self {
            Notice::Changed => "changed",
            Notice::Status(_) => "status",
        }
    }

    /// What the notice carries, when it carries anything.
    pub(crate) fn params(&self) -> Option<Value> {
        match self {
            Notice::Changed => None,
            Notice::Status(status) => serde_json::to_value(status).ok(),
        }
    }

    /// Reads a notice. `None` for one this version does not know.
    pub fn read(name: &str, params: Value) -> Option<Notice> {
        match name {
            "changed" => Some(Notice::Changed),
            "status" => serde_json::from_value(params).ok().map(Notice::Status),
            _ => None,
        }
    }
}
