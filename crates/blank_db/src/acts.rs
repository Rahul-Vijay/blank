//! Running the actions a sheet or a page offers, and checking a page's board moves.

use anyhow::Context;
use blank_core::Json;

use crate::Database;

impl Database {
    /// Runs the workspace's function for an action by its name, in a read-only transaction
    /// as role org, with the statement timeout reads have. Gives back the JSON text it
    /// returned, or `None` when it returned SQL NULL.
    pub fn run_action(
        &self,
        name: String,
        key: Option<String>,
        input: Json,
    ) -> impl Future<Output = anyhow::Result<Option<String>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| {
                let built: Option<String> =
                    sqlx::query_scalar("SELECT blank.act($1, $2, $3::jsonb)::text")
                        .bind(&name)
                        .bind(key.as_deref())
                        .bind(input.to_string())
                        .fetch_one(&mut *conn)
                        .await
                        .context("run the action's function")?;
                Ok(built)
            })
            .await
            .context("run the action")
        })
    }
}
