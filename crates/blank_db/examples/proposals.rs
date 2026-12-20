use blank_core::ItemState;
use blank_db::{
    Database, DbConfig, MigrationProposal, MigrationStatus, NewProposal, Outcome, ProposalStatus,
    SchemaItem,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const START_JOB: &str = r#"[{"op":"insert","table":"jobs","row":{"customer_id":1,"starts_on":"2027-01-01","owner":"Sarah"},"as":"job"},
 {"op":"insert","table":"invoices","row":{"job_id":{"$ref":"job.id"},"customer_id":{"$ref":"job.customer_id"},"number":1052,"amount":6500}},
 {"op":"update","table":"customers","key":{"id":1},"set":{"email":"office@example.com"}}]"#;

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
        println!("FAIL proposals: {error:#}");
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
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: None,
    })?;

    let setup = db.block_on(async {
        sqlx::raw_sql(
            "BEGIN; SET LOCAL ROLE org;
             CREATE TABLE org.customers (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL, email text, balance numeric(12,2) NOT NULL DEFAULT 0);
             CREATE TABLE org.jobs (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint NOT NULL REFERENCES org.customers(id), starts_on date, owner text, label text GENERATED ALWAYS AS (upper(owner)) STORED);
             CREATE TABLE org.invoices (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, job_id bigint REFERENCES org.jobs(id), customer_id bigint NOT NULL REFERENCES org.customers(id), number int NOT NULL UNIQUE, amount numeric(12,2) NOT NULL);
             CREATE FUNCTION org.keep_balance() RETURNS trigger LANGUAGE plpgsql AS $f$ BEGIN
               IF TG_OP IN ('DELETE','UPDATE') THEN UPDATE org.customers SET balance = balance - OLD.amount WHERE id = OLD.customer_id; END IF;
               IF TG_OP IN ('INSERT','UPDATE') THEN UPDATE org.customers SET balance = balance + NEW.amount WHERE id = NEW.customer_id; END IF;
               RETURN NULL; END $f$;
             CREATE TRIGGER invoices_balance AFTER INSERT OR UPDATE OR DELETE ON org.invoices FOR EACH ROW EXECUTE FUNCTION org.keep_balance();
             INSERT INTO org.customers (name, email) VALUES ('First customer', 'first@example.com'), ('Second customer', NULL);
             INSERT INTO org.jobs (customer_id, starts_on, owner) VALUES (2, '2026-12-20', 'Dev');
             COMMIT;",
        )
        .execute(db.org())
        .await
    });
    if let Err(error) = setup {
        println!("  error: {error}");
        return Err(error.into());
    }

    let mut before = String::new();
    let mut first_id = 0i64;
    let check1 = db.block_on(async {
        before = rows_fingerprint(&db).await?;
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"First customer","plan":"Start the job on Jan 1 with Sarah. Send invoice 1052."}"#.to_string(),
                    changes: START_JOB.to_string(),
                    held: false,
                },
            )
            .await?;
        first_id = proposal.id;
        let list = db.proposals().await?;
        let still = rows_fingerprint(&db).await?;
        Ok::<_, anyhow::Error>(
            proposal.status == ProposalStatus::Waiting && list.len() == 1 && still == before,
        )
    });
    checks.result(
        "a proposal is stored waiting and nothing is changed yet",
        check1,
    );

    let check2 = db.block_on(async {
        let outcome = db.approve_proposal(first_id, "owner").await?;
        let owner: String = sqlx::query_scalar(
            "SELECT j.owner FROM org.invoices i JOIN org.jobs j ON j.id = i.job_id WHERE i.number = 1052",
        )
        .fetch_one(db.org())
        .await?;
        let (email, balance): (Option<String>, String) =
            sqlx::query_as("SELECT email, balance::text FROM org.customers WHERE id = 1")
                .fetch_one(db.org())
                .await?;
        let status = status_of(&db, first_id).await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done
                && owner == "Sarah"
                && email.as_deref() == Some("office@example.com")
                && balance == "6500.00"
                && status == Some(ProposalStatus::Approved),
        )
    });
    checks.result(
        "approving applies every change, the second using a value from the first",
        check2,
    );

    let check3 = db.block_on(async {
        let again = db.approve_proposal(first_id, "owner").await;
        Ok::<_, anyhow::Error>(again.is_err())
    });
    checks.result("approving twice is refused", check3);

    let check4 = db.block_on(async {
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Second customer"}"#.to_string(),
                    changes: "[]".to_string(),
                    held: false,
                },
            )
            .await?;
        let forged =
            sqlx::query("SELECT blank.proposal_approved($1, gen_random_uuid(), '[]'::jsonb)")
                .bind(proposal.id)
                .execute(db.org())
                .await;
        let core_read = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM blank_core.proposals")
            .fetch_one(db.org())
            .await;
        let status = status_of(&db, proposal.id).await?;
        Ok::<_, anyhow::Error>(
            proposal.status == ProposalStatus::Waiting
                && forged.is_err()
                && core_read.is_err()
                && status == Some(ProposalStatus::Waiting),
        )
    });
    checks.result(
        "org SQL cannot mark a proposal approved or read its table",
        check4,
    );

    let check5 = db.block_on(async {
        let outcome = db.undo_proposal(first_id, "owner").await?;
        let now = rows_fingerprint(&db).await?;
        let status = status_of(&db, first_id).await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done && now == before && status == Some(ProposalStatus::Waiting),
        )
    });
    checks.result(
        "undo puts every row back and the proposal waits again",
        check5,
    );

    let check6 = db.block_on(async {
        let outcome = db.approve_proposal(first_id, "owner").await?;
        let status = status_of(&db, first_id).await?;
        Ok::<_, anyhow::Error>(outcome == Outcome::Done && status == Some(ProposalStatus::Approved))
    });
    checks.result("an undone proposal can be approved again", check6);

    let check7 = db.block_on(async {
        sqlx::query(
            "UPDATE org.jobs SET owner = 'Dev' WHERE id = (SELECT job_id FROM org.invoices WHERE number = 1052)",
        )
        .execute(db.org())
        .await?;
        let outcome = db.undo_proposal(first_id, "owner").await?;
        let invoice: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM org.invoices WHERE number = 1052)")
                .fetch_one(db.org())
                .await?;
        let proposals = db.proposals().await?;
        let mine = proposals.iter().find(|proposal| proposal.id == first_id);
        let refused = match outcome {
            Outcome::Failed(reason) => reason.contains("has changed since"),
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            refused
                && invoice
                && mine.is_some_and(|proposal| {
                    proposal.status == ProposalStatus::Approved && proposal.error.is_some()
                }),
        )
    });
    checks.result(
        "undo refuses when a row it would remove was edited since",
        check7,
    );

    let mut failed_id = 0i64;
    let check8 = db.block_on(async {
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"First customer"}"#.to_string(),
                    changes: r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"name":"Changed"}},{"op":"insert","table":"invoices","row":{"customer_id":999,"number":1,"amount":1}}]"#.to_string(),
                    held: false,
                },
            )
            .await?;
        failed_id = proposal.id;
        let outcome = db.approve_proposal(failed_id, "owner").await?;
        let name: String =
            sqlx::query_scalar("SELECT name FROM org.customers WHERE id = 1")
                .fetch_one(db.org())
                .await?;
        let proposals = db.proposals().await?;
        let mine = proposals.iter().find(|proposal| proposal.id == failed_id);
        let refused = match outcome {
            Outcome::Failed(reason) => reason.contains("foreign key"),
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            refused
                && name == "First customer"
                && mine.is_some_and(|proposal| {
                    proposal.status == ProposalStatus::Failed && proposal.error.is_some()
                }),
        )
    });
    checks.result(
        "a change the database refuses keeps nothing and marks the proposal failed",
        check8,
    );

    let check9 = db.block_on(async {
        let again = db.approve_proposal(failed_id, "owner").await;
        Ok::<_, anyhow::Error>(again.is_err())
    });
    checks.result("a failed proposal cannot be approved", check9);

    let check10 = db.block_on(async {
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Second customer"}"#.to_string(),
                    changes: "[]".to_string(),
                    held: true,
                },
            )
            .await?;
        let applying = db.approve_proposal(proposal.id, "owner").await;
        Ok::<_, anyhow::Error>(proposal.status == ProposalStatus::Held && applying.is_err())
    });
    checks.result("a held proposal cannot be approved", check10);

    let check11 = db.block_on(async {
        let bad_card = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: "[]".to_string(),
                    changes: "[]".to_string(),
                    held: false,
                },
            )
            .await;
        let bad_changes = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: "{}".to_string(),
                    changes: "{}".to_string(),
                    held: false,
                },
            )
            .await;
        Ok::<_, anyhow::Error>(bad_card.is_err() && bad_changes.is_err())
    });
    checks.result(
        "a card or a change list of the wrong shape is refused",
        check11,
    );

    let check12 = db.block_on(async {
        let entries = db.audit_log().await?;
        let has = |actor: &str, action: &str| {
            entries
                .iter()
                .any(|entry| entry.actor == actor && entry.action == action)
        };
        Ok::<_, anyhow::Error>(
            has("ai", "proposal.added")
                && has("owner", "proposal.approved")
                && has("owner", "proposal.undone")
                && has("owner", "proposal.undo_failed")
                && has("owner", "proposal.failed"),
        )
    });
    checks.result("the audit log has the expected lines", check12);

    let check_today = db.block_on(async {
        let today = db.today().await?;
        let mut seen_approved = false;
        let mut order_ok = true;
        for row in &today {
            if row.state == ItemState::Approved {
                seen_approved = true;
            } else if seen_approved {
                order_ok = false;
            }
        }
        let first = today.iter().find(|row| row.id == first_id);
        let first_ok = first.is_some_and(|row| {
            row.state == ItemState::Approved && row.approved.as_deref() == Some("just now")
        });
        let prepared_ok = today
            .iter()
            .filter(|row| row.state == ItemState::Waiting)
            .all(|row| row.meta.ends_with("am") || row.meta.ends_with("pm"));
        let held = today.iter().any(|row| row.state == ItemState::Held);
        let waiting = today.iter().any(|row| row.state == ItemState::Waiting);
        Ok::<_, anyhow::Error>(order_ok && first_ok && prepared_ok && held && waiting)
    });
    checks.result(
        "today lists open proposals first, then what was approved today",
        check_today,
    );

    let mut cancel_id = 0i64;
    let check_withdraw = db.block_on(async {
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Second customer","plan":"Change the first customer's name."}"#.to_string(),
                    changes: r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"name":"Wrong name"}}]"#.to_string(),
                    held: false,
                },
            )
            .await?;
        cancel_id = proposal.id;
        let before = rows_fingerprint(&db).await?;
        let outcome = db.withdraw_proposal(cancel_id, "ai").await?;
        let after = rows_fingerprint(&db).await?;
        let today = db.today().await?;
        let gone = today.iter().all(|row| row.id != cancel_id);
        let proposals = db.proposals().await?;
        let mine = proposals.iter().find(|proposal| proposal.id == cancel_id);
        let marked: Option<bool> = sqlx::query_scalar(
            "SELECT withdrawn_at IS NOT NULL FROM blank_core.proposals WHERE id = $1",
        )
        .bind(cancel_id)
        .fetch_optional(db.core())
        .await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done
                && gone
                && before == after
                && marked == Some(true)
                && mine.is_some_and(|proposal| {
                    proposal.status == ProposalStatus::Withdrawn
                        && proposal.changes.contains("Wrong name")
                }),
        )
    });
    checks.result(
        "a waiting row is withdrawn, leaves Today, and changes no table",
        check_withdraw,
    );

    let check_withdraw_decided = db.block_on(async {
        let before = rows_fingerprint(&db).await?;
        let approve = db.approve_proposal(cancel_id, "owner").await;
        let undo = db.undo_proposal(cancel_id, "owner").await;
        let after = rows_fingerprint(&db).await?;
        let refused_plainly = |result: Result<Outcome, anyhow::Error>| match result {
            Err(error) => format!("{error:#}").contains("withdrawn"),
            Ok(_) => false,
        };
        let status = status_of(&db, cancel_id).await?;
        Ok::<_, anyhow::Error>(
            refused_plainly(approve)
                && refused_plainly(undo)
                && status == Some(ProposalStatus::Withdrawn)
                && before == after,
        )
    });
    checks.result(
        "a withdrawn row can never be approved or undone",
        check_withdraw_decided,
    );

    let check_withdraw_approved = db.block_on(async {
        let outcome = db.withdraw_proposal(first_id, "ai").await?;
        let today = db.today().await?;
        let reason = match outcome {
            Outcome::Failed(reason) => reason.contains("approved"),
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            reason
                && status_of(&db, first_id).await? == Some(ProposalStatus::Approved)
                && today.iter().any(|row| row.id == first_id),
        )
    });
    checks.result(
        "an approved row cannot be withdrawn",
        check_withdraw_approved,
    );

    let check_withdraw_refusals = db.block_on(async {
        let held = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Second customer"}"#.to_string(),
                    changes: "[]".to_string(),
                    held: true,
                },
            )
            .await?;
        let held_outcome = db.withdraw_proposal(held.id, "ai").await?;
        let held_ok = matches!(&held_outcome, Outcome::Failed(reason) if reason.contains("held"));
        let again = db.withdraw_proposal(cancel_id, "ai").await?;
        let again_ok =
            matches!(&again, Outcome::Failed(reason) if reason.contains("already withdrawn"));
        let missing = db.withdraw_proposal(999_999, "ai").await?;
        let missing_ok = matches!(&missing, Outcome::Failed(reason) if reason.contains("no row"));
        Ok::<_, anyhow::Error>(
            held_ok
                && again_ok
                && missing_ok
                && status_of(&db, held.id).await? == Some(ProposalStatus::Held),
        )
    });
    checks.result(
        "a held row, one already withdrawn and a number that is not there are refused",
        check_withdraw_refusals,
    );

    let check_earlier = db.block_on(async {
        sqlx::query(
            "UPDATE blank_core.proposals SET decided_at = now() - interval '2 days' WHERE status IN ('approved', 'failed')",
        )
        .execute(db.core())
        .await?;
        let today = db.today().await?;
        let no_decided = today
            .iter()
            .all(|row| row.state != ItemState::Approved && row.state != ItemState::Failed);
        let waiting = today.iter().any(|row| row.state == ItemState::Waiting);
        let held = today.iter().any(|row| row.state == ItemState::Held);
        Ok::<_, anyhow::Error>(no_decided && waiting && held)
    });
    checks.result(
        "what was decided on an earlier day is no longer on today",
        check_earlier,
    );

    let check_day = db.block_on(async {
        let day = db.day().await?;
        // The same day, put together another way.
        let (weekday, month, number): (String, String, i32) = sqlx::query_as(
            "SELECT trim(to_char(current_date, 'Day')), trim(to_char(current_date, 'Month')), extract(day FROM current_date)::int",
        )
        .fetch_one(db.core())
        .await?;
        Ok::<_, anyhow::Error>(day == format!("{weekday}, {month} {number}"))
    });
    checks.result("the day reads like Friday, December 18", check_day);

    let check_out_of_date = db.block_on(async {
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Second customer","plan":"Change the second customer's email."}"#.to_string(),
                    changes: r#"[{"op":"update","table":"customers","key":{"id":2},"set":{"email":"changed@example.com"},"expect":{"name":"Second customer"}}]"#.to_string(),
                    held: false,
                },
            )
            .await?;
        let id = proposal.id;
        sqlx::query("UPDATE org.customers SET name = 'Second customer renamed' WHERE id = 2")
            .execute(db.org())
            .await?;
        let outcome = db.approve_proposal(id, "owner").await?;
        let today = db.today().await?;
        let row = today.iter().find(|row| row.id == id);
        let email: Option<String> =
            sqlx::query_scalar("SELECT email FROM org.customers WHERE id = 2")
                .fetch_one(db.org())
                .await?;
        let technical = match outcome {
            Outcome::Failed(reason) => reason.contains("has changed since"),
            Outcome::Done => false,
        };
        let plain =
            "This is out of date: what it would change has changed since. Ask for it again.";
        Ok::<_, anyhow::Error>(
            technical
                && email.is_none()
                && row.is_some_and(|row| row.state == ItemState::Failed && row.plan == plain),
        )
    });
    checks.result(
        "a row made out of date fails with the out-of-date sentence on today",
        check_out_of_date,
    );

    let check_rule_message = db.block_on(async {
        sqlx::raw_sql(
            "CREATE FUNCTION org.refuse_negative_stock() RETURNS trigger LANGUAGE plpgsql AS $f$ BEGIN IF NEW.amount < 0 THEN RAISE EXCEPTION 'Stock of soy wax would go below zero.'; END IF; RETURN NEW; END $f$; \
             CREATE TRIGGER invoices_stock BEFORE INSERT OR UPDATE ON org.invoices FOR EACH ROW EXECUTE FUNCTION org.refuse_negative_stock();",
        )
        .execute(db.org())
        .await?;
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Refill stock","plan":"Add a credit invoice."}"#.to_string(),
                    changes: r#"[{"op":"insert","table":"invoices","row":{"customer_id":1,"number":9999,"amount":-5}}]"#.to_string(),
                    held: false,
                },
            )
            .await?;
        let id = proposal.id;
        let outcome = db.approve_proposal(id, "owner").await?;
        let today = db.today().await?;
        let row = today.iter().find(|row| row.id == id);
        let technical = matches!(
            &outcome,
            Outcome::Failed(reason) if reason == "Stock of soy wax would go below zero."
        );
        let inserted: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM org.invoices WHERE number = 9999)")
                .fetch_one(db.org())
                .await?;
        let plain = "Not done. Stock of soy wax would go below zero.";
        Ok::<_, anyhow::Error>(
            technical
                && !inserted
                && row.is_some_and(|row| row.state == ItemState::Failed && row.plan == plain),
        )
    });
    checks.result(
        "a change stopped by a workspace rule shows the rule's message after Not done",
        check_rule_message,
    );

    let mut combined_id = 0i64;
    let mut combined_migration_id = 0i64;
    let mut schema_before: Vec<SchemaItem> = Vec::new();
    let mut rows_before = String::new();
    let combined = db.block_on(async {
        schema_before = db.org_schema().await?;
        rows_before = rows_fingerprint(&db).await?;
        let up = "ALTER TABLE org.customers ADD COLUMN lead_source text;";
        let down = "ALTER TABLE org.customers DROP COLUMN lead_source;";
        let rows = r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"lead_source":"Referral"}},
            {"op":"update","table":"customers","key":{"id":2},"set":{"lead_source":"Website"}}]"#;
        let migration = match db
            .propose_migration_with_rows("ai", "Add the lead source to customers", up, down, rows)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok::<_, anyhow::Error>(false),
        };
        combined_migration_id = migration.id;
        let proposal = db
            .add_rule_with_rows(
                "ai",
                migration.id,
                r#"{"name":"Lead source","plan":"Add the lead source to customers and fill it in."}"#,
                rows,
            )
            .await?;
        combined_id = proposal.id;
        let today = db.today().await?;
        let on_today: Vec<_> = today.iter().filter(|row| row.id == combined_id).collect();
        let column_absent = !schema_before
            .iter()
            .any(|item| item.kind == "column" && item.name == "customers.lead_source");
        let same_rows = rows_fingerprint(&db).await? == rows_before;
        Ok(migration.status == MigrationStatus::Proposed
            && proposal.status == ProposalStatus::Waiting
            && proposal.migration == Some(migration.id)
            && on_today.len() == 1
            && on_today[0].state == ItemState::Waiting
            && on_today[0].name == "Lead source"
            && column_absent
            && same_rows)
    });
    checks.result("a structure change with rows is one row on Today", combined);

    let combined_approved = db.block_on(async {
        let outcome = db.approve_proposal(combined_id, "owner").await?;
        let schema = db.org_schema().await?;
        let column_there = schema
            .iter()
            .any(|item| item.kind == "column" && item.name == "customers.lead_source");
        let leads: Vec<(i64, Option<String>)> = sqlx::query_as(
            "SELECT id, lead_source FROM org.customers WHERE id IN (1, 2) ORDER BY id",
        )
        .fetch_all(db.org())
        .await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done
                && column_there
                && leads
                    == vec![
                        (1, Some("Referral".to_string())),
                        (2, Some("Website".to_string())),
                    ]
                && status_of(&db, combined_id).await? == Some(ProposalStatus::Approved)
                && db
                    .migrations()
                    .await?
                    .iter()
                    .find(|migration| migration.id == combined_migration_id)
                    .is_some_and(|migration| migration.status == MigrationStatus::Applied),
        )
    });
    checks.result(
        "approving it gives the column and its values",
        combined_approved,
    );

    let combined_undone = db.block_on(async {
        let outcome = db.undo_proposal(combined_id, "owner").await?;
        let schema = db.org_schema().await?;
        let rows_now = rows_fingerprint(&db).await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done
                && schema == schema_before
                && rows_now == rows_before
                && status_of(&db, combined_id).await? == Some(ProposalStatus::Waiting)
                && db
                    .migrations()
                    .await?
                    .iter()
                    .find(|migration| migration.id == combined_migration_id)
                    .is_some_and(|migration| migration.status == MigrationStatus::Undone),
        )
    });
    checks.result(
        "undoing it leaves the table exactly as it was",
        combined_undone,
    );

    let combined_not_applied = db.block_on(async {
        let up = "ALTER TABLE org.customers ADD COLUMN lead_note text;";
        let down = "ALTER TABLE org.customers DROP COLUMN lead_note;";
        let rows = r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"lead_note":"Warm"},"expect":{"name":"First customer"}}]"#;
        let migration = match db
            .propose_migration_with_rows("ai", "Add the lead note to customers", up, down, rows)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let proposal = db
            .add_rule_with_rows(
                "ai",
                migration.id,
                r#"{"name":"Lead note","plan":"Add the lead note to customers and fill it in."}"#,
                rows,
            )
            .await?;
        let migration_id = migration.id;
        let proposal_id = proposal.id;
        sqlx::query("UPDATE org.customers SET name = 'First customer ltd' WHERE id = 1")
            .execute(db.org())
            .await?;
        let outcome = db.approve_proposal(proposal_id, "owner").await?;
        let schema = db.org_schema().await?;
        let column_gone = !schema
            .iter()
            .any(|item| item.kind == "column" && item.name == "customers.lead_note");
        let proposals = db.proposals().await?;
        let mine = proposals.iter().find(|proposal| proposal.id == proposal_id);
        let migration_done = db
            .migrations()
            .await?
            .into_iter()
            .find(|migration| migration.id == migration_id);
        let failed =
            matches!(&outcome, Outcome::Failed(reason) if reason.contains("has changed since"));
        sqlx::query("UPDATE org.customers SET name = 'First customer' WHERE id = 1")
            .execute(db.org())
            .await?;
        Ok::<_, anyhow::Error>(
            failed
                && column_gone
                && mine.is_some_and(|mine| {
                    mine.status == ProposalStatus::Failed && mine.error.is_some()
                })
                && migration_done
                    .is_some_and(|migration| migration.status == MigrationStatus::Failed),
        )
    });
    checks.result(
        "when the rows cannot be applied, the structure change is not applied either",
        combined_not_applied,
    );

    let before_restart = db.block_on(async {
        let list = db.proposals().await?;
        Ok::<_, anyhow::Error>(
            list.into_iter()
                .map(|proposal| (proposal.id, proposal.status))
                .collect::<Vec<_>>(),
        )
    });
    let before_restart = match before_restart {
        Ok(list) => Some(list),
        Err(error) => {
            println!("  error: {error:#}");
            None
        }
    };
    match db.stop() {
        Ok(()) => checks.record("database stops", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops", false);
        }
    }
    drop(db);

    let db = Database::start(DbConfig {
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: None,
    })?;
    let check13 = db.block_on(async {
        let list = db.proposals().await?;
        let after: Vec<(i64, ProposalStatus)> = list
            .into_iter()
            .map(|proposal| (proposal.id, proposal.status))
            .collect();
        Ok::<_, anyhow::Error>(
            before_restart.is_some_and(|before| before == after && !after.is_empty()),
        )
    });
    checks.result(
        "proposals have the same ids and statuses after a restart",
        check13,
    );

    let mut admin_proposal = 0i64;
    let admin_today = db.block_on(async {
        let migration = match db
            .propose_migration("admin", "Add kim", "CREATE ROLE kim LOGIN", "DROP ROLE kim")
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let rule = db
            .add_rule(
                "admin",
                migration.id,
                r#"{"name":"Add kim","plan":"Make a person called kim."}"#,
            )
            .await?;
        let approved = db.approve_proposal(rule.id, "admin").await?;
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Admin's row"}"#.to_string(),
                    changes: r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"email":"admin@example.com"}}]"#.to_string(),
                    held: false,
                },
            )
            .await?;
        admin_proposal = proposal.id;
        let today = db.today().await?;
        Ok::<_, anyhow::Error>(
            approved == Outcome::Done && today.iter().any(|row| row.id == admin_proposal),
        )
    });
    checks.result("a proposal made as admin is on admin's Today", admin_today);
    match db.stop() {
        Ok(()) => checks.record("database stops after restart", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops after restart", false);
        }
    }
    drop(db);

    let db = Database::start(DbConfig {
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: Some("kim".to_string()),
    })?;
    let mut kim_proposal = 0i64;
    let kim_own = db.block_on(async {
        let error_text = |result: Result<Outcome, anyhow::Error>| match result {
            Ok(_) => String::new(),
            Err(error) => format!("{error:#}"),
        };
        let approve_missing = error_text(db.approve_proposal(999_999, "kim").await);
        let approve_admin = error_text(db.approve_proposal(admin_proposal, "kim").await);
        let undo_missing = error_text(db.undo_proposal(999_999, "kim").await);
        let undo_admin = error_text(db.undo_proposal(admin_proposal, "kim").await);
        let withdraw_missing = db.withdraw_proposal(999_999, "kim").await?;
        let withdraw_admin = db.withdraw_proposal(admin_proposal, "kim").await?;
        let same_approval = !approve_missing.is_empty()
            && approve_missing.replace("999999", "{id}")
                == approve_admin.replace(&admin_proposal.to_string(), "{id}");
        let same_undo = !undo_missing.is_empty()
            && undo_missing.replace("999999", "{id}")
                == undo_admin.replace(&admin_proposal.to_string(), "{id}");
        let same_withdraw =
            matches!(&withdraw_missing, Outcome::Failed(reason) if reason.contains("There is no row"))
                && matches!(
                    &withdraw_admin,
                    Outcome::Failed(reason)
                        if reason == &format!("There is no row with number {admin_proposal}.")
                );
        let today = db.today().await?;
        let admin_not_on_hers = today.iter().all(|row| row.id != admin_proposal);
        let proposal = db
            .add_proposal(
                "ai",
                NewProposal {
                    card: r#"{"name":"Kim's row"}"#.to_string(),
                    changes: r#"[{"op":"update","table":"customers","key":{"id":2},"set":{"email":"kim@example.com"}}]"#.to_string(),
                    held: false,
                },
            )
            .await?;
        kim_proposal = proposal.id;
        let today = db.today().await?;
        let list = db.proposals().await?;
        Ok::<_, anyhow::Error>(
            admin_not_on_hers
                && same_approval
                && same_undo
                && same_withdraw
                && today.iter().any(|row| row.id == kim_proposal)
                && today.iter().all(|row| row.id != admin_proposal)
                && list.iter().any(|row| row.id == kim_proposal)
                && list.iter().all(|row| row.id != admin_proposal),
        )
    });
    checks.result(
        "as kim admin's proposal is not on her Today, she cannot decide it, and her own is on hers",
        kim_own,
    );
    match db.stop() {
        Ok(()) => checks.record("database stops as kim", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops as kim", false);
        }
    }
    drop(db);

    let db = Database::start(DbConfig {
        install_dir,
        state_dir,
        person: None,
    })?;
    let admin_after = db.block_on(async {
        let today = db.today().await?;
        let list = db.proposals().await?;
        Ok::<_, anyhow::Error>(
            today.iter().any(|row| row.id == admin_proposal)
                && today.iter().all(|row| row.id != kim_proposal)
                && list
                    .iter()
                    .any(|row| row.id == admin_proposal && row.status == ProposalStatus::Waiting)
                && list.iter().all(|row| row.id != kim_proposal),
        )
    });
    checks.result(
        "admin's proposal is still waiting on admin's Today and kim's is not there",
        admin_after,
    );
    match db.stop() {
        Ok(()) => checks.record("database stops after returning to admin", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops after returning to admin", false);
        }
    }
    drop(db);
    Ok(())
}

async fn rows_fingerprint(db: &Database) -> anyhow::Result<String> {
    let fingerprint: String = sqlx::query_scalar(
        "SELECT blank.row_fingerprint('customers') || ' ' || blank.row_fingerprint('jobs') || ' ' || blank.row_fingerprint('invoices')",
    )
    .fetch_one(db.org())
    .await?;
    Ok(fingerprint)
}

async fn status_of(db: &Database, id: i64) -> anyhow::Result<Option<ProposalStatus>> {
    Ok(db
        .proposals()
        .await?
        .into_iter()
        .find(|proposal| proposal.id == id)
        .map(|proposal| proposal.status))
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "blank_db_proposals_{}_{}",
        std::process::id(),
        nanos
    ))
}
