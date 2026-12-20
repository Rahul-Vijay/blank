//! A list as a window shows it. Plain data, filled in by whatever reads the workspace.

use serde::{Deserialize, Serialize};

use crate::{ListEdit, SheetRef};

/// What a column holds, which decides how the window lays it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    Text,
    Number,
    Date,
    /// Yes or no.
    Flag,
}

/// One column of a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListColumn {
    /// The column's own name, which is also what people see above it.
    pub name: String,
    pub kind: ColumnKind,
    /// The kind of sheet a cell in this column opens, if it opens one.
    pub sheet: Option<String>,
}

/// Part of a list's rows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListPage {
    pub columns: Vec<ListColumn>,
    /// One entry per row, one cell per column. A cell is text ready to show, or `None` when it is empty.
    pub rows: Vec<Vec<Option<String>>>,
    /// For each row, one entry per column: the key of the sheet that cell opens, if it
    /// opens one. May be empty when no cell opens anything.
    pub keys: Vec<Vec<Option<String>>>,
    /// What a person may change by hand in the list. `None` when it declares nothing.
    #[serde(default)]
    pub edit: Option<ListEdit>,
    /// For each row, its key object: every column of its table's primary key and its
    /// value. Empty when the list declares nothing.
    #[serde(default)]
    pub row_keys: Vec<serde_json::Value>,
    /// How many rows match in all, before `limit` and `offset`. Given when a search or
    /// filters were given.
    #[serde(default)]
    pub matching: Option<u64>,
}

/// How much room a column asks for across the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnRoom {
    /// Room for about this many characters.
    Fixed(u32),
    /// A share of whatever the fixed columns leave over.
    Share(f32),
}

/// Room between two columns, in characters.
const BETWEEN: u32 = 3;
/// Room at the two edges of a row, in characters.
const EDGES: u32 = 4;
/// How many of a list's rows its column rooms are worked out from. Rows that are added
/// later must not move the columns.
const ROOM_ROWS: usize = 500;

impl ColumnRoom {
    /// The least room the column reads well in, in characters.
    fn least(self) -> u32 {
        match self {
            ColumnRoom::Fixed(chars) => chars,
            ColumnRoom::Share(share) => (share * 14.0).round().clamp(15.0, 24.0) as u32,
        }
    }
}

/// Which columns to show when there is room for about `chars` characters across. The
/// columns in `always` stay whatever the room. Of the others, the ones furthest along
/// are left out first, and only as many as it takes.
pub fn columns_that_fit(rooms: &[ColumnRoom], always: &[Option<usize>], chars: u32) -> Vec<bool> {
    let mut shown = vec![true; rooms.len()];
    for index in (0..rooms.len()).rev() {
        let needed = EDGES
            + rooms
                .iter()
                .zip(&shown)
                .filter(|(_, shown)| **shown)
                .map(|(room, _)| room.least() + BETWEEN)
                .sum::<u32>();
        if needed <= chars {
            break;
        }
        if !always.contains(&Some(index)) {
            shown[index] = false;
        }
    }
    shown
}

impl ListPage {
    /// The sheet a cell opens, if it opens one.
    pub fn opens(&self, row: usize, column: usize) -> Option<SheetRef> {
        let kind = self.columns.get(column)?.sheet.as_ref()?;
        let key = self.keys.get(row)?.get(column)?.as_ref()?;
        Some(SheetRef {
            kind: kind.clone(),
            key: key.clone(),
        })
    }

    /// Adds the rows that follow these. Returns false, and adds nothing, when `more` does
    /// not have the same columns.
    pub fn append(&mut self, more: ListPage) -> bool {
        if more.columns != self.columns {
            return false;
        }
        // `keys` may be shorter than `rows`. Line them up, so the new keys stay with the new rows.
        let keep_row_keys = !self.row_keys.is_empty() || !more.row_keys.is_empty();
        self.keys.resize(self.rows.len(), Vec::new());
        if keep_row_keys {
            self.row_keys
                .resize(self.rows.len(), serde_json::Value::Null);
        }
        self.rows.extend(more.rows);
        self.keys.extend(more.keys);
        if keep_row_keys {
            self.row_keys.extend(more.row_keys);
            self.row_keys
                .resize(self.rows.len(), serde_json::Value::Null);
        } else {
            self.row_keys.clear();
        }
        true
    }

    /// The column that names each row: the first one that holds text.
    pub fn name_column(&self) -> Option<usize> {
        self.columns
            .iter()
            .position(|column| column.kind == ColumnKind::Text)
    }

    /// The column whose figure always stays on screen: the last one that holds a number.
    pub fn figure_column(&self) -> Option<usize> {
        self.columns
            .iter()
            .rposition(|column| column.kind == ColumnKind::Number)
    }

    /// How much room each column asks for, in the order of `columns`. Only the first rows
    /// count, so the columns stay where they are when more rows are added.
    pub fn rooms(&self) -> Vec<ColumnRoom> {
        let name_column = self.name_column();
        self.columns
            .iter()
            .enumerate()
            .map(|(i, column)| {
                let name_len = column.name.chars().count();
                let longest = self
                    .rows
                    .iter()
                    .take(ROOM_ROWS)
                    .filter_map(|row| row.get(i))
                    .filter_map(|cell| cell.as_ref())
                    .map(|text| text.chars().count())
                    .max()
                    .unwrap_or(0)
                    .max(name_len);
                if name_column == Some(i) {
                    ColumnRoom::Share(1.3)
                } else {
                    match column.kind {
                        ColumnKind::Number => ColumnRoom::Fixed(longest.clamp(8, 16) as u32),
                        ColumnKind::Date => ColumnRoom::Fixed(longest.clamp(8, 18) as u32),
                        ColumnKind::Flag => ColumnRoom::Fixed(name_len.clamp(4, 12) as u32),
                        ColumnKind::Text if longest <= 14 => {
                            ColumnRoom::Fixed(longest.max(6) as u32)
                        }
                        ColumnKind::Text => ColumnRoom::Share(longest.min(48) as f32 / 14.0),
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_follow_what_each_column_holds() {
        let page = ListPage {
            columns: vec![
                ListColumn {
                    name: "id".to_string(),
                    kind: ColumnKind::Number,
                    sheet: None,
                },
                ListColumn {
                    name: "Customer".to_string(),
                    kind: ColumnKind::Text,
                    sheet: None,
                },
                ListColumn {
                    name: "Stage".to_string(),
                    kind: ColumnKind::Text,
                    sheet: None,
                },
                ListColumn {
                    name: "Last note".to_string(),
                    kind: ColumnKind::Text,
                    sheet: None,
                },
                ListColumn {
                    name: "Value".to_string(),
                    kind: ColumnKind::Number,
                    sheet: None,
                },
                ListColumn {
                    name: "Signed".to_string(),
                    kind: ColumnKind::Flag,
                    sheet: None,
                },
                ListColumn {
                    name: "Due".to_string(),
                    kind: ColumnKind::Date,
                    sheet: None,
                },
                ListColumn {
                    name: "Seen".to_string(),
                    kind: ColumnKind::Date,
                    sheet: None,
                },
            ],
            rows: vec![
                vec![
                    Some("1".to_string()),
                    Some("Crestline Roof".to_string()),
                    Some("Quote sent".to_string()),
                    Some("Wants gutters included, no Friday visits".to_string()),
                    Some("$6,500".to_string()),
                    Some("true".to_string()),
                    Some("Dec 20".to_string()),
                    Some("Dec 18, 9:12 am".to_string()),
                ],
                vec![
                    Some("2".to_string()),
                    Some("Harbor Plumbing".to_string()),
                    Some("New".to_string()),
                    None,
                    Some("$1,234,567,890.00".to_string()),
                    Some("false".to_string()),
                ],
            ],
            keys: Vec::new(),
            edit: None,
            row_keys: Vec::new(),
            matching: None,
        };

        assert_eq!(page.name_column(), Some(1));
        assert_eq!(
            page.rooms(),
            vec![
                ColumnRoom::Fixed(8),
                ColumnRoom::Share(1.3),
                ColumnRoom::Fixed(10),
                ColumnRoom::Share(40.0 / 14.0),
                ColumnRoom::Fixed(16),
                ColumnRoom::Fixed(6),
                ColumnRoom::Fixed(8),
                ColumnRoom::Fixed(15),
            ]
        );
    }

    #[test]
    fn columns_leave_from_the_far_end_when_room_runs_out() {
        let rooms = [
            ColumnRoom::Share(1.3),
            ColumnRoom::Fixed(12),
            ColumnRoom::Share(32.0 / 14.0),
            ColumnRoom::Fixed(12),
            ColumnRoom::Fixed(6),
            ColumnRoom::Fixed(8),
        ];
        let always = [Some(0), Some(5)];
        let fit = |chars| columns_that_fit(&rooms, &always, chars);
        assert_eq!(fit(180), vec![true; 6]);
        assert_eq!(fit(102), vec![true; 6]);
        assert_eq!(fit(101), vec![true, true, true, true, false, true]);
        assert_eq!(fit(80), vec![true, true, true, false, false, true]);
        assert_eq!(fit(60), vec![true, true, false, false, false, true]);
        assert_eq!(fit(40), vec![true, false, false, false, false, true]);
        assert_eq!(fit(0), vec![true, false, false, false, false, true]);
    }

    #[test]
    fn appended_rows_keep_their_own_keys() {
        let columns = vec![ListColumn {
            name: "Customer".to_string(),
            kind: ColumnKind::Text,
            sheet: Some("customer".to_string()),
        }];
        let row = |text: &str| vec![Some(text.to_string())];
        let mut page = ListPage {
            columns: columns.clone(),
            rows: vec![row("Crestline Roof")],
            keys: Vec::new(),
            edit: None,
            row_keys: Vec::new(),
            matching: None,
        };

        assert!(page.append(ListPage {
            columns: columns.clone(),
            rows: vec![row("Harbor Plumbing")],
            keys: vec![row("7")],
            edit: None,
            row_keys: Vec::new(),
            matching: None,
        }));
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.opens(0, 0), None);
        assert_eq!(
            page.opens(1, 0),
            Some(SheetRef {
                kind: "customer".to_string(),
                key: "7".to_string(),
            })
        );

        let other = vec![ListColumn {
            name: "Job".to_string(),
            kind: ColumnKind::Text,
            sheet: None,
        }];
        assert!(!page.append(ListPage {
            columns: other,
            rows: vec![row("Storm check")],
            keys: Vec::new(),
            edit: None,
            row_keys: Vec::new(),
            matching: None,
        }));
        assert_eq!(page.rows.len(), 2);
    }

    #[test]
    fn appended_rows_keep_their_row_keys_in_step() {
        let columns = vec![ListColumn {
            name: "Customer".to_string(),
            kind: ColumnKind::Text,
            sheet: None,
        }];
        let row = |text: &str| vec![Some(text.to_string())];
        let mut page = ListPage {
            columns: columns.clone(),
            rows: vec![row("Crestline Roof")],
            keys: Vec::new(),
            edit: None,
            row_keys: vec![serde_json::json!({"id": 1})],
            matching: None,
        };
        assert!(page.append(ListPage {
            columns: columns.clone(),
            rows: vec![row("Harbor Plumbing")],
            keys: Vec::new(),
            edit: None,
            row_keys: vec![serde_json::json!({"id": 2})],
            matching: None,
        }));
        assert_eq!(page.row_keys.len(), 2);
        assert_eq!(page.row_keys[1], serde_json::json!({"id": 2}));
        let mut plain = ListPage {
            columns,
            rows: vec![row("A")],
            keys: Vec::new(),
            edit: None,
            row_keys: Vec::new(),
            matching: None,
        };
        assert!(plain.append(ListPage {
            columns: vec![ListColumn {
                name: "Customer".to_string(),
                kind: ColumnKind::Text,
                sheet: None,
            }],
            rows: vec![row("B")],
            keys: Vec::new(),
            edit: None,
            row_keys: Vec::new(),
            matching: None,
        }));
        assert!(plain.row_keys.is_empty());
    }
}
