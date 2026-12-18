use crate::Database;
use anyhow::Context;

/// One line of the audit log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub id: i64,
    /// Who did it. Free text for now, for example "owner" or "ai".
    pub actor: String,
    /// What was done, for example "migration.applied".
    pub action: String,
    /// What it was done to, for example "migration:12".
    pub subject: String,
    /// Extra facts as JSON text.
    pub detail: String,
}

impl Database {
    /// Every line of the audit log, oldest first.
    pub fn audit_log(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<AuditEntry>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
                "SELECT id, actor, action, subject, detail::text FROM blank_core.audit_log ORDER BY id",
            )
            .fetch_all(db.core())
            .await
            .context("read the audit log")?;
            Ok(rows
                .into_iter()
                .map(
                    |(id, actor, action, subject, detail)| AuditEntry {
                        id,
                        actor,
                        action,
                        subject,
                        detail,
                    },
                )
                .collect())
        })
    }
}
