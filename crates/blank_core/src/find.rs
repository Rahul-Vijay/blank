//! Finding rows of a list: sorting, searching, filtering, saved views and a column's
//! values.

use serde::{Deserialize, Serialize};

/// How to order a list's rows: by one shown column, either way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortBy {
    /// The shown column's own name.
    pub column: String,
    /// True for the other way round, largest or last first.
    #[serde(default)]
    pub descending: bool,
}

/// One condition every matching row must hold.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    /// A shown column's own name, or the list's scope column.
    pub column: String,
    /// The values to keep, written as plain text. Empty keeps every value.
    #[serde(default)]
    pub keep: Vec<String>,
    /// The start of a range, both ends included, for a number, a day or a moment.
    #[serde(default)]
    pub from: Option<String>,
    /// The end of a range, both ends included, for a number, a day or a moment.
    #[serde(default)]
    pub to: Option<String>,
}

/// A view a list's comment saves for the person to pick.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedView {
    /// The name people see.
    pub name: String,
    /// The filters the view keeps.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// How the view sorts, when it sorts.
    #[serde(default)]
    pub sort: Option<SortBy>,
}

/// One of a column's values, written as plain text, with how many rows hold it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueCount {
    /// The value as plain text; the empty text stands for an empty value.
    pub value: String,
    /// How many rows hold it.
    pub count: u64,
}

/// What a read of a list asks beyond its page: a sort, a search and filters. It has no
/// `Debug`, so that a search text or a filter's values are never printed by accident.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListQuery {
    /// How to order the rows. `None` keeps the view's own order.
    #[serde(default)]
    pub sort: Option<SortBy>,
    /// Words a person typed. Only the first 200 characters count.
    #[serde(default)]
    pub search: Option<String>,
    /// The conditions every matching row must hold.
    #[serde(default)]
    pub filters: Vec<Filter>,
}

/// The most saved views a list keeps.
const MOST_SAVED_VIEWS: usize = 8;

impl SavedView {
    /// Reads the saved views a list declares from its `"views"` JSON, leniently, keeping
    /// only those that name a shown column and at most eight.
    pub fn read_all(views: Option<&crate::Json>, shown: &[String]) -> Vec<SavedView> {
        let Some(crate::Json::Array(items)) = views else {
            return Vec::new();
        };
        let mut kept = Vec::new();
        for item in items {
            let Some(object) = item.as_object() else {
                continue;
            };
            let name = match object.get("name") {
                Some(crate::Json::String(name)) if !name.is_empty() => name.clone(),
                _ => continue,
            };
            let mut filters = Vec::new();
            let mut known = true;
            if let Some(crate::Json::Array(items)) = object.get("filters") {
                for item in items {
                    let Some(declared) = item.as_object() else {
                        continue;
                    };
                    let column = match declared.get("column") {
                        Some(crate::Json::String(column)) if !column.is_empty() => column.clone(),
                        _ => continue,
                    };
                    if !shown.contains(&column) {
                        known = false;
                        break;
                    }
                    let keep = match declared.get("keep") {
                        Some(crate::Json::Array(values)) => values
                            .iter()
                            .filter_map(|value| match value {
                                crate::Json::String(value) => Some(value.clone()),
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    let from = string_option(declared.get("from"));
                    let to = string_option(declared.get("to"));
                    filters.push(Filter {
                        column,
                        keep,
                        from,
                        to,
                    });
                }
            }
            if !known {
                continue;
            }
            let mut sort = None;
            if let Some(crate::Json::Object(declared)) = object.get("sort")
                && let Some(crate::Json::String(column)) = declared.get("column")
                && !column.is_empty()
            {
                if !shown.contains(column) {
                    continue;
                }
                let descending =
                    matches!(declared.get("descending"), Some(crate::Json::Bool(true)));
                sort = Some(SortBy {
                    column: column.clone(),
                    descending,
                });
            }
            kept.push(SavedView {
                name,
                filters,
                sort,
            });
            if kept.len() == MOST_SAVED_VIEWS {
                break;
            }
        }
        kept
    }
}

/// Reads a JSON string when it has one.
fn string_option(value: Option<&crate::Json>) -> Option<String> {
    match value {
        Some(crate::Json::String(text)) => Some(text.clone()),
        _ => None,
    }
}
