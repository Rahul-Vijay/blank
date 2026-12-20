//! Reading the history of a sheet's own row.

use anyhow::Context;
use blank_core::{
    EditDecl, History, HistoryChange, HistoryEntry, HistoryWhat, HistoryWho, Json, Origin, RowRef,
    SheetRef, parse_json,
};
use sqlx::PgConnection;

use crate::Database;
use crate::edits::{HandDecl, origin_declaration};

type RawHistoryRow = (String, String, String, String);

impl Database {
    /// Reads what has happened to `row`, newest first, when `from` is a sheet whose own
    /// `"row"` declaration names that row. Anything else gives no entries.
    pub fn history(
        &self,
        from: Origin,
        row: RowRef,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = anyhow::Result<History>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let Origin::Sheet { at } = &from else {
                return Ok(empty_history());
            };
            let prepared = crate::lists::read_only(&db, async |conn| {
                let Some(declaration) = origin_declaration(&mut *conn, &from).await? else {
                    return Ok(None);
                };
                let labels = field_labels(&mut *conn, at, &declaration).await?;
                Ok(Some((declaration, labels)))
            })
            .await
            .context("read what the sheet declares for its row")?;
            let Some((declaration, labels)) = prepared else {
                return Ok(empty_history());
            };
            let Some(sheet_key) = declaration.sheet_row_key.as_ref() else {
                return Ok(empty_history());
            };
            if row.table != declaration.table || !same_key(&row.key, sheet_key) {
                return Ok(empty_history());
            }

            let take = i64::from(limit.min(50));
            let fetch = take + 1;
            let rows: Vec<RawHistoryRow> = sqlx::query_as(
                "SELECT to_char(h.at, CASE WHEN date_part('year', h.at) = date_part('year', current_date) \
                                            THEN 'Mon FMDD, FMHH12:MI am' ELSE 'Mon FMDD, YYYY' END), \
                        h.who, h.what, h.changes::text \
                   FROM blank_core.row_history h \
                  WHERE h.table_name = $1 \
                    AND (SELECT jsonb_object_agg(e.key, e.value #>> '{}' ORDER BY e.key) \
                           FROM jsonb_each(h.row_key) AS e) \
                      = (SELECT jsonb_object_agg(e.key, e.value #>> '{}' ORDER BY e.key) \
                           FROM jsonb_each($2::jsonb) AS e) \
                  ORDER BY h.at DESC, h.id DESC \
                  LIMIT $3 OFFSET $4",
            )
            .bind(&declaration.table)
            .bind(sheet_key.to_string())
            .bind(fetch)
            .bind(i64::from(offset))
            .fetch_all(db.core())
            .await
            .context("read the row's history")?;
            let more = rows.len() > usize::try_from(take).unwrap_or(0);
            let mut entries = Vec::new();
            for (at, who, what, changes) in rows.into_iter().take(usize::try_from(take).unwrap_or(0))
            {
                let Some(who) = read_who(&who) else {
                    continue;
                };
                let Some(what) = read_what(&what) else {
                    continue;
                };
                let mut named = Vec::new();
                let mut others = 0u32;
                if what == HistoryWhat::Changed {
                    let map = match parse_json(&changes) {
                        Some(Json::Object(map)) => map,
                        _ => Default::default(),
                    };
                    for (column, label) in &labels {
                        if let Some(Json::Object(change)) = map.get(column) {
                            named.push(HistoryChange {
                                label: label.clone(),
                                before: raw_value(change.get("before")),
                                after: raw_value(change.get("after")),
                            });
                        }
                    }
                    others = map
                        .keys()
                        .filter(|column| !labels.iter().any(|(named, _)| named == *column))
                        .count()
                        .try_into()
                        .unwrap_or(u32::MAX);
                }
                entries.push(HistoryEntry {
                    at,
                    who,
                    what,
                    changes: named,
                    others,
                });
            }
            Ok(History { entries, more })
        })
    }
}

/// A history with nothing in it.
fn empty_history() -> History {
    History {
        entries: Vec::new(),
        more: false,
    }
}

/// The sheet's declared fields, each with its label, in the order the sheet lists them,
/// for the columns the declaration accepts.
async fn field_labels(
    conn: &mut PgConnection,
    at: &SheetRef,
    declaration: &HandDecl,
) -> anyhow::Result<Vec<(String, String)>> {
    let built: Option<String> = sqlx::query_scalar("SELECT blank.sheet($1, $2)::text")
        .bind(&at.kind)
        .bind(&at.key)
        .fetch_one(&mut *conn)
        .await
        .context("read the sheet's fields")?;
    let Some(Json::Object(built)) = built.as_deref().and_then(parse_json) else {
        return Ok(Vec::new());
    };
    let mut labels: Vec<(String, String)> = Vec::new();
    if let Some(Json::Array(items)) = built.get("fields") {
        for item in items {
            let Some(item) = item.as_object() else {
                continue;
            };
            let label = match item.get("label") {
                Some(Json::String(label)) if !label.is_empty() => label.clone(),
                Some(Json::Number(number)) => number.to_string(),
                _ => continue,
            };
            let Some(declared) = EditDecl::read(item.get("edit")) else {
                continue;
            };
            if !declaration
                .columns
                .iter()
                .any(|column| column.table_column == declared.column)
            {
                continue;
            }
            if labels.iter().any(|(column, _)| column == &declared.column) {
                continue;
            }
            labels.push((declared.column, label));
        }
    }
    Ok(labels)
}

/// Whether two key objects name the same row, comparing each column's value written as
/// text.
fn same_key(left: &Json, right: &Json) -> bool {
    let (Json::Object(left), Json::Object(right)) = (left, right) else {
        return false;
    };
    left.len() == right.len()
        && left.iter().all(|(column, value)| {
            right
                .get(column)
                .is_some_and(|other| key_text(value) == key_text(other))
        })
}

/// A key column's value written as text.
fn key_text(value: &Json) -> Option<String> {
    match value {
        Json::String(text) => Some(text.clone()),
        Json::Number(number) => Some(number.to_string()),
        Json::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Reads a history entry's kind of doing.
fn read_who(text: &str) -> Option<HistoryWho> {
    match text {
        "you" => Some(HistoryWho::You),
        "ai" => Some(HistoryWho::Ai),
        "undo" => Some(HistoryWho::Undo),
        _ => None,
    }
}

/// Reads a history entry's kind of change.
fn read_what(text: &str) -> Option<HistoryWhat> {
    match text {
        "added" => Some(HistoryWhat::Added),
        "changed" => Some(HistoryWhat::Changed),
        "deleted" => Some(HistoryWhat::Deleted),
        _ => None,
    }
}

/// A stored value as text, before it is made ready to read.
fn raw_value(value: Option<&Json>) -> String {
    match value {
        None | Some(Json::Null) => String::new(),
        Some(Json::String(text)) => text.clone(),
        Some(Json::Number(number)) => number.to_string(),
        Some(Json::Bool(flag)) => flag.to_string(),
        Some(other) => other.to_string(),
    }
}
