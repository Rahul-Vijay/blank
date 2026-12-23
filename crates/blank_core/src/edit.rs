//! The kinds of value a person edits by hand, the row a change is about, and where in the
//! window the person made it. Plain data, filled in by whatever reads the workspace.

use serde::{Deserialize, Serialize};

use crate::SheetRef;

pub use serde_json::{Map as JsonMap, Value as Json};

/// Reads JSON text, giving `None` when it is not JSON.
pub fn parse_json(text: &str) -> Option<Json> {
    serde_json::from_str(text).ok()
}

/// The kind of value a table column holds, which decides how a person edits it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Text,
    LongText,
    Number,
    Money,
    Percent,
    Date,
    Moment,
    Flag,
    Choice,
    Link,
    Email,
    Phone,
    Web,
    File,
}

/// What the window needs to know to edit one column of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldSpec {
    /// The column of the table the field writes.
    pub column: String,
    pub kind: FieldKind,
    /// Whether the table needs a value and fills none by itself.
    pub required: bool,
    /// For a `choice`, the values it offers in order. Empty for every other kind.
    #[serde(default)]
    pub choices: Vec<String>,
}

/// Names one row of a table by its primary key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowRef {
    pub table: String,
    /// An object holding every column of the primary key and its value.
    pub key: Json,
}

/// Where in the window a person is changing something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Origin {
    /// In a list, named by its id.
    List { list: String },
    /// On a sheet.
    Sheet { at: SheetRef },
    /// On a page, named by its id.
    Page { page: String },
}

/// What a list lets a person change by hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEdit {
    /// The table a row of the list is.
    pub table: String,
    /// One entry for each of the list's columns: how it is edited, if it is.
    pub fields: Vec<Option<FieldSpec>>,
    /// Whether a person may add a row.
    pub can_add: bool,
    /// Whether a person may delete a row.
    pub can_delete: bool,
}

/// One column a list or sheet declares editable, as its JSON says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditDecl {
    /// The column of the table the field writes.
    pub column: String,
    /// A kind the declaration asks for, such as `long_text` or `money`.
    pub as_kind: Option<String>,
    /// The values a text column offers, when the declaration gives them.
    pub choices: Option<Vec<String>>,
    /// The column of another table that names a link's row, when the declaration gives it.
    pub label: Option<String>,
}

impl EditDecl {
    /// Reads the two forms of an `edit` declaration: a column name, or an object with
    /// `column` and optional `as`, `choices` and `label`. `None` when it names no column.
    /// A hint of the wrong shape is left out, never an error.
    pub fn read(value: Option<&Json>) -> Option<EditDecl> {
        let edit = match value? {
            Json::String(column) if !column.is_empty() => EditDecl {
                column: column.clone(),
                as_kind: None,
                choices: None,
                label: None,
            },
            Json::Object(object) => {
                let column = match object.get("column") {
                    Some(Json::String(column)) if !column.is_empty() => column.clone(),
                    _ => return None,
                };
                let as_kind = match object.get("as") {
                    Some(Json::String(kind)) if !kind.is_empty() => Some(kind.clone()),
                    _ => None,
                };
                let choices = object.get("choices").and_then(|choices| {
                    let items = choices.as_array()?;
                    items
                        .iter()
                        .map(|item| match item {
                            Json::String(choice) if !choice.is_empty() => Some(choice.clone()),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()
                });
                let label = match object.get("label") {
                    Some(Json::String(label)) if !label.is_empty() => Some(label.clone()),
                    _ => None,
                };
                EditDecl {
                    column,
                    as_kind,
                    choices,
                    label,
                }
            }
            _ => return None,
        };
        Some(edit)
    }

    /// A first guess at the field's spec from the declaration alone, before the table's
    /// own types are read. A sheet read without a database uses it; the database replaces
    /// it with the column's real kind.
    pub fn draft_spec(&self) -> FieldSpec {
        let kind = if self.choices.is_some() {
            FieldKind::Choice
        } else {
            match self.as_kind.as_deref() {
                Some("long_text") => FieldKind::LongText,
                Some("email") => FieldKind::Email,
                Some("phone") => FieldKind::Phone,
                Some("web") => FieldKind::Web,
                Some("money") => FieldKind::Money,
                Some("percent") => FieldKind::Percent,
                Some("file") => FieldKind::File,
                _ => FieldKind::Text,
            }
        };
        let choices = if kind == FieldKind::Choice {
            self.choices.clone().unwrap_or_default()
        } else {
            Vec::new()
        };
        FieldSpec {
            column: self.column.clone(),
            kind,
            required: false,
            choices,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_declaration_reads_both_forms_leniently() {
        let short = Json::String("due_on".to_string());
        assert_eq!(
            EditDecl::read(Some(&short)).map(|decl| decl.column),
            Some("due_on".to_string())
        );
        let long = parse_json(
            r#"{"column": "project_id", "as": "long_text", "label": "name",
                "choices": ["One", "Two"]}"#,
        )
        .unwrap();
        let decl = EditDecl::read(Some(&long)).unwrap();
        assert_eq!(decl.column, "project_id");
        assert_eq!(decl.as_kind.as_deref(), Some("long_text"));
        assert_eq!(decl.label.as_deref(), Some("name"));
        assert_eq!(
            decl.choices,
            Some(vec!["One".to_string(), "Two".to_string()])
        );
        let wrong = parse_json(r#"{"column": "status", "choices": ["ok", 2]}"#).unwrap();
        let decl = EditDecl::read(Some(&wrong)).unwrap();
        assert_eq!(decl.column, "status");
        assert_eq!(decl.choices, None);
        assert_eq!(
            EditDecl::read(Some(&parse_json(r#"{"label": "x"}"#).unwrap())),
            None
        );
    }
}
