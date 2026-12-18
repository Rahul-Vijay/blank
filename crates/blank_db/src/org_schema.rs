use crate::Database;
use anyhow::Context;

/// One thing in the org schema: a table, a column, a view, an index and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaItem {
    pub kind: String,
    pub name: String,
    pub definition: String,
}

pub(crate) async fn read(conn: &mut sqlx::PgConnection) -> anyhow::Result<Vec<SchemaItem>> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT kind, name, definition FROM blank.org_schema()")
            .fetch_all(conn)
            .await
            .context("read the org schema")?;
    Ok(rows
        .into_iter()
        .map(|(kind, name, definition)| SchemaItem {
            kind,
            name,
            definition,
        })
        .collect())
}

impl Database {
    /// Reads everything in the org schema.
    pub fn org_schema(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<SchemaItem>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let mut conn = db.org().acquire().await.context("take an org connection")?;
            read(&mut conn).await
        })
    }
}
