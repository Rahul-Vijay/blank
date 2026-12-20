//! The blocks a page, a list's tiles or a sheet is made of, and the actions a sheet
//! offers. Plain data, filled in by whatever reads the workspace.

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

/// A figure's tone, when it is plainly good or bad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// A figure that is plainly good.
    Good,
    /// A figure that is plainly bad.
    Bad,
}

/// Something a block opens when a person clicks it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Open {
    /// A list, perhaps only one of its processes.
    List {
        /// The list's id, which is its view's name.
        list: String,
        /// The process, when only one is shown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
    },
    /// One thing's sheet.
    Sheet {
        /// The kind of thing.
        sheet: String,
        /// Which one.
        key: String,
    },
}

/// One line of a rows block, written as in a sheet's group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRow {
    /// The thing's name.
    pub name: String,
    /// One quiet line under the name.
    #[serde(default)]
    pub detail: String,
    /// A short text at the right: the amount, a day or a way.
    #[serde(default)]
    pub amount: String,
    /// The kind of sheet the row opens, if it opens one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// The key of the sheet the row opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// One card of a board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardCard {
    /// The card's name.
    pub name: String,
    /// One quiet line under the name.
    #[serde(default)]
    pub detail: String,
    /// A short text at the right.
    #[serde(default)]
    pub amount: String,
    /// The kind of sheet the card opens, if it opens one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// The key of the sheet the card opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The key of the table row behind the card, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<Value>,
}

/// One column of a board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardColumn {
    /// The column's name.
    pub name: String,
    /// The value a card takes when moved here.
    #[serde(default)]
    pub value: String,
    /// The cards in the column.
    #[serde(default)]
    pub cards: Vec<BoardCard>,
}

/// What moving a card does: sets a table column to its new column's value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardMove {
    /// The table behind the cards.
    pub table: String,
    /// The column of the table that holds the value.
    pub column: String,
}

/// One item of a calendar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarItem {
    /// The day as `YYYY-MM-DD`.
    pub day: String,
    /// The thing's name.
    pub name: String,
    /// One quiet line under the name.
    #[serde(default)]
    pub detail: String,
    /// The kind of sheet the item opens, if it opens one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// The key of the sheet the item opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// How a chart draws its series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartShape {
    /// One bar per series for each label.
    Bar,
    /// A line through each series.
    Line,
    /// How a whole splits into parts; only the first series is used.
    Share,
}

/// One series of a chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeries {
    /// The series' name.
    pub name: String,
    /// One value for each label.
    #[serde(default)]
    pub values: Vec<Number>,
    /// Each value written ready to read, one for each value.
    #[serde(default)]
    pub shown: Vec<String>,
}

/// One entry of what an action button asks for first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskField {
    /// The name the answer goes by in `input`.
    pub name: String,
    /// What the person reads.
    pub label: String,
    /// The kind of field, as one of the field kind names.
    #[serde(default)]
    pub kind: String,
    /// Whether a value is needed.
    #[serde(default)]
    pub required: bool,
    /// The words to choose from, when the kind is `choice`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

/// A button on a sheet, behind which an action stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionButton {
    /// What the button says.
    pub label: String,
    /// The action's name without `act_`.
    pub act: String,
    /// What the button asks for first. Empty when it asks nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ask: Vec<AskField>,
}

/// One block of a page, above a list or on a sheet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// One figure with its label.
    Number {
        /// What the figure is of.
        label: String,
        /// The figure written ready to read.
        value: String,
        /// One quiet line under it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// Whether the figure is plainly good or bad.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<Tone>,
        /// What a click shows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opens: Option<Open>,
    },
    /// How far something is: done of a total.
    Progress {
        /// What is being done.
        label: String,
        /// How far along it is.
        done: Number,
        /// The total.
        of: Number,
        /// One quiet line under it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// Bars, a line or shares of a whole.
    Chart {
        /// How the chart draws its series.
        shape: ChartShape,
        /// The chart's title.
        title: String,
        /// One text for each group or part.
        #[serde(default)]
        labels: Vec<String>,
        /// The series, each with one value for each label.
        #[serde(default)]
        series: Vec<ChartSeries>,
        /// A `to_char` pattern for the figures, when the chart gives one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<String>,
    },
    /// A short list.
    Rows {
        /// The list's title.
        title: String,
        /// The rows.
        #[serde(default)]
        rows: Vec<BlockRow>,
        /// What a click on the block shows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opens: Option<Open>,
    },
    /// Things as cards, in a column for each step.
    Board {
        /// The board's title.
        title: String,
        /// The columns, in the order of the steps.
        #[serde(default)]
        columns: Vec<BoardColumn>,
        /// What moving a card does, when a person may move one.
        #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
        move_to: Option<BoardMove>,
    },
    /// Things by their day.
    Calendar {
        /// The calendar's title.
        title: String,
        /// The items.
        #[serde(default)]
        items: Vec<CalendarItem>,
    },
    /// A heading, a few words, or both.
    Text {
        /// A heading, when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        /// The body, when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
    },
    /// A button behind which an action stands.
    Action {
        /// What the button says.
        label: String,
        /// The action's name without `act_`.
        act: String,
        /// What the button asks for first. Empty when it asks nothing.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ask: Vec<AskField>,
    },
}
