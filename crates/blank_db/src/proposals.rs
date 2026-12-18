use crate::Database;
use crate::audit;
use crate::dry_run;
use crate::migrations::Outcome;
use anyhow::Context;
use sqlx::PgConnection;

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

/// A moment, written the way a person reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct When {
    /// The time of day, for example "9:12 am".
    pub clock: String,
    /// The day, for example "Dec 18".
    pub day: String,
    /// Whether it was today.
    pub today: bool,
    /// How many seconds ago it was.
    pub seconds_ago: i64,
}

/// A proposal as Today shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodayRow {
    pub id: i64,
    pub status: ProposalStatus,
    /// What the row says, as JSON text (an object).
    pub card: String,
    /// When it was prepared.
    pub prepared: When,
    /// When it was approved or failed.
    pub decided: Option<When>,
}

type TodayDbRow = (
    i64,
    String,
    String,
    String,
    String,
    bool,
    i64,
    Option<String>,
    Option<String>,
    Option<bool>,
    Option<i64>,
);

/// A proposal to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProposal {
    pub card: String,
    pub changes: String,
    /// A held proposal is shown but cannot be approved.
    pub held: bool,
}

async fn approve_in_tx(
    conn: &mut PgConnection,
    id: i64,
    token: &str,
    changes: &str,
) -> anyhow::Result<Outcome> {
    sqlx::query("SET LOCAL statement_timeout = '30s'")
        .execute(&mut *conn)
        .await
        .context("set the approve statement timeout")?;
    let undo_list: String = match sqlx::query_scalar("SELECT blank.apply_changes($1::jsonb)::text")
        .bind(changes)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(undo_list) => undo_list,
        Err(sqlx::Error::Database(database)) => {
            return Ok(Outcome::Failed(dry_run::refusal_message(database.as_ref())));
        }
        Err(error) => return Err(error).context("apply the proposal's changes"),
    };
    sqlx::query("SELECT blank.proposal_approved($1, $2::uuid, $3::jsonb)")
        .bind(id)
        .bind(token)
        .bind(&undo_list)
        .execute(&mut *conn)
        .await
        .context("record the approved proposal")?;
    Ok(Outcome::Done)
}

async fn record_approve_failure(
    db: &Database,
    id: i64,
    actor: &str,
    reason: &str,
) -> anyhow::Result<()> {
    let mut tx = db
        .core()
        .begin()
        .await
        .context("begin the failure transaction")?;
    sqlx::query(
        "UPDATE blank_core.proposals SET status = 'failed', error = $2, decided_at = now(), token = NULL, token_actor = NULL WHERE id = $1 AND status = 'waiting'",
    )
    .bind(id)
    .bind(reason)
    .execute(&mut *tx)
    .await
    .context("record the failed proposal")?;
    audit::record(
        &mut tx,
        actor,
        "proposal.failed",
        &format!("proposal:{id}"),
        Some(reason),
    )
    .await?;
    tx.commit()
        .await
        .context("commit the failure transaction")?;
    Ok(())
}

async fn undo_in_tx(
    conn: &mut PgConnection,
    id: i64,
    token: &str,
    undo: &str,
) -> anyhow::Result<Outcome> {
    sqlx::query("SET LOCAL statement_timeout = '30s'")
        .execute(&mut *conn)
        .await
        .context("set the undo statement timeout")?;
    match sqlx::query("SELECT blank.apply_changes($1::jsonb)")
        .bind(undo)
        .execute(&mut *conn)
        .await
    {
        Ok(_) => {}
        Err(sqlx::Error::Database(database)) => {
            return Ok(Outcome::Failed(dry_run::refusal_message(database.as_ref())));
        }
        Err(error) => return Err(error).context("take the proposal's changes back"),
    }
    sqlx::query("SELECT blank.proposal_undone($1, $2::uuid)")
        .bind(id)
        .bind(token)
        .execute(&mut *conn)
        .await
        .context("record the undone proposal")?;
    Ok(Outcome::Done)
}

async fn record_undo_failure(
    db: &Database,
    id: i64,
    actor: &str,
    message: &str,
) -> anyhow::Result<()> {
    let mut tx = db
        .core()
        .begin()
        .await
        .context("begin the undo failure transaction")?;
    sqlx::query(
        "UPDATE blank_core.proposals SET error = $2, token = NULL, token_actor = NULL WHERE id = $1",
    )
    .bind(id)
    .bind(message)
    .execute(&mut *tx)
    .await
    .context("record the failed undo")?;
    audit::record(
        &mut tx,
        actor,
        "proposal.undo_failed",
        &format!("proposal:{id}"),
        Some(message),
    )
    .await?;
    tx.commit()
        .await
        .context("commit the undo failure transaction")?;
    Ok(())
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

    /// What Today shows: every proposal that is still open, and those decided today.
    /// Open ones come first, newest first, then approved ones, most recently approved first.
    pub fn today(&self) -> impl Future<Output = anyhow::Result<Vec<TodayRow>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let rows: Vec<TodayDbRow> = sqlx::query_as(
                "SELECT id, status, card::text, \
                 to_char(created_at, 'FMHH12:MI am'), to_char(created_at, 'Mon FMDD'), \
                 created_at::date = current_date, floor(extract(epoch FROM now() - created_at))::bigint, \
                 to_char(decided_at, 'FMHH12:MI am'), to_char(decided_at, 'Mon FMDD'), \
                 decided_at::date = current_date, floor(extract(epoch FROM now() - decided_at))::bigint \
                 FROM blank_core.proposals \
                 WHERE status IN ('waiting', 'held') OR decided_at::date = current_date \
                 ORDER BY (status = 'approved'), CASE WHEN status = 'approved' THEN decided_at END DESC, id DESC",
            )
            .fetch_all(db.core())
            .await
            .context("read what Today shows")?;
            rows.into_iter()
                .map(
                    |(
                        id,
                        status,
                        card,
                        prepared_clock,
                        prepared_day,
                        prepared_today,
                        prepared_seconds_ago,
                        decided_clock,
                        decided_day,
                        decided_today,
                        decided_seconds_ago,
                    )| {
                        let decided = match (
                            decided_clock,
                            decided_day,
                            decided_today,
                            decided_seconds_ago,
                        ) {
                            (Some(clock), Some(day), Some(today), Some(seconds_ago)) => {
                                Some(When {
                                    clock,
                                    day,
                                    today,
                                    seconds_ago,
                                })
                            }
                            _ => None,
                        };
                        Ok(TodayRow {
                            id,
                            status: ProposalStatus::from_db(&status)?,
                            card,
                            prepared: When {
                                clock: prepared_clock,
                                day: prepared_day,
                                today: prepared_today,
                                seconds_ago: prepared_seconds_ago,
                            },
                            decided,
                        })
                    },
                )
                .collect()
        })
    }

    /// Applies a waiting proposal's row changes and marks it approved, in one transaction.
    pub fn approve_proposal(
        &self,
        id: i64,
        actor: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<Outcome>> + Send + 'static {
        let actor = actor.into();
        let db = self.clone();
        self.run(async move {
            let _guard = db.inner.org_writes.lock().await;
            let key: Option<(String, String)> = sqlx::query_as(
                "UPDATE blank_core.proposals SET token = gen_random_uuid(), token_actor = $2 WHERE id = $1 AND status = 'waiting' RETURNING token::text, changes::text",
            )
            .bind(id)
            .bind(&actor)
            .fetch_optional(db.core())
            .await
            .context("issue the approve key")?;
            let Some((token, changes)) = key else {
                anyhow::bail!("proposal {id} is not waiting for approval");
            };

            let mut conn = db.org().acquire().await.context("take an org connection")?;
            let result: anyhow::Result<Outcome> = async {
                let mut tx = sqlx::Connection::begin(&mut *conn)
                    .await
                    .context("begin the approve transaction")?;
                match approve_in_tx(&mut tx, id, &token, &changes).await {
                    Ok(Outcome::Done) => {
                        tx.commit()
                            .await
                            .context("commit the approve transaction")?;
                        Ok(Outcome::Done)
                    }
                    Ok(Outcome::Failed(reason)) => {
                        tx.rollback()
                            .await
                            .context("roll back the approve transaction")?;
                        Ok(Outcome::Failed(reason))
                    }
                    Err(error) => {
                        let _ = tx.rollback().await;
                        Err(error)
                    }
                }
            }
            .await;
            crate::close_quietly(conn).await;
            let outcome = result?;
            if let Outcome::Failed(reason) = &outcome {
                record_approve_failure(&db, id, &actor, reason).await?;
            }
            Ok(outcome)
        })
    }

    /// Takes an approved proposal's row changes back. The proposal waits for approval again.
    pub fn undo_proposal(
        &self,
        id: i64,
        actor: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<Outcome>> + Send + 'static {
        let actor = actor.into();
        let db = self.clone();
        self.run(async move {
            let _guard = db.inner.org_writes.lock().await;
            let key: Option<(String, String)> = sqlx::query_as(
                "UPDATE blank_core.proposals SET token = gen_random_uuid(), token_actor = $2 WHERE id = $1 AND status = 'approved' RETURNING token::text, undo::text",
            )
            .bind(id)
            .bind(&actor)
            .fetch_optional(db.core())
            .await
            .context("issue the undo key")?;
            let Some((token, undo)) = key else {
                anyhow::bail!("proposal {id} is not approved");
            };

            let mut conn = db.org().acquire().await.context("take an org connection")?;
            let result: anyhow::Result<Outcome> = async {
                let mut tx = sqlx::Connection::begin(&mut *conn)
                    .await
                    .context("begin the undo transaction")?;
                match undo_in_tx(&mut tx, id, &token, &undo).await {
                    Ok(Outcome::Done) => {
                        tx.commit()
                            .await
                            .context("commit the undo transaction")?;
                        Ok(Outcome::Done)
                    }
                    Ok(Outcome::Failed(message)) => {
                        tx.rollback()
                            .await
                            .context("roll back the undo transaction")?;
                        Ok(Outcome::Failed(message))
                    }
                    Err(error) => {
                        let _ = tx.rollback().await;
                        Err(error)
                    }
                }
            }
            .await;
            crate::close_quietly(conn).await;
            let outcome = result?;
            if let Outcome::Failed(message) = &outcome {
                record_undo_failure(&db, id, &actor, message).await?;
            }
            Ok(outcome)
        })
    }
}
