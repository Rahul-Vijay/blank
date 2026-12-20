use crate::Database;
use crate::lists::read_only;
use anyhow::Context;
use blank_core::PageSummary;

impl Database {
    /// The workspace's pages, in the order the top bar shows them.
    pub fn pages(&self) -> impl Future<Output = anyhow::Result<Vec<PageSummary>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let rows: Vec<(String, String)> =
                    sqlx::query_as("SELECT id, name FROM blank.pages()")
                        .fetch_all(&mut *conn)
                        .await?;
                Ok(rows
                    .into_iter()
                    .map(|(id, name)| PageSummary { id, name })
                    .collect())
            })
            .await
            .context("read the pages")
        })
    }
}
