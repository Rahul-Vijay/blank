use crate::Database;
use crate::dry_run::refusal_message;
use crate::lists::read_only;
use anyhow::Context;
use sqlx::AssertSqlSafe;

/// The most rows one read gives.
pub const MOST_READ_ROWS: u32 = 500;

/// The most characters of one row a read gives. A longer row is cut.
const MOST_ROW_CHARS: usize = 20_000;

/// The rows a read gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRows {
    /// One JSON object for each row, as text, with the columns in the order the query
    /// names them.
    pub rows: Vec<String>,
    /// Whether the query has more rows than were asked for.
    pub more: bool,
    /// Whether a row was too long and was cut. A cut row is not whole JSON.
    pub cut: bool,
}

/// What became of a read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    Rows(ReadRows),
    /// The database refused the query, and this is why. Nothing was read.
    Refused(String),
}

impl Database {
    /// The workspace in words: its tables, types, lists and sheets, the facts it handles,
    /// and its other functions and views.
    pub fn workspace_map(&self) -> impl Future<Output = anyhow::Result<String>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let map: String = sqlx::query_scalar("SELECT blank.workspace()")
                    .fetch_one(&mut *conn)
                    .await
                    .context("read the workspace's map")?;
                Ok(map)
            })
            .await
        })
    }

    /// Everything about the things in the workspace that have this name, as the statements
    /// that make them. `None` when the workspace has nothing with this name.
    pub fn workspace_item(
        &self,
        name: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<Option<String>>> + Send + 'static {
        let name = name.into();
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let item: Option<String> = sqlx::query_scalar("SELECT blank.workspace_item($1)")
                    .bind(&name)
                    .fetch_one(&mut *conn)
                    .await
                    .context("read a thing of the workspace by name")?;
                Ok(item)
            })
            .await
        })
    }

    /// Runs one query that reads the workspace, as role org inside a read-only
    /// transaction, and gives at most `limit` of its rows. The query is whatever an AI
    /// wrote, so it can only read: one that would change something is refused.
    pub fn read_rows(
        &self,
        sql: impl Into<String>,
        limit: u32,
    ) -> impl Future<Output = anyhow::Result<ReadOutcome>> + Send + 'static {
        let sql = sql.into();
        let db = self.clone();
        self.run(async move {
            let limit = limit.clamp(1, MOST_READ_ROWS);
            // The query is read as a table, so it can only be something that gives rows.
            // A semicolon at its end would close it early. A comment at its end must not
            // swallow what follows it, so that goes on a line of its own.
            let asked = sql.trim_end_matches(|c: char| c == ';' || c.is_whitespace());
            let wrapped = format!(
                "SELECT left(row_to_json(q)::text, {}) \
                 FROM (SELECT * FROM ({asked}\n) AS given LIMIT $1) AS q",
                MOST_ROW_CHARS + 1
            );
            read_only(&db, async |conn| {
                // The limit is bound, so the statement is prepared, and a prepared
                // statement is never more than one command.
                let read: Result<Vec<String>, sqlx::Error> =
                    sqlx::query_scalar(AssertSqlSafe(wrapped))
                        .bind(i64::from(limit) + 1)
                        .fetch_all(&mut *conn)
                        .await;
                let mut rows = match read {
                    Ok(rows) => rows,
                    Err(sqlx::Error::Database(database)) => {
                        return Ok(ReadOutcome::Refused(refusal_message(database.as_ref())));
                    }
                    Err(error) => return Err(error).context("read rows of the workspace"),
                };
                let most = limit as usize;
                let more = rows.len() > most;
                rows.truncate(most);
                let mut cut = false;
                for row in &mut rows {
                    if let Some((end, _)) = row.char_indices().nth(MOST_ROW_CHARS) {
                        row.truncate(end);
                        cut = true;
                    }
                }
                Ok(ReadOutcome::Rows(ReadRows { rows, more, cut }))
            })
            .await
        })
    }
}
