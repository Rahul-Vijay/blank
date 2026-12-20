use crate::Database;
use anyhow::Context;
use blank_core::AiChoice;

impl Database {
    /// The AI's model and effort chosen in Settings. Both are `None` when the AI chooses.
    pub fn ai_choice(&self) -> impl Future<Output = anyhow::Result<AiChoice>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let (model, effort): (Option<String>, Option<String>) =
                sqlx::query_as("SELECT model, effort FROM blank_core.ai_choice WHERE id")
                    .fetch_one(db.core())
                    .await
                    .context("read the AI choice")?;
            Ok(AiChoice { model, effort })
        })
    }

    /// Keeps the AI's model and effort chosen in Settings, and gives what was kept.
    pub fn set_ai_choice(
        &self,
        choice: AiChoice,
    ) -> impl Future<Output = anyhow::Result<AiChoice>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let (model, effort): (Option<String>, Option<String>) = sqlx::query_as(
                "UPDATE blank_core.ai_choice SET model = $1, effort = $2 WHERE id RETURNING model, effort",
            )
            .bind(choice.model)
            .bind(choice.effort)
            .fetch_one(db.core())
            .await
            .context("keep the AI choice")?;
            Ok(AiChoice { model, effort })
        })
    }
}
