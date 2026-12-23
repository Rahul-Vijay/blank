//! Reading the history of a sheet's own row.

use std::collections::HashMap;

use anyhow::Context;
use blank_core::{
    EditDecl, FieldKind, History, HistoryChange, HistoryEntry, HistoryWhat, HistoryWho, Json,
    JsonMap, Origin, RowRef, SheetRef, parse_json,
};
use sqlx::PgConnection;

use crate::Database;
use crate::edits::{HandColumn, HandDecl, link_target, origin_declaration};

/// The most entries one call gives whatever `limit` says.
const MAX_ENTRIES: u32 = 50;

/// The patterns `blank.list_rows` uses for days, moments and numbers.
const DATE_SAME_YEAR: &str = "Mon FMDD";
const DATE_OTHER_YEAR: &str = "Mon FMDD, YYYY";
const MOMENT_SAME_YEAR: &str = "Mon FMDD, FMHH12:MI am";
const MOMENT_OTHER_YEAR: &str = "Mon FMDD, YYYY";
const INTEGER_PATTERN: &str = "FM999,999,999,999,999,990";
const NUMBER_PATTERN: &str = "FM999,999,999,999,999,990.999999";

type RawHistoryRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    bool,
);

/// A table column's SQL type and what a link column points at, looked up once per read.
#[derive(Default)]
struct FormatCache {
    type_names: HashMap<String, String>,
    link_targets: HashMap<String, Option<(String, String, String)>>,
}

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

            let take = i64::from(limit.min(MAX_ENTRIES));
            let fetch = take + 1;
            let rows: Vec<RawHistoryRow> = sqlx::query_as(
                "SELECT to_char(h.at, CASE WHEN date_part('year', h.at) = date_part('year', current_date) \
                                            THEN 'Mon FMDD, FMHH12:MI am' ELSE 'Mon FMDD, YYYY' END), \
                        h.who, h.what, h.changes::text, h.person, \
                        shobj_description(r.oid, 'pg_authid'), r.rolname IS NOT NULL \
                   FROM blank_core.row_history h \
                   LEFT JOIN pg_catalog.pg_roles r ON r.rolname = h.person \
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
            let reader = db.person().to_string();
            let entries = crate::lists::read_only(&db, async |conn| {
                let mut cache = FormatCache::default();
                let mut entries = Vec::new();
                for (at, who, what, changes, person, comment, exists) in
                    rows.into_iter().take(usize::try_from(take).unwrap_or(0))
                {
                    let Some(who) = read_who(&who) else {
                        continue;
                    };
                    let Some(what) = read_what(&what) else {
                        continue;
                    };
                    let person =
                        other_person(person.as_deref(), comment.as_deref(), exists, &reader);
                    let mut named = Vec::new();
                    let mut others = 0u32;
                    if what == HistoryWhat::Changed {
                        let map = match parse_json(&changes) {
                            Some(Json::Object(map)) => map,
                            _ => Default::default(),
                        };
                        for (column, label) in &labels {
                            let Some(Json::Object(change)) = map.get(column) else {
                                continue;
                            };
                            let Some(declared) = declaration
                                .columns
                                .iter()
                                .find(|declared| &declared.table_column == column)
                            else {
                                continue;
                            };
                            let before = format_value(
                                &mut *conn,
                                &declaration.table,
                                declared,
                                change.get("before").unwrap_or(&Json::Null),
                                &mut cache,
                            )
                            .await?;
                            let after = format_value(
                                &mut *conn,
                                &declaration.table,
                                declared,
                                change.get("after").unwrap_or(&Json::Null),
                                &mut cache,
                            )
                            .await?;
                            named.push(HistoryChange {
                                label: label.clone(),
                                before,
                                after,
                            });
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
                        person,
                        what,
                        changes: named,
                        others,
                    });
                }
                Ok::<_, anyhow::Error>(entries)
            })
            .await
            .context("format the row's history")?;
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

/// The name shown for whoever made a line of history, or `None` when it was the person
/// reading it or a line from before. A role's comment is its name; a role without one is
/// its login with its first letter in capitals, and a login that is gone is left as written.
fn other_person(
    login: Option<&str>,
    comment: Option<&str>,
    exists: bool,
    reader: &str,
) -> Option<String> {
    let login = login?;
    if login.is_empty() || login == reader {
        return None;
    }
    if let Some(comment) = comment.filter(|comment| !comment.is_empty()) {
        return Some(comment.to_string());
    }
    if !exists {
        return Some(login.to_string());
    }
    let mut chars = login.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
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

/// Makes a stored value ready to read by the column's own type, cut at 80 characters.
async fn format_value(
    conn: &mut PgConnection,
    table: &str,
    column: &HandColumn,
    value: &Json,
    cache: &mut FormatCache,
) -> anyhow::Result<String> {
    if is_empty(value) {
        return Ok(String::new());
    }
    let shown = match column.spec.kind {
        FieldKind::Date => shown_by_database(conn, table, column, value, |col| {
            format!(
                "to_char(r.{col}, CASE WHEN date_part('year', r.{col}) = date_part('year', current_date) \
                 THEN '{DATE_SAME_YEAR}' ELSE '{DATE_OTHER_YEAR}' END)"
            )
        })
        .await?,
        FieldKind::Moment => shown_by_database(conn, table, column, value, |col| {
            format!(
                "to_char(r.{col}, CASE WHEN date_part('year', r.{col}) = date_part('year', current_date) \
                 THEN '{MOMENT_SAME_YEAR}' ELSE '{MOMENT_OTHER_YEAR}' END)"
            )
        })
        .await?,
        FieldKind::Number | FieldKind::Money | FieldKind::Percent => {
            let type_name = column_type_name(conn, table, &column.table_column, cache).await?;
            let integer = matches!(type_name.as_str(), "int2" | "int4" | "int8");
            shown_by_database(conn, table, column, value, |col| {
                if integer {
                    format!("to_char(r.{col}, '{INTEGER_PATTERN}')")
                } else {
                    format!("rtrim(to_char(r.{col}, '{NUMBER_PATTERN}'), '.')")
                }
            })
            .await?
        }
        FieldKind::Flag => match value {
            Json::Bool(true) => "Yes".to_string(),
            Json::Bool(false) => "No".to_string(),
            other => scalar_text(other),
        },
        FieldKind::Link => link_text(conn, table, column, value, cache).await?,
        FieldKind::File => file_value_name(value),
        _ => scalar_text(value),
    };
    Ok(shown.chars().take(80).collect())
}

/// The name a stored file value shows: its last part inside the files folder, or empty when
/// the value could leave that folder.
fn file_value_name(value: &Json) -> String {
    let Json::String(text) = value else {
        return String::new();
    };
    if text.is_empty()
        || text.contains('\0')
        || text.starts_with('/')
        || text.starts_with('\\')
        || text.as_bytes().get(1) == Some(&b':')
    {
        return String::new();
    }
    let parts: Vec<&str> = text.split('/').collect();
    if parts
        .iter()
        .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return String::new();
    }
    parts
        .last()
        .map(|part| part.to_string())
        .unwrap_or_default()
}

/// Whether a stored value is empty.
fn is_empty(value: &Json) -> bool {
    matches!(value, Json::Null) || matches!(value, Json::String(text) if text.is_empty())
}

/// A stored value as text, as it is stored.
fn scalar_text(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        Json::Number(number) => number.to_string(),
        Json::Bool(flag) => flag.to_string(),
        other => other.to_string(),
    }
}

/// Formats one value through its own table column, so days, moments and numbers are shown
/// with the same patterns a list uses.
async fn shown_by_database(
    conn: &mut PgConnection,
    table: &str,
    column: &HandColumn,
    value: &Json,
    expression: impl FnOnce(&str) -> String,
) -> anyhow::Result<String> {
    let table_ident = quote_ident(table);
    let col_ident = quote_ident(&column.table_column);
    let expr = expression(&col_ident);
    let mut object = JsonMap::new();
    object.insert(column.table_column.clone(), value.clone());
    let doc = Json::Object(object).to_string();
    // Every table and column name in `sql` was checked against the catalog and quoted;
    // the value is bound.
    let sql = format!(
        "SELECT ({expr})::text FROM jsonb_populate_record(NULL::org.{table_ident}, $1::jsonb) r"
    );
    let shown: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(doc)
        .fetch_one(&mut *conn)
        .await
        .context("format a row's value")?;
    Ok(shown.unwrap_or_default())
}

/// Reads a column's SQL type name, looking each column up once.
async fn column_type_name(
    conn: &mut PgConnection,
    table: &str,
    column: &str,
    cache: &mut FormatCache,
) -> anyhow::Result<String> {
    if let Some(name) = cache.type_names.get(column) {
        return Ok(name.clone());
    }
    let name: Option<String> = sqlx::query_scalar(
        "SELECT t.typname::text \
           FROM pg_catalog.pg_attribute a \
           JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
           JOIN pg_catalog.pg_type t ON t.oid = a.atttypid \
          WHERE c.relnamespace = 'org'::regnamespace AND c.relname = $1 \
            AND c.relkind IN ('r', 'p') AND a.attname = $2 \
            AND a.attnum > 0 AND NOT a.attisdropped \
          LIMIT 1",
    )
    .bind(table)
    .bind(column)
    .fetch_optional(&mut *conn)
    .await
    .context("read a column's type")?;
    let name = name.unwrap_or_default();
    cache.type_names.insert(column.to_string(), name.clone());
    Ok(name)
}

/// A link value as the label of the row it points to now, or its stored key when that row
/// is gone.
async fn link_text(
    conn: &mut PgConnection,
    table: &str,
    column: &HandColumn,
    value: &Json,
    cache: &mut FormatCache,
) -> anyhow::Result<String> {
    let target = match cache.link_targets.get(&column.table_column) {
        Some(target) => target.clone(),
        None => {
            let target = link_target(conn, table, &column.table_column, column.label.as_deref())
                .await?
                .map(|target| (target.table, target.key_column, target.label_column));
            cache
                .link_targets
                .insert(column.table_column.clone(), target.clone());
            target
        }
    };
    let Some((target_table, key_column, label_column)) = target else {
        return Ok(scalar_text(value));
    };
    let table_ident = quote_ident(&target_table);
    let key_ident = quote_ident(&key_column);
    let label_ident = quote_ident(&label_column);
    // Every table and column name in `sql` was checked against the catalog and quoted;
    // the key is bound.
    let sql = format!(
        "SELECT coalesce(t.{label_ident}::text, '') FROM org.{table_ident} t \
          WHERE to_jsonb(t.{key_ident}) = $1::jsonb LIMIT 1"
    );
    let label: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(value.to_string())
        .fetch_optional(&mut *conn)
        .await
        .context("read a link's label")?;
    Ok(label.unwrap_or_else(|| scalar_text(value)))
}

/// Quotes an identifier for SQL after it has been checked against the catalog.
fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
