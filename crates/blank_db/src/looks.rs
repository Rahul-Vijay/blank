//! How a person arranges a list's columns for themselves.

use anyhow::Context;
use blank_core::{Json, ListLook, parse_json};
use sqlx::PgConnection;

use crate::Database;

/// Reads one list's look, or the empty look when the person has not arranged it.
pub(crate) async fn read_look(conn: &mut PgConnection, list_id: &str) -> anyhow::Result<ListLook> {
    let raw: Option<String> = sqlx::query_scalar("SELECT blank.list_look($1)::text")
        .bind(list_id)
        .fetch_one(&mut *conn)
        .await
        .context("read the list's look")?;
    let value: Option<Json> = raw.as_deref().and_then(parse_json);
    Ok(ListLook::from_json(value.as_ref()))
}

/// The indices of the view's shown columns in the order the person reads them, without
/// the columns they hid.
pub(crate) fn places(look: &ListLook, columns: &[String]) -> Vec<usize> {
    look.shown(columns)
}

/// Puts one row's cells or keys in the order the person sees the columns.
pub(crate) fn ordered_cells(places: &[usize], cells: &[Option<String>]) -> Vec<Option<String>> {
    places
        .iter()
        .map(|&place| cells.get(place).cloned().unwrap_or(None))
        .collect()
}

/// How arranging a list's columns went.
pub struct LookArranged {
    /// True when the look was kept.
    pub done: bool,
    /// One plain sentence for the person when it was refused.
    pub refusal: Option<String>,
    /// A short fixed word for a log line that says how it stands.
    pub kind: &'static str,
}

impl LookArranged {
    /// A look that was kept.
    fn kept() -> LookArranged {
        LookArranged {
            done: true,
            refusal: None,
            kind: "done",
        }
    }

    /// A refusal, with the plain sentence and its fixed word for a log line.
    fn refused(why: blank_core::LookRefusal) -> LookArranged {
        LookArranged {
            done: false,
            refusal: Some(why.sentence().to_string()),
            kind: why.kind(),
        }
    }
}

impl Database {
    /// Reads how a person arranged one list's columns for themselves. Empty when they
    /// never arranged it or the list is gone.
    pub fn list_look(
        &self,
        list: String,
    ) -> impl Future<Output = anyhow::Result<ListLook>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| {
                let look = read_look(&mut *conn, &list).await?;
                let views = crate::lists::list_views(&mut *conn, &list).await?;
                Ok(look.clean_views(&views))
            })
            .await
            .context("read the list's look")
        })
    }

    /// Keeps how a person arranged one list's columns, cleaned against the list's shown
    /// columns. Refuses to hide every column or to show two under one name, and keeps the
    /// look that was there. An empty look removes the arrangement.
    pub fn arrange(
        &self,
        list: String,
        look: ListLook,
    ) -> impl Future<Output = anyhow::Result<LookArranged>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let columns: Vec<String> =
                sqlx::query_scalar("SELECT name FROM blank.list_columns($1)")
                    .bind(&list)
                    .fetch_all(db.org())
                    .await
                    .context("read the list's shown columns")?;
            let cleaned = match look.arrange(&columns) {
                Ok(cleaned) => cleaned,
                Err(why) => return Ok(LookArranged::refused(why)),
            };
            let views = crate::lists::read_only(&db, async |conn| {
                crate::lists::list_views(&mut *conn, &list).await
            })
            .await
            .context("read the list's views")?;
            let cleaned = cleaned.clean_views(&views);
            if cleaned.is_empty() {
                sqlx::query("DELETE FROM blank_core.list_looks WHERE list_id = $1")
                    .bind(&list)
                    .execute(db.core())
                    .await
                    .context("remove the list's look")?;
            } else {
                let look = cleaned.to_json().context("write the look as JSON")?;
                sqlx::query(
                    "INSERT INTO blank_core.list_looks (list_id, look) VALUES ($1, $2::jsonb) \
                     ON CONFLICT (list_id) DO UPDATE SET look = EXCLUDED.look, set_at = now()",
                )
                .bind(&list)
                .bind(look.to_string())
                .execute(db.core())
                .await
                .context("keep the list's look")?;
            }
            Ok(LookArranged::kept())
        })
    }
}
