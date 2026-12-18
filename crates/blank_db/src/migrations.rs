use crate::Database;
use crate::audit;
use crate::dry_run::{self, DryRun};
use anyhow::Context;
use sqlx::types::Json;

type MigrationRow = (
    i64,
    String,
    String,
    String,
    String,
    Json<DryRun>,
    Option<String>,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationStatus {
    Proposed,
    Applied,
    Undone,
    Rejected,
    Failed,
}

impl MigrationStatus {
    fn from_db(text: &str) -> anyhow::Result<Self> {
        match text {
            "proposed" => Ok(Self::Proposed),
            "applied" => Ok(Self::Applied),
            "undone" => Ok(Self::Undone),
            "rejected" => Ok(Self::Rejected),
            "failed" => Ok(Self::Failed),
            other => anyhow::bail!("unknown migration status: {other}"),
        }
    }
}

/// A change to the org schema that an AI proposed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migration {
    pub id: i64,
    /// One plain sentence that says what the change does.
    pub title: String,
    pub up_sql: String,
    pub down_sql: String,
    pub status: MigrationStatus,
    /// The dry run made when it was proposed.
    pub preview: DryRun,
    /// Why applying or undoing it failed, if it did.
    pub error: Option<String>,
}

/// What became of a proposal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proposal {
    /// Stored and waiting for a person to approve it.
    Recorded(Migration),
    /// Not stored: a script failed, or undoing would not put everything back. The report says which.
    Refused(DryRun),
}

impl Database {
    pub fn propose_migration(
        &self,
        actor: impl Into<String>,
        title: impl Into<String>,
        up: impl Into<String>,
        down: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<Proposal>> + Send + 'static {
        let actor = actor.into();
        let title = title.into();
        let up = up.into();
        let down = down.into();
        let db = self.clone();
        self.run(async move {
            let title = title.trim().to_string();
            if title.is_empty() {
                anyhow::bail!("the title is empty");
            }
            let up = up.trim().to_string();
            let down = down.trim().to_string();
            let report = dry_run::check(&db, &up, &down).await?;
            if report.problem().is_some() {
                return Ok(Proposal::Refused(report));
            }

            let mut tx = db
                .core()
                .begin()
                .await
                .context("begin the proposal transaction")?;
            let (id,): (i64,) = sqlx::query_as(
                "INSERT INTO blank_core.migrations (title, up_sql, down_sql, preview) VALUES ($1, $2, $3, $4) RETURNING id",
            )
            .bind(&title)
            .bind(&up)
            .bind(&down)
            .bind(Json(&report))
            .fetch_one(&mut *tx)
            .await
            .context("insert the migration")?;
            audit::record(
                &mut tx,
                &actor,
                "migration.proposed",
                &format!("migration:{id}"),
                Some(&title),
            )
            .await?;
            tx.commit()
                .await
                .context("commit the proposal transaction")?;
            Ok(Proposal::Recorded(Migration {
                id,
                title,
                up_sql: up,
                down_sql: down,
                status: MigrationStatus::Proposed,
                preview: report,
                error: None,
            }))
        })
    }

    /// Every migration, newest first.
    pub fn migrations(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<Migration>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let rows: Vec<MigrationRow> = sqlx::query_as(
                "SELECT id, title, up_sql, down_sql, status, preview, error FROM blank_core.migrations ORDER BY id DESC",
            )
            .fetch_all(db.core())
            .await
            .context("read the migrations")?;
            rows.into_iter()
                .map(|(id, title, up_sql, down_sql, status, preview, error)| {
                    Ok(Migration {
                        id,
                        title,
                        up_sql,
                        down_sql,
                        status: MigrationStatus::from_db(&status)?,
                        preview: preview.0,
                        error,
                    })
                })
                .collect()
        })
    }
}
