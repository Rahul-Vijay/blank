use crate::Database;
use anyhow::Context;
use blank_core::AiChoice;

impl Database {
    /// The model and effort chosen in Settings for the AI named `agent`. Both are `None`
    /// when that AI chooses, and for any AI other than the one the choice was made for.
    pub fn ai_choice(
        &self,
        agent: &str,
    ) -> impl Future<Output = anyhow::Result<AiChoice>> + Send + 'static {
        let db = self.clone();
        let agent = agent.to_string();
        self.run(async move {
            let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT model, effort FROM blank_core.ai_choice WHERE id AND agent = $1",
            )
            .bind(&agent)
            .fetch_optional(db.core())
            .await
            .context("read the AI choice")?;
            let (model, effort) = row.unwrap_or((None, None));
            Ok(AiChoice { model, effort })
        })
    }

    /// Keeps the model and effort chosen in Settings for `agent`, and gives what was kept.
    pub fn set_ai_choice(
        &self,
        agent: &str,
        choice: AiChoice,
    ) -> impl Future<Output = anyhow::Result<AiChoice>> + Send + 'static {
        let db = self.clone();
        let agent = agent.to_string();
        self.run(async move {
            let (model, effort): (Option<String>, Option<String>) = sqlx::query_as(
                "UPDATE blank_core.ai_choice SET agent = $1, model = $2, effort = $3 WHERE id RETURNING model, effort",
            )
            .bind(&agent)
            .bind(choice.model)
            .bind(choice.effort)
            .fetch_one(db.core())
            .await
            .context("keep the AI choice")?;
            Ok(AiChoice { model, effort })
        })
    }
}
