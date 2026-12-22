//! What the server and the app say to ask for a picture of a screen and answer it.

use blank_core::{ListPage, ListSummary, Page, PageSummary, Sheet, TodayItem};
use serde::{Deserialize, Serialize};

/// Which screen a picture shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "screen", rename_all = "snake_case")]
pub enum LookAt {
    /// What Today shows.
    Today,
    /// One list, by its id. `form` opens its new-row form under the rows.
    List {
        list: String,
        #[serde(default, skip_serializing_if = "is_false")]
        form: bool,
    },
    /// One sheet, by its kind and key.
    Sheet { kind: String, key: String },
    /// One page, by its id.
    Page { page: String },
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The size of a picture in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookSize {
    pub width: u32,
    pub height: u32,
}

/// What the top bar and the day show around a screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookWorkspace {
    /// The workspace's lists, in the order the top bar shows them.
    #[serde(default)]
    pub lists: Vec<ListSummary>,
    /// The workspace's pages, in the order the top bar shows them.
    #[serde(default)]
    pub pages: Vec<PageSummary>,
    /// The day as Today's title says it. `None` when it could not be read.
    #[serde(default)]
    pub day: Option<String>,
    /// The day as `YYYY-MM-DD`, for calendars and the new-row form.
    #[serde(default)]
    pub date: Option<String>,
}

/// What the screen itself holds, as the views take it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "view", rename_all = "snake_case")]
pub enum LookView {
    Today { items: Vec<TodayItem> },
    List { summary: ListSummary, page: ListPage },
    Sheet { sheet: Sheet },
    Page { page: Page },
}

/// Everything a window needs to draw one screen: what surrounds it and what it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookContent {
    pub workspace: LookWorkspace,
    pub view: LookView,
}
