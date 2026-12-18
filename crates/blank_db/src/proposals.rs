use crate::Database;
use crate::audit;
use anyhow::Context;

/// Where a proposal stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProposalStatus {
    Waiting,
    Held,
    Approved,
    Failed,
}

impl ProposalStatus {
    fn from_db(text: &str) -> anyhow::Result<Self> {
        match text {
            "waiting" => Ok(Self::Waiting),
            "held" => Ok(Self::Held),
            "approved" => Ok(Self::Approved),
            "failed" => Ok(Self::Failed),
            other => anyhow::bail!("unknown proposal status: {other}"),
        }
    }
}

/// Something prepared for a person to approve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub id: i64,
    pub status: ProposalStatus,
    /// What the row says, as JSON text (an object). The database never looks inside.
    pub card: String,
    /// The row changes approving makes, as JSON text (a list, see `sql/0008_apply_changes.sql`).
    pub changes: String,
    /// Why approving or undoing it failed, if it did.
    pub error: Option<String>,
}

/// A proposal to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProposal {
    pub card: String,
    pub changes: String,
    /// A held proposal is shown but cannot be approved.
    pub held: bool,
}

impl Database {
    /// Stores a proposal. `actor` is who prepared it.
    pub fn add_proposal(
        &self,
        actor: impl Into<String>,
        proposal: NewProposal,
    ) -> impl Future<Output = anyhow::Result<Proposal>> + Send + 'static {
        let actor = actor.into();
        let db = self.clone();
        self.run(async move {
            let status = if proposal.held { "held" } else { "waiting" };
            let mut tx = db
                .core()
                .begin()
                .await
                .context("begin the proposal transaction")?;
            let (id, status, card, changes, error): (
                i64,
                String,
                String,
                String,
                Option<String>,
            ) = sqlx::query_as(
                "INSERT INTO blank_core.proposals (card, changes, status) VALUES ($1::jsonb, $2::jsonb, $3) RETURNING id, status, card::text, changes::text, error",
            )
            .bind(&proposal.card)
            .bind(&proposal.changes)
            .bind(status)
            .fetch_one(&mut *tx)
            .await
            .context("store the proposal")?;
            audit::record(
                &mut tx,
                &actor,
                "proposal.added",
                &format!("proposal:{id}"),
                None,
            )
            .await?;
            tx.commit()
                .await
                .context("commit the proposal transaction")?;
            Ok(Proposal {
                id,
                status: ProposalStatus::from_db(&status)?,
                card,
                changes,
                error,
            })
        })
    }

    /// Every proposal, newest first.
    pub fn proposals(
        &self,
    ) -> impl Future<Output = anyhow::Result<Vec<Proposal>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let rows: Vec<(i64, String, String, String, Option<String>)> = sqlx::query_as(
                "SELECT id, status, card::text, changes::text, error FROM blank_core.proposals ORDER BY id DESC",
            )
            .fetch_all(db.core())
            .await
            .context("read the proposals")?;
            rows.into_iter()
                .map(|(id, status, card, changes, error)| {
                    Ok(Proposal {
                        id,
                        status: ProposalStatus::from_db(&status)?,
                        card,
                        changes,
                        error,
                    })
                })
                .collect()
        })
    }
}
