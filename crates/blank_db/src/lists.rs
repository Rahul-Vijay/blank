use crate::Database;
use crate::sheets::sheet_kinds;
use anyhow::Context;
use blank_core::{ColumnKind, ListColumn, ListPage, ListSummary};
use sqlx::PgConnection;

type PageRow = (Vec<Option<String>>, Vec<Option<String>>);

fn column_kind(text: &str) -> anyhow::Result<ColumnKind> {
    match text {
        "text" => Ok(ColumnKind::Text),
        "number" => Ok(ColumnKind::Number),
        "date" => Ok(ColumnKind::Date),
        "flag" => Ok(ColumnKind::Flag),
        other => anyhow::bail!("unknown column kind: {other}"),
    }
}

/// Runs `work` on an org connection inside a read-only transaction with a statement
/// timeout, then closes the connection instead of returning it to the pool.
pub(crate) async fn read_only<T>(
    db: &Database,
    work: impl AsyncFnOnce(&mut PgConnection) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let mut conn = db.org().acquire().await.context("take an org connection")?;
    let result: anyhow::Result<T> = async {
        let mut tx = sqlx::Connection::begin(&mut *conn)
            .await
            .context("begin the read transaction")?;
        sqlx::query("SET TRANSACTION READ ONLY")
            .execute(&mut *tx)
            .await
            .context("make the read transaction read only")?;
        sqlx::query("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *tx)
            .await
            .context("set the read statement timeout")?;
        let value = work(&mut tx).await?;
        tx.rollback()
            .await
            .context("roll back the read transaction")?;
        Ok(value)
    }
    .await;
    crate::close_quietly(conn).await;
    result
}

impl Database {
    /// The workspace's lists, in the order the top bar shows them.
    pub fn lists(&self) -> impl Future<Output = anyhow::Result<Vec<ListSummary>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let rows: Vec<(String, String, Option<i64>)> =
                    sqlx::query_as("SELECT id, name, row_count FROM blank.lists()")
                        .fetch_all(&mut *conn)
                        .await?;
                Ok(rows
                    .into_iter()
                    .map(|(id, name, count)| ListSummary {
                        id,
                        name,
                        count: count.and_then(|count| u64::try_from(count).ok()),
                    })
                    .collect())
            })
            .await
            .context("read the lists")
        })
    }

    /// Reads `limit` rows of a list, skipping the first `offset`.
    pub fn list_page(
        &self,
        id: impl Into<String>,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = anyhow::Result<ListPage>> + Send + 'static {
        let id = id.into();
        let limit = i32::try_from(limit).unwrap_or(i32::MAX);
        let offset = i32::try_from(offset).unwrap_or(i32::MAX);
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let kinds = sheet_kinds(&mut *conn).await?;
                let columns: Vec<(String, String, Option<String>)> =
                    sqlx::query_as("SELECT name, kind, sheet FROM blank.list_columns($1)")
                        .bind(&id)
                        .fetch_all(&mut *conn)
                        .await?;
                let columns = columns
                    .into_iter()
                    .map(|(name, kind, sheet)| {
                        Ok(ListColumn {
                            name,
                            kind: column_kind(&kind)?,
                            sheet: sheet.filter(|sheet| kinds.contains(sheet)),
                        })
                    })
                    .collect::<anyhow::Result<Vec<_>>>()?;
                let read: Vec<PageRow> =
                    sqlx::query_as("SELECT cells, keys FROM blank.list_rows($1, $2, $3)")
                        .bind(&id)
                        .bind(limit)
                        .bind(offset)
                        .fetch_all(&mut *conn)
                        .await?;
                let (rows, keys) = read.into_iter().unzip();
                Ok(ListPage {
                    columns,
                    rows,
                    keys,
                })
            })
            .await
            .context("read the list")
        })
    }
}
