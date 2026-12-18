//! A list as a window shows it. Plain data, filled in by whatever reads the workspace.

/// What a column holds, which decides how the window lays it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Text,
    Number,
    Date,
    /// Yes or no.
    Flag,
}

/// One column of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListColumn {
    /// The column's own name, which is also what people see above it.
    pub name: String,
    pub kind: ColumnKind,
}

/// Part of a list's rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListPage {
    pub columns: Vec<ListColumn>,
    /// One entry per row, one cell per column. A cell is text ready to show, or `None` when it is empty.
    pub rows: Vec<Vec<Option<String>>>,
}
