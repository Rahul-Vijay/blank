//! A week of a calendar drawn with the hours down the side.

use blank_core::{Json, SheetRef};

/// One item of a week.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekItem {
    pub row: Option<Json>,
    pub name: String,
    pub detail: String,
    /// The day as `YYYY-MM-DD`.
    pub day: String,
    /// Minutes after midnight, when it has a time of day.
    pub minute: Option<u16>,
    /// The time as the list writes it, such as `9:12 am`.
    pub time: Option<String>,
    /// The day it ends, as `YYYY-MM-DD`, when it lasts longer than a day.
    pub end_day: Option<String>,
    pub end_minute: Option<u16>,
    /// What a click opens.
    pub opens: Option<SheetRef>,
}

/// What a week tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeekEvent {
    Opened(SheetRef),
    AddAt {
        day: String,
        minute: Option<u16>,
    },
    Moved {
        row: Json,
        day: String,
        minute: Option<u16>,
    },
    Stretched {
        row: Json,
        end_day: String,
        end_minute: u16,
    },
    Shown {
        first_day: String,
        last_day: String,
    },
}
