use crate::Database;
use anyhow::Context;
use sqlx::PgConnection;

/// One of the workspace's lists, as the top bar shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    /// The name of its table or view in the org schema.
    pub id: String,
    /// The name people see.
    pub name: String,
    /// How many rows it holds. `None` when it could not be counted.
    pub count: Option<i64>,
}

/// What a list's column holds, which decides how the window lays it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Text,
    Number,
    Date,
    Flag,
}

impl ColumnKind {
    fn from_db(text: &str) -> anyhow::Result<Self> {
        match text {
            "text" => Ok(Self::Text),
            "number" => Ok(Self::Number),
            "date" => Ok(Self::Date),
            "flag" => Ok(Self::Flag),
            other => anyhow::bail!("unknown column kind: {other}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListColumn {
    /// The column's own name, which is also what people see above it.
    pub name: String,
    pub kind: ColumnKind,
}

/// Part of a list's rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPage {
    pub columns: Vec<ListColumn>,
    /// One entry per row, one cell per column. A cell is text ready to show, or `None` when it is empty.
    pub rows: Vec<Vec<Option<String>>>,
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
    pub fn lists(&self) -> impl Future<Output = anyhow::Result<Vec<List>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let rows: Vec<(String, String, Option<i64>)> =
                    sqlx::query_as("SELECT id, name, row_count FROM blank.lists()")
                        .fetch_all(&mut *conn)
                        .await?;
                Ok(rows
                    .into_iter()
                    .map(|(id, name, count)| List { id, name, count })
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
                let columns: Vec<(String, String)> =
                    sqlx::query_as("SELECT name, kind FROM blank.list_columns($1)")
                        .bind(&id)
                        .fetch_all(&mut *conn)
                        .await?;
                let columns = columns
                    .into_iter()
                    .map(|(name, kind)| {
                        Ok(ListColumn {
                            name,
                            kind: ColumnKind::from_db(&kind)?,
                        })
                    })
                    .collect::<anyhow::Result<Vec<_>>>()?;
                let rows: Vec<Vec<Option<String>>> =
                    sqlx::query_scalar("SELECT r FROM blank.list_rows($1, $2, $3) AS r")
                        .bind(&id)
                        .bind(limit)
                        .bind(offset)
                        .fetch_all(&mut *conn)
                        .await?;
                Ok(ListPage { columns, rows })
            })
            .await
            .context("read the list")
        })
    }
}
