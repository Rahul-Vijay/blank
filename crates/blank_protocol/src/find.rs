//! What the calls for an action and for a column's values are asked with and answer.

use blank_core::{Filter, Json, Origin, ValueCount};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Asks to run an action a sheet or a page offers. It has no `Debug`, so that what a
/// person typed into the action's fields is never printed by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Act {
    /// The sheet or page that offers the action.
    pub from: Origin,
    /// The action's name without `act_`.
    pub act: String,
    /// The answers to what the action asks for first, by name.
    #[serde(default)]
    pub input: Value,
}

/// Which rows of a list's board to read.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardOf {
    /// The list's id.
    pub list: String,
    /// The process whose rows to read. `None` reads the whole list.
    #[serde(default)]
    pub scope: Option<String>,
    /// Words a person typed. Only the first 200 characters count.
    #[serde(default)]
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// How many cards to read from the start of each column; a column not named reads 50.
    #[serde(default)]
    pub showing: Vec<BoardColumnShowing>,
    /// Rows to keep among their column's cards even when they are not among its first.
    #[serde(default)]
    pub include: Vec<Json>,
    /// When set, read only this column's cards after the ones already shown.
    #[serde(default)]
    pub more: Option<BoardColumnMore>,
}

/// How many cards to read from the start of one board column.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardColumnShowing {
    /// The column's value; `None` for rows with no value.
    pub column: Option<String>,
    /// How many cards to read from the start of the column.
    pub count: u32,
}

/// One board column's cards to read after the ones already shown.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardColumnMore {
    /// The column's value; `None` for rows with no value.
    pub column: Option<String>,
    /// How many cards of the column are already shown.
    pub offset: u32,
    /// How many cards to read after them.
    pub limit: u32,
}

/// Which rows of a list's timeline to read.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineOf {
    /// The list's id.
    pub list: String,
    /// The process whose rows to read. `None` reads the whole list.
    #[serde(default)]
    pub scope: Option<String>,
    /// Words a person typed. Only the first 200 characters count.
    #[serde(default)]
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// The first day of the stretch as `YYYY-MM-DD`, included, when reading one.
    #[serde(default)]
    pub first_day: Option<String>,
    /// The last day of the stretch as `YYYY-MM-DD`, included, when reading one.
    #[serde(default)]
    pub last_day: Option<String>,
    /// How many rows to skip before reading.
    #[serde(default)]
    pub offset: u32,
}

/// Which rows of a list's calendar to read, for a span of days.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarOf {
    /// The list's id.
    pub list: String,
    /// The first day of the span as `YYYY-MM-DD`, included.
    pub first_day: String,
    /// The last day of the span as `YYYY-MM-DD`, included.
    pub last_day: String,
    /// The process whose rows to read. `None` reads the whole list.
    #[serde(default)]
    pub scope: Option<String>,
    /// Words a person typed. Only the first 200 characters count.
    #[serde(default)]
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// How many items to read for each day; a day not named reads 8.
    #[serde(default)]
    pub showing: Vec<CalendarDayShowing>,
    /// Row keys to keep among their day's items even beyond its first ones.
    #[serde(default)]
    pub include: Vec<Json>,
    /// When set, read one day's items after the ones already shown.
    #[serde(default)]
    pub more: Option<CalendarDayMore>,
}

/// How many items to read for one day of a list's calendar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarDayShowing {
    /// The day as `YYYY-MM-DD`.
    pub day: String,
    /// How many items of the day to read.
    pub count: u32,
}

/// One day's items to read after the ones already shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarDayMore {
    /// The day as `YYYY-MM-DD`.
    pub day: String,
    /// How many items of the day are already shown.
    pub offset: u32,
    /// How many items to read after them.
    pub limit: u32,
}

/// Asks for the different values of one shown column of a list, or its scope column, with
/// their counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValuesOf {
    /// The list's id.
    pub list: String,
    /// A shown column's own name, or the list's scope column.
    pub column: String,
    /// The process whose rows to count, when only one.
    #[serde(default)]
    pub scope: Option<String>,
    /// How many values to read at most. Never more than 100 are given.
    pub limit: u32,
}

/// A column's values with their counts, and whether there were more than were asked for.
/// It has no `Debug`, so that a column's values are never printed by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Values {
    #[serde(default)]
    pub values: Vec<ValueCount>,
    #[serde(default)]
    pub more: bool,
}
