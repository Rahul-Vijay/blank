//! The calls the app can make.

use blank_core::{ListPage, SheetRef};
use serde::{Serialize, de::DeserializeOwned};

use crate::{Decided, Decision, Nothing, RowsOf, SheetFound, TodayRows};

/// One call: its name on the wire, what it is asked with and what it answers.
pub trait Method {
    /// The call's name on the wire.
    const NAME: &'static str;
    /// What it is asked with.
    type Params: Serialize + DeserializeOwned + Send + 'static;
    /// What it answers.
    type Answer: Serialize + DeserializeOwned + Send + 'static;
}

/// Where the server stands. Answered whether the workspace is open or not.
pub struct Status;

impl Method for Status {
    const NAME: &'static str = "status";
    type Params = Nothing;
    type Answer = crate::Status;
}

/// What Today shows.
pub struct Today;

impl Method for Today {
    const NAME: &'static str = "today";
    type Params = Nothing;
    type Answer = TodayRows;
}

/// The workspace's lists.
pub struct Lists;

impl Method for Lists {
    const NAME: &'static str = "lists";
    type Params = Nothing;
    type Answer = crate::Lists;
}

/// Some rows of one list.
pub struct Rows;

impl Method for Rows {
    const NAME: &'static str = "rows";
    type Params = RowsOf;
    type Answer = ListPage;
}

/// One thing's sheet.
pub struct Sheet;

impl Method for Sheet {
    const NAME: &'static str = "sheet";
    type Params = SheetRef;
    type Answer = SheetFound;
}

/// Approves a prepared row.
pub struct Approve;

impl Method for Approve {
    const NAME: &'static str = "approve";
    type Params = Decision;
    type Answer = Decided;
}

/// Takes an approval back.
pub struct Undo;

impl Method for Undo {
    const NAME: &'static str = "undo";
    type Params = Decision;
    type Answer = Decided;
}
