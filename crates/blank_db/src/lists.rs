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

/// Runs `work` on an org connection inside a read-only transaction with a statement
/// timeout, then closes the connection instead of returning it to the pool.
async fn read_only<T>(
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
}
