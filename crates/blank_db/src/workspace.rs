use crate::Database;
use crate::lists::read_only;
use anyhow::Context;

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
}
