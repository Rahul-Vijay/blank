//! What has happened to one row over time: who touched it, when and how, and which values
//! ended up different. Plain data, filled in by whatever reads the workspace.

use serde::{Deserialize, Serialize};

/// The kind of doing that changed a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryWho {
    /// A person changed it by hand or with an action behind a button.
    You,
    /// The person approved a row from Today.
    Ai,
    /// Something was taken back.
    Undo,
}

/// What happened to a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryWhat {
    Added,
    Changed,
    Deleted,
}

/// One declared column that changed, ready to read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryChange {
    /// The label of the sheet's field that declares the column.
    pub label: String,
    /// The value before the change, ready to read.
    pub before: String,
    /// The value after the change, ready to read.
    pub after: String,
}

/// One thing that happened to the row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// When it happened, ready to read.
    pub at: String,
    pub who: HistoryWho,
    /// The name of whoever made the change, when that was someone other than the person
    /// reading the history. `None` for their own changes and for lines from before.
    #[serde(default)]
    pub person: Option<String>,
    pub what: HistoryWhat,
    /// The declared columns that changed, in the order of the sheet's fields.
    pub changes: Vec<HistoryChange>,
    /// How many other columns changed that no field of the sheet declares.
    #[serde(default)]
    pub others: u32,
}

/// Some of a row's history, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub entries: Vec<HistoryEntry>,
    /// Whether older entries remain.
    #[serde(default)]
    pub more: bool,
}
