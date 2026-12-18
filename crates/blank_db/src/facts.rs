use crate::Database;
use crate::audit;
use anyhow::Context;

/// Where a fact stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactStatus {
    New,
    Prepared,
    Unhandled,
    Failed,
}

impl FactStatus {
    fn from_db(text: &str) -> anyhow::Result<Self> {
        match text {
            "new" => Ok(Self::New),
            "prepared" => Ok(Self::Prepared),
            "unhandled" => Ok(Self::Unhandled),
            "failed" => Ok(Self::Failed),
            other => anyhow::bail!("unknown fact status: {other}"),
        }
    }
}

/// Something read from what came in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub id: i64,
    pub kind: String,
    /// The typed values, as JSON text (an object).
    pub data: String,
    /// Where it came from, in words a person reads.
    pub source: String,
    /// The exact words it was read from, as JSON text (a list of pieces).
    pub quote: String,
    pub status: FactStatus,
    /// Why handling it failed, if it did.
    pub error: Option<String>,
}

type FactDbRow = (i64, String, String, String, String, String, Option<String>);

/// A fact to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFact {
    pub kind: String,
    pub data: String,
    pub source: String,
    pub quote: String,
}

impl Database {
    /// Stores a fact. `actor` is who read it. Nothing is prepared yet.
    pub fn record_fact(
        &self,
        actor: impl Into<String>,
        fact: NewFact,
    ) -> impl Future<Output = anyhow::Result<Fact>> + Send + 'static {
        let actor = actor.into();
        let db = self.clone();
        self.run(async move {
            let mut tx = db
                .core()
                .begin()
                .await
                .context("begin the fact transaction")?;
            let (id, kind, data, source, quote, status, error): FactDbRow = sqlx::query_as(
                "INSERT INTO blank_core.facts (actor, kind, data, source, quote) VALUES ($1, $2, $3::jsonb, $4, $5::jsonb) RETURNING id, kind, data::text, source, quote::text, status, error",
            )
            .bind(&actor)
            .bind(&fact.kind)
            .bind(&fact.data)
            .bind(&fact.source)
            .bind(&fact.quote)
            .fetch_one(&mut *tx)
            .await
            .context("store the fact")?;
            audit::record(
                &mut tx,
                &actor,
                "fact.recorded",
                &format!("fact:{id}"),
                None,
            )
            .await?;
            tx.commit()
                .await
                .context("commit the fact transaction")?;
            Ok(Fact {
                id,
                kind,
                data,
                source,
                quote,
                status: FactStatus::from_db(&status)?,
                error,
            })
        })
    }

    /// Every fact, newest first.
    pub fn facts(&self) -> impl Future<Output = anyhow::Result<Vec<Fact>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let rows: Vec<FactDbRow> = sqlx::query_as(
                "SELECT id, kind, data::text, source, quote::text, status, error FROM blank_core.facts ORDER BY id DESC",
            )
            .fetch_all(db.core())
            .await
            .context("read the facts")?;
            rows.into_iter()
                .map(|(id, kind, data, source, quote, status, error)| {
                    Ok(Fact {
                        id,
                        kind,
                        data,
                        source,
                        quote,
                        status: FactStatus::from_db(&status)?,
                        error,
                    })
                })
                .collect()
        })
    }
}
