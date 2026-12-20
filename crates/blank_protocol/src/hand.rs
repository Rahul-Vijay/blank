//! What the calls for changes a person makes by hand are asked with and answer.

use blank_core::{Origin, RowRef};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Asks for one row's stored values, for the columns the origin declares for its table.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowOf {
    pub row: RowRef,
    /// Where in the window the person is reading it.
    pub from: Origin,
}

/// One row's stored values for the columns an origin declares. `values` is `None` when
/// there is no such row or the origin declares nothing by hand.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowValues {
    #[serde(default)]
    pub values: Option<Value>,
}

/// Asks for the rows a link column can point at.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionsOf {
    /// Where in the window the person is choosing.
    pub from: Origin,
    /// The table of the link column.
    pub table: String,
    /// The link column itself.
    pub column: String,
    /// Words the label must hold, without regard to capitals.
    #[serde(default)]
    pub search: Option<String>,
    /// How many rows to read at most. Never more than 50 are given.
    pub limit: u32,
}

/// One row a link column can point at.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// The value of the column the link points at.
    pub key: Value,
    /// What a person reads for the row.
    pub label: String,
}

/// The rows a link column can point at, and whether there were more than were asked for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    pub options: Vec<Choice>,
    #[serde(default)]
    pub more: bool,
}

/// A list of changes a person makes by hand, in the shape of `manual/rows.md`. It has no
/// `Debug`, so that the values it carries are never printed by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandChange {
    /// Where in the window the person made the change.
    pub from: Origin,
    /// The changes in the shape of `blank.apply_changes`.
    pub changes: Vec<Value>,
}

/// Asks to take a hand change back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRef {
    /// The id the change was kept with.
    pub change: i64,
}

/// How a hand change or an undo of one went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    /// True when the workspace kept the change.
    pub done: bool,
    /// One plain sentence for the person when the change was refused.
    #[serde(default)]
    pub refusal: Option<String>,
    /// The id to give `undo_change` when a change was kept.
    #[serde(default)]
    pub change: Option<i64>,
    /// One line an action wants shown.
    #[serde(default)]
    pub said: Option<String>,
}
