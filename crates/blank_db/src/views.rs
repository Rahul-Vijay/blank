//! Reading a list's board and calendar rows, and how their cards or items move.

use blank_core::Filter;

/// Which rows of a list's board or calendar call to read: the process, search words and
/// filters a person narrowed the list by. It has no `Debug`, so that a search text or a
/// filter's values is never printed by accident.
pub struct ListNarrow {
    /// The list's id.
    pub list: String,
    /// The process whose rows to read, when only one.
    pub scope: Option<String>,
    /// Words every matching row must show.
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    pub filters: Vec<Filter>,
}
