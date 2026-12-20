use blank_db::{Database, DbConfig, FactOutcome, FactStatus, NewFact, Outcome, ProposalStatus};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const SIGNED_DATA: &str = r#"{"customer": "Crestline Roof", "title": "Roof repair", "starts_on": "2027-01-01", "owner": "Sarah", "amount": 6500}"#;
const SIGNED_SOURCE: &str = "Email from Tom at Crestline Roof, today at 9:12 am";
const SIGNED_QUOTE: &str =
    r#"[{"text": "Let us ", "marked": false}, {"text": "start Jan 1", "marked": true}]"#;

#[derive(Default)]
struct Checks {
    failed: bool,
}

impl Checks {
    fn record(&mut self, name: &str, ok: bool) {
        if ok {
            println!("PASS {name}");
        } else {
            println!("FAIL {name}");
            self.failed = true;
        }
    }

    fn result(&mut self, name: &str, result: anyhow::Result<bool>) {
        match result {
            Ok(ok) => self.record(name, ok),
            Err(error) => {
                println!("  error: {error:#}");
                self.record(name, false);
            }
        }
    }
}

fn main() {
    let normal = match DbConfig::for_app("dev.blank.app") {
        Ok(config) => config,
        Err(error) => {
            println!("FAIL read the app data directory: {error:#}");
            std::process::exit(1);
        }
    };
    let state_dir = throwaway_state_dir();
    let mut checks = Checks::default();

    if let Err(error) = run(normal.install_dir, state_dir.clone(), &mut checks) {
        println!("FAIL facts: {error:#}");
        checks.failed = true;
    }

    if state_dir.exists() {
        match std::fs::remove_dir_all(&state_dir) {
            Ok(()) => checks.record("remove throwaway state directory", true),
            Err(error) => {
                println!("  error: {error:#}");
                checks.record("remove throwaway state directory", false);
            }
        }
    }

    if checks.failed {
        std::process::exit(1);
    }
}

fn run(install_dir: PathBuf, state_dir: PathBuf, checks: &mut Checks) -> anyhow::Result<()> {
    let db = Database::start(DbConfig {
        install_dir,
        state_dir,
        person: None,
    })?;

    let setup = db.block_on(async {
        sqlx::raw_sql(
            "CREATE TABLE org.customers (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL UNIQUE);
             CREATE TABLE org.jobs (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint NOT NULL REFERENCES org.customers(id), title text NOT NULL, starts_on date, owner text);
             CREATE TABLE org.invoices (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, job_id bigint NOT NULL REFERENCES org.jobs(id), amount numeric(12,2) NOT NULL);
             INSERT INTO org.customers (name) VALUES ('Crestline Roof'), ('Harbor Plumbing');",
        )
        .execute(db.org())
        .await
    });
    if let Err(error) = setup {
        println!("  error: {error}");
        return Err(error.into());
    }

    let mut signed_id = 0i64;
    let mut prepared_id = 0i64;
    let mut no_card_id = 0i64;

    let check1 = db.block_on(async {
        let fact = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "quote_signed".to_string(),
                    data: SIGNED_DATA.to_string(),
                    source: SIGNED_SOURCE.to_string(),
                    quote: SIGNED_QUOTE.to_string(),
                },
            )
            .await?;
        signed_id = fact.id;
        let facts = db.facts().await?;
        let proposals = db.proposals().await?;
        Ok::<_, anyhow::Error>(
            fact.status == FactStatus::New && facts.len() == 1 && proposals.is_empty(),
        )
    });
    checks.result("a fact is stored and nothing is prepared yet", check1);

    let check2 = db.block_on(async {
        let outcome = db.handle_fact(signed_id, "ai").await?;
        let fact = db
            .facts()
            .await?
            .into_iter()
            .find(|fact| fact.id == signed_id);
        Ok::<_, anyhow::Error>(
            outcome == FactOutcome::NoHandler
                && fact.is_some_and(|fact| fact.status == FactStatus::Unhandled),
        )
    });
    checks.result(
        "a fact the workspace has nothing for is left unhandled",
        check2,
    );

    let check3 = db.block_on(async {
        sqlx::raw_sql(
            "CREATE FUNCTION org.on_quote_signed(fact jsonb) RETURNS SETOF jsonb LANGUAGE plpgsql STABLE AS $f$
             DECLARE
                 c org.customers;
                 money text := to_char((fact->>'amount')::numeric, 'FM$999,999,990');
             BEGIN
                 SELECT * INTO c FROM org.customers WHERE name = fact->>'customer';
                 IF NOT FOUND THEN
                     RETURN NEXT jsonb_build_object('held', true, 'card', jsonb_build_object(
                         'name', fact->>'customer', 'meta', 'Quote signed', 'plan', 'There is no customer with this name yet.'));
                     RETURN;
                 END IF;
                 RETURN NEXT jsonb_build_object(
                     'card', jsonb_build_object('name', c.name, 'meta', 'Quote signed', 'amount', money,
                         'plan', format('Start the job on %s with %s. Send an invoice for %s.',
                                        to_char((fact->>'starts_on')::date, 'Mon FMDD'), fact->>'owner', money)),
                     'changes', jsonb_build_array(
                         jsonb_build_object('op', 'insert', 'table', 'jobs', 'as', 'job', 'row', jsonb_build_object(
                             'customer_id', c.id, 'title', fact->>'title', 'starts_on', fact->>'starts_on', 'owner', fact->>'owner')),
                         jsonb_build_object('op', 'insert', 'table', 'invoices', 'row', jsonb_build_object(
                             'job_id', jsonb_build_object('$ref', 'job.id'), 'amount', (fact->>'amount')::numeric))));
             END $f$;
             CREATE FUNCTION org.on_sneaky(fact jsonb) RETURNS SETOF jsonb LANGUAGE plpgsql AS $f$
             BEGIN DELETE FROM org.customers; RETURN NEXT '{\"card\": {\"name\": \"x\"}}'::jsonb; END $f$;
             CREATE FUNCTION org.on_no_card(fact jsonb) RETURNS SETOF jsonb LANGUAGE sql STABLE AS $f$ SELECT '{\"changes\": []}'::jsonb $f$;
             CREATE FUNCTION org.on_nothing(fact jsonb) RETURNS SETOF jsonb LANGUAGE sql STABLE AS $f$ SELECT NULL::jsonb WHERE false $f$;",
        )
        .execute(db.org())
        .await?;
        let outcome = db.handle_fact(signed_id, "ai").await?;
        let id = match &outcome {
            FactOutcome::Prepared(ids) if ids.len() == 1 => Some(ids[0]),
            _ => None,
        };
        if let Some(id) = id {
            prepared_id = id;
        }
        let fact = db.facts().await?.into_iter().find(|fact| fact.id == signed_id);
        Ok::<_, anyhow::Error>(
            id.is_some() && fact.is_some_and(|fact| fact.status == FactStatus::Prepared),
        )
    });
    checks.result(
        "once the workspace has a function for it, the same fact can be handled",
        check3,
    );

    let check4 = db.block_on(async {
        let proposals = db.proposals().await?;
        let proposal = proposals
            .into_iter()
            .find(|proposal| proposal.id == prepared_id);
        Ok::<_, anyhow::Error>(proposal.is_some_and(|proposal| {
            proposal.status == ProposalStatus::Waiting
                && proposal.card.contains("Crestline Roof")
                && proposal
                    .card
                    .contains("Start the job on Jan 1 with Sarah. Send an invoice for $6,500.")
                && proposal
                    .card
                    .contains("Email from Tom at Crestline Roof, today at 9:12 am")
                && proposal.card.contains("start Jan 1")
                && proposal.changes.contains("job.id")
        }))
    });
    checks.result(
        "the proposal says what the function prepared and where the fact came from",
        check4,
    );

    let check5 = db.block_on(async {
        let outcome = db.approve_proposal(prepared_id, "owner").await?;
        let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM org.jobs")
            .fetch_one(db.org())
            .await?;
        let invoices: i64 =
            sqlx::query_scalar("SELECT count(*) FROM org.invoices WHERE amount = 6500")
                .fetch_one(db.org())
                .await?;
        Ok::<_, anyhow::Error>(outcome == Outcome::Done && jobs == 1 && invoices == 1)
    });
    checks.result("approving it makes the rows the function asked for", check5);

    let check6 = db.block_on(async {
        let again = db.handle_fact(signed_id, "ai").await;
        Ok::<_, anyhow::Error>(again.is_err())
    });
    checks.result("a fact is handled once", check6);

    let check7 = db.block_on(async {
        let fact = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "quote_signed".to_string(),
                    data: r#"{"customer": "Nobody Ltd", "amount": 10}"#.to_string(),
                    source: String::new(),
                    quote: "[]".to_string(),
                },
            )
            .await?;
        let outcome = db.handle_fact(fact.id, "ai").await?;
        let id = match &outcome {
            FactOutcome::Prepared(ids) if ids.len() == 1 => Some(ids[0]),
            _ => None,
        };
        let proposals = db.proposals().await?;
        let held = id.and_then(|id| {
            proposals
                .into_iter()
                .find(|proposal| proposal.id == id)
                .map(|proposal| proposal.status == ProposalStatus::Held)
        });
        Ok::<_, anyhow::Error>(held == Some(true))
    });
    checks.result("a function can prepare a row that is held", check7);

    let check8 = db.block_on(async {
        let fact = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "sneaky".to_string(),
                    data: "{}".to_string(),
                    source: String::new(),
                    quote: "[]".to_string(),
                },
            )
            .await?;
        let proposals_before = db.proposals().await?.len();
        let outcome = db.handle_fact(fact.id, "ai").await?;
        let customers: i64 = sqlx::query_scalar("SELECT count(*) FROM org.customers")
            .fetch_one(db.org())
            .await?;
        let proposals_after = db.proposals().await?.len();
        let stored = db
            .facts()
            .await?
            .into_iter()
            .find(|stored| stored.id == fact.id);
        let failed = match outcome {
            FactOutcome::Failed(message) => message.contains("read-only"),
            FactOutcome::Prepared(_) | FactOutcome::NoHandler => false,
        };
        Ok::<_, anyhow::Error>(
            failed
                && customers == 2
                && proposals_after == proposals_before
                && stored.is_some_and(|stored| {
                    stored.status == FactStatus::Failed && stored.error.is_some()
                }),
        )
    });
    checks.result(
        "a function that tries to change something is stopped and nothing is stored",
        check8,
    );

    let check9 = db.block_on(async {
        let fact = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "no_card".to_string(),
                    data: "{}".to_string(),
                    source: String::new(),
                    quote: "[]".to_string(),
                },
            )
            .await?;
        no_card_id = fact.id;
        let proposals_before = db.proposals().await?.len();
        let outcome = db.handle_fact(fact.id, "ai").await?;
        let proposals_after = db.proposals().await?.len();
        let stored = db
            .facts()
            .await?
            .into_iter()
            .find(|stored| stored.id == fact.id);
        let failed = match outcome {
            FactOutcome::Failed(message) => message.contains("card"),
            FactOutcome::Prepared(_) | FactOutcome::NoHandler => false,
        };
        Ok::<_, anyhow::Error>(
            failed
                && proposals_after == proposals_before
                && stored.is_some_and(|stored| stored.status == FactStatus::Failed),
        )
    });
    checks.result("output Blank cannot use stores nothing", check9);

    let check10 = db.block_on(async {
        sqlx::raw_sql(
            "CREATE OR REPLACE FUNCTION org.on_no_card(fact jsonb) RETURNS SETOF jsonb LANGUAGE sql STABLE AS $f$ SELECT '{\"card\": {\"name\": \"Fixed\"}}'::jsonb $f$;",
        )
        .execute(db.org())
        .await?;
        let outcome = db.handle_fact(no_card_id, "ai").await?;
        let id = match &outcome {
            FactOutcome::Prepared(ids) if ids.len() == 1 => Some(ids[0]),
            _ => None,
        };
        let stored = db.facts().await?.into_iter().find(|stored| stored.id == no_card_id);
        Ok::<_, anyhow::Error>(
            id.is_some()
                && stored.is_some_and(|stored| {
                    stored.status == FactStatus::Prepared && stored.error.is_none()
                }),
        )
    });
    checks.result(
        "a failed fact can be tried again after the function is fixed",
        check10,
    );

    let check11 = db.block_on(async {
        let fact = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "nothing".to_string(),
                    data: "{}".to_string(),
                    source: String::new(),
                    quote: "[]".to_string(),
                },
            )
            .await?;
        let outcome = db.handle_fact(fact.id, "ai").await?;
        let stored = db
            .facts()
            .await?
            .into_iter()
            .find(|stored| stored.id == fact.id);
        Ok::<_, anyhow::Error>(
            outcome == FactOutcome::Prepared(Vec::new())
                && stored.is_some_and(|stored| stored.status == FactStatus::Prepared),
        )
    });
    checks.result("a function that returns nothing prepares nothing", check11);

    let check12 = db.block_on(async {
        let bad_kind = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "Bad Kind".to_string(),
                    data: "{}".to_string(),
                    source: String::new(),
                    quote: "[]".to_string(),
                },
            )
            .await;
        let bad_data = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "ok".to_string(),
                    data: "[]".to_string(),
                    source: String::new(),
                    quote: "[]".to_string(),
                },
            )
            .await;
        let bad_quote = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "ok".to_string(),
                    data: "{}".to_string(),
                    source: String::new(),
                    quote: "{}".to_string(),
                },
            )
            .await;
        let count = db.facts().await?.len();
        Ok::<_, anyhow::Error>(
            bad_kind.is_err() && bad_data.is_err() && bad_quote.is_err() && count == 5,
        )
    });
    checks.result("a fact of the wrong shape is refused", check12);

    let check13 = db.block_on(async {
        let entries = db.audit_log().await?;
        let count = |action: &str| {
            entries
                .iter()
                .filter(|entry| entry.action == action)
                .count()
        };
        Ok::<_, anyhow::Error>(
            count("fact.recorded") == 5
                && count("fact.unhandled") == 1
                && count("fact.prepared") == 4
                && count("fact.failed") == 2
                && count("proposal.added") == 3
                && count("proposal.approved") == 1,
        )
    });
    checks.result("the audit log has the expected lines", check13);

    match db.stop() {
        Ok(()) => checks.record("database stops", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops", false);
        }
    }
    drop(db);
    Ok(())
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_facts_{}_{}", std::process::id(), nanos))
}
