use blank_core::ItemState;
use blank_db::{
    Database, DbConfig, DryRunStep, MigrationProposal, MigrationStatus, Outcome, ProposalStatus,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const JOBS_UP: &str = "CREATE TABLE org.jobs (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint NOT NULL REFERENCES org.customers(id), starts_on date);";
const JOBS_DOWN: &str = "DROP TABLE org.jobs;";
const PHONE_UP: &str = "ALTER TABLE org.customers ADD COLUMN phone text;";
const PHONE_DOWN: &str = "ALTER TABLE org.customers DROP COLUMN phone;";
const LOSSY_UP: &str = "ALTER TABLE org.customers DROP COLUMN email;";
const LOSSY_DOWN: &str = "ALTER TABLE org.customers ADD COLUMN email text;";
const FORBIDDEN_UP: &str = "CREATE TABLE blank_core.x ();";
const FORBIDDEN_DOWN: &str = "SELECT 1;";
const CREWS_UP: &str = "CREATE TABLE org.crews (id bigint PRIMARY KEY);";
const CREWS_DOWN: &str = "DROP TABLE org.crews;";
const NOTE_UP: &str = "ALTER TABLE org.notes DROP COLUMN body;";
const NOTE_DOWN: &str = "ALTER TABLE org.notes ADD COLUMN body text;";
const TASKS_UP: &str = "CREATE TABLE org.tasks (id bigint PRIMARY KEY);";
const TASKS_DOWN: &str = "DROP TABLE org.tasks;";
const VISITS_UP: &str = "CREATE TABLE org.visits (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint NOT NULL REFERENCES org.customers(id), day date NOT NULL);";
const VISITS_DOWN: &str = "DROP TABLE org.visits;";
const RATES_UP: &str = "CREATE TABLE org.rates (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL, rate numeric(8,2) NOT NULL);";
const RATES_DOWN: &str = "DROP TABLE org.rates;";
const STAFF_UP: &str = "CREATE TABLE org.staff (id bigint PRIMARY KEY);";
const STAFF_DOWN: &str = "DROP TABLE org.staff;";
const RULE_CARD: &str = r#"{"name":"New rule","plan":"Keep a list of hourly rates.","done":"Hourly rates are kept in their own list."}"#;
const ROLE_SETTINGS_PROBLEM: &str = "A change cannot alter the settings of the workspace's role.";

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
        println!("FAIL migrations: {error:#}");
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
            "BEGIN; SET LOCAL ROLE org; \
             CREATE TABLE org.customers (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL, email text); \
             INSERT INTO org.customers (name, email) VALUES ('First customer', 'first@example.com'), ('Second customer', 'second@example.com'); \
             CREATE TABLE org.notes (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, body text); \
             COMMIT;",
        )
        .execute(db.org())
        .await
    });
    if let Err(error) = setup {
        println!("  error: {error}");
        return Err(error.into());
    }

    let mut jobs_id = 1i64;
    let check1 = db.block_on(async {
        match db
            .propose_migration("ai", "Add a list of jobs", JOBS_UP, JOBS_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => {
                jobs_id = migration.id;
                Ok::<_, anyhow::Error>(
                    migration.title == "Add a list of jobs"
                        && migration.status == MigrationStatus::Proposed
                        && migration.preview.undo_restores()
                        && !table_exists(&db, "org.jobs").await?,
                )
            }
            MigrationProposal::Refused(_) => Ok(false),
        }
    });
    checks.result("a good proposal is recorded and not applied yet", check1);

    let check2 = db.block_on(async {
        let report = match db
            .propose_migration("ai", "Stop storing customer email", LOSSY_UP, LOSSY_DOWN)
            .await?
        {
            MigrationProposal::Refused(report) => report,
            MigrationProposal::Recorded(_) => return Ok(false),
        };
        let count = db.migrations().await?.len();
        Ok::<_, anyhow::Error>(
            report.rows_not_restored == vec!["customers".to_string()] && count == 1,
        )
    });
    checks.result("a proposal whose undo loses rows is refused", check2);

    let check3 = db.block_on(async {
        let report = match db
            .propose_migration(
                "ai",
                "Create a forbidden table",
                FORBIDDEN_UP,
                FORBIDDEN_DOWN,
            )
            .await?
        {
            MigrationProposal::Refused(report) => report,
            MigrationProposal::Recorded(_) => return Ok(false),
        };
        let failed_at_up =
            matches!(&report.failure, Some(failure) if failure.step == DryRunStep::Up);
        let count = db.migrations().await?.len();
        Ok::<_, anyhow::Error>(failed_at_up && count == 1)
    });
    checks.result("a proposal the database refuses is not stored", check3);

    let check4 = db.block_on(async {
        let outcome = db.apply_migration(jobs_id, "owner").await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done
                && table_exists(&db, "org.jobs").await?
                && status_of(&db, jobs_id).await? == Some(MigrationStatus::Applied),
        )
    });
    checks.result("the jobs migration applies and is marked applied", check4);

    let check5 = db.block_on(async {
        let applied = db.apply_migration(jobs_id, "owner").await;
        Ok::<_, anyhow::Error>(applied.is_err())
    });
    checks.result("applying an already applied migration is refused", check5);

    let mut phone_id = 2i64;
    let check6 = db.block_on(async {
        let migration = match db
            .propose_migration(
                "ai",
                "Add a phone number to customers",
                PHONE_UP,
                PHONE_DOWN,
            )
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        phone_id = migration.id;
        let forged = sqlx::query("SELECT blank.migration_applied($1, gen_random_uuid())")
            .bind(phone_id)
            .execute(db.org())
            .await;
        let status = status_of(&db, phone_id).await?;
        let core_read = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM blank_core.migrations")
            .fetch_one(db.org())
            .await;
        Ok::<_, anyhow::Error>(
            migration.status == MigrationStatus::Proposed
                && forged.is_err()
                && status == Some(MigrationStatus::Proposed)
                && core_read.is_err(),
        )
    });
    checks.result(
        "org SQL cannot mark a migration applied or read its table",
        check6,
    );

    let check7 = db.block_on(async {
        let outcome = db.apply_migration(phone_id, "owner").await?;
        Ok::<_, anyhow::Error>(outcome == Outcome::Done)
    });
    checks.result("the phone migration applies", check7);

    let check8 = db.block_on(async {
        let undo = db.undo_migration(jobs_id, "owner").await;
        Ok::<_, anyhow::Error>(
            undo.is_err()
                && status_of(&db, jobs_id).await? == Some(MigrationStatus::Applied)
                && table_exists(&db, "org.jobs").await?,
        )
    });
    checks.result(
        "undoing an older migration while a newer one is applied is refused",
        check8,
    );

    let check9 = db.block_on(async {
        let phone = db.undo_migration(phone_id, "owner").await?;
        let jobs = db.undo_migration(jobs_id, "owner").await?;
        let schema = db.org_schema().await?;
        let phone_column_gone = !schema
            .iter()
            .any(|item| item.kind == "column" && item.name == "customers.phone");
        Ok::<_, anyhow::Error>(
            phone == Outcome::Done
                && jobs == Outcome::Done
                && status_of(&db, phone_id).await? == Some(MigrationStatus::Undone)
                && status_of(&db, jobs_id).await? == Some(MigrationStatus::Undone)
                && !table_exists(&db, "org.jobs").await?
                && phone_column_gone,
        )
    });
    checks.result(
        "the phone and jobs migrations undo and put the schema back",
        check9,
    );

    let check10 = db.block_on(async {
        let migration = match db
            .propose_migration("ai", "Add a list of crews", CREWS_UP, CREWS_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        sqlx::raw_sql(
            "BEGIN; SET LOCAL ROLE org; \
             CREATE TABLE org.crews (id bigint PRIMARY KEY); \
             COMMIT;",
        )
        .execute(db.org())
        .await?;
        let outcome = db.apply_migration(id, "owner").await?;
        let migrations = db.migrations().await?;
        let mine = migrations.iter().find(|m| m.id == id);
        let ok = match outcome {
            Outcome::Failed(reason) => {
                reason.contains("already exists")
                    && mine
                        .is_some_and(|m| m.status == MigrationStatus::Failed && m.error.is_some())
            }
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(ok && table_exists(&db, "org.crews").await?)
    });
    checks.result(
        "a change that stopped being possible is marked failed",
        check10,
    );

    let check11 = db.block_on(async {
        let migration = match db
            .propose_migration("ai", "Remove the note text", NOTE_UP, NOTE_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        sqlx::query("INSERT INTO org.notes (body) VALUES ('Call back on Monday')")
            .execute(db.org())
            .await?;
        let outcome = db.apply_migration(id, "owner").await?;
        let migrations = db.migrations().await?;
        let mine = migrations.iter().find(|m| m.id == id);
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM org.notes WHERE body = 'Call back on Monday'")
                .fetch_one(db.org())
                .await?;
        let ok = match outcome {
            Outcome::Failed(reason) => {
                reason.contains("rows of notes")
                    && mine.is_some_and(|m| m.status == MigrationStatus::Failed)
            }
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(ok && count == 1)
    });
    checks.result(
        "an undo that stopped being safe is caught at apply time",
        check11,
    );

    let check12 = db.block_on(async {
        let migration = match db
            .propose_migration("ai", "Add a list of tasks", TASKS_UP, TASKS_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        db.reject_migration(id, "owner").await?;
        let status = status_of(&db, id).await?;
        let applying = db.apply_migration(id, "owner").await;
        Ok::<_, anyhow::Error>(status == Some(MigrationStatus::Rejected) && applying.is_err())
    });
    checks.result("a rejected proposal cannot be applied", check12);

    let mut visits_id = 0i64;
    let check13 = db.block_on(async {
        let migration = match db
            .propose_migration("ai", "Add a list of visits", VISITS_UP, VISITS_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        visits_id = migration.id;
        let applied = db.apply_migration(visits_id, "owner").await?;
        sqlx::query("INSERT INTO org.visits (customer_id, day) VALUES (1, current_date)")
            .execute(db.org())
            .await?;
        let undo = db.undo_migration(visits_id, "owner").await?;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.visits")
            .fetch_one(db.org())
            .await?;
        let migrations = db.migrations().await?;
        let mine = migrations.iter().find(|m| m.id == visits_id);
        let refused = match undo {
            Outcome::Failed(reason) => reason.contains("visits"),
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            applied == Outcome::Done
                && refused
                && count == 1
                && mine.is_some_and(|m| m.status == MigrationStatus::Applied && m.error.is_some()),
        )
    });
    checks.result(
        "undoing is refused once rows were put into what the change added",
        check13,
    );

    let check14 = db.block_on(async {
        sqlx::query("DELETE FROM org.visits")
            .execute(db.org())
            .await?;
        let undo = db.undo_migration(visits_id, "owner").await?;
        Ok::<_, anyhow::Error>(
            undo == Outcome::Done
                && status_of(&db, visits_id).await? == Some(MigrationStatus::Undone)
                && !table_exists(&db, "org.visits").await?,
        )
    });
    checks.result(
        "the same change can be undone once those rows are gone",
        check14,
    );

    let check15 = db.block_on(async {
        let migration = match db
            .propose_migration(
                "ai",
                "Add a phone number to customers",
                PHONE_UP,
                PHONE_DOWN,
            )
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        let applied = db.apply_migration(id, "owner").await?;
        sqlx::query("UPDATE org.customers SET phone = '555 0100' WHERE id = 1")
            .execute(db.org())
            .await?;
        let undo = db.undo_migration(id, "owner").await?;
        let phone: Option<String> =
            sqlx::query_scalar("SELECT phone FROM org.customers WHERE id = 1")
                .fetch_one(db.org())
                .await?;
        let refused = match undo {
            Outcome::Failed(reason) => reason.contains("customers"),
            Outcome::Done => false,
        };
        let kept = phone.as_deref() == Some("555 0100");
        sqlx::query("UPDATE org.customers SET phone = NULL WHERE id = 1")
            .execute(db.org())
            .await?;
        let undo2 = db.undo_migration(id, "owner").await?;
        let schema = db.org_schema().await?;
        let phone_column_gone = !schema
            .iter()
            .any(|item| item.kind == "column" && item.name == "customers.phone");
        Ok::<_, anyhow::Error>(
            applied == Outcome::Done
                && refused
                && kept
                && undo2 == Outcome::Done
                && phone_column_gone,
        )
    });
    checks.result(
        "an added column can be undone only while nothing was put in it",
        check15,
    );

    let mut rate_migration_id = 0i64;
    let mut rate_proposal_id = 0i64;

    let rule_waiting_check = db.block_on(async {
        let migration = match db
            .propose_migration("ai", "Keep a list of hourly rates", RATES_UP, RATES_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        rate_migration_id = migration.id;
        let proposal = db.add_rule("ai", rate_migration_id, RULE_CARD).await?;
        rate_proposal_id = proposal.id;
        let today = db.today().await?;
        let row = today.iter().find(|item| item.id == rate_proposal_id);
        let again = db.add_rule("ai", rate_migration_id, RULE_CARD).await;
        Ok::<_, anyhow::Error>(
            migration.status == MigrationStatus::Proposed
                && proposal.status == ProposalStatus::Waiting
                && proposal.migration == Some(rate_migration_id)
                && row.is_some_and(|item| {
                    item.state == ItemState::Waiting && item.name == "New rule"
                })
                && again.is_err()
                && !table_exists(&db, "org.rates").await?,
        )
    });
    checks.result(
        "a proposed change can wait on Today as a row",
        rule_waiting_check,
    );

    let rule_elsewhere_check = db.block_on(async {
        let apply = db.apply_migration(rate_migration_id, "owner").await;
        let reject = db.reject_migration(rate_migration_id, "owner").await;
        Ok::<_, anyhow::Error>(
            apply.is_err()
                && reject.is_err()
                && status_of(&db, rate_migration_id).await? == Some(MigrationStatus::Proposed),
        )
    });
    checks.result(
        "a change that waits on Today cannot be decided elsewhere",
        rule_elsewhere_check,
    );

    let rule_approve_check = db.block_on(async {
        let outcome = db.approve_proposal(rate_proposal_id, "owner").await?;
        let today = db.today().await?;
        let row = today.iter().find(|item| item.id == rate_proposal_id);
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done
                && table_exists(&db, "org.rates").await?
                && status_of(&db, rate_migration_id).await? == Some(MigrationStatus::Applied)
                && row.is_some_and(|item| item.state == ItemState::Approved),
        )
    });
    checks.result("approving the row applies the change", rule_approve_check);

    let rule_undo_rows_check = db.block_on(async {
        sqlx::query("INSERT INTO org.rates (name, rate) VALUES ('Roofer', 85)")
            .execute(db.org())
            .await?;
        let outcome = db.undo_proposal(rate_proposal_id, "owner").await?;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.rates")
            .fetch_one(db.org())
            .await?;
        let proposals = db.proposals().await?;
        let mine = proposals.iter().find(|p| p.id == rate_proposal_id);
        let refused = match outcome {
            Outcome::Failed(reason) => reason.contains("rates"),
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            refused
                && count == 1
                && status_of(&db, rate_migration_id).await? == Some(MigrationStatus::Applied)
                && mine.is_some_and(|p| p.status == ProposalStatus::Approved && p.error.is_some()),
        )
    });
    checks.result(
        "undoing the row is refused while the change holds rows",
        rule_undo_rows_check,
    );

    let rule_undo_again_check = db.block_on(async {
        sqlx::query("DELETE FROM org.rates")
            .execute(db.org())
            .await?;
        let first_undo = db.undo_proposal(rate_proposal_id, "owner").await?;
        let proposals_after_undo = db.proposals().await?;
        let waiting = proposals_after_undo
            .iter()
            .find(|p| p.id == rate_proposal_id)
            .is_some_and(|p| p.status == ProposalStatus::Waiting);
        let undone = first_undo == Outcome::Done
            && !table_exists(&db, "org.rates").await?
            && status_of(&db, rate_migration_id).await? == Some(MigrationStatus::Undone)
            && waiting;
        let again = db.approve_proposal(rate_proposal_id, "owner").await?;
        let applied_again = again == Outcome::Done
            && table_exists(&db, "org.rates").await?
            && status_of(&db, rate_migration_id).await? == Some(MigrationStatus::Applied);
        let second_undo = db.undo_proposal(rate_proposal_id, "owner").await?;
        Ok::<_, anyhow::Error>(
            undone
                && applied_again
                && second_undo == Outcome::Done
                && !table_exists(&db, "org.rates").await?,
        )
    });
    checks.result(
        "undoing the row undoes the change, and it can be approved again",
        rule_undo_again_check,
    );

    let rule_impossible_check = db.block_on(async {
        let migration = match db
            .propose_migration("ai", "Keep a list of staff", STAFF_UP, STAFF_DOWN)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let staff_migration_id = migration.id;
        let proposal = db.add_rule("ai", staff_migration_id, RULE_CARD).await?;
        let staff_row_id = proposal.id;
        sqlx::raw_sql(
            "BEGIN; SET LOCAL ROLE org; \
             CREATE TABLE org.staff (id bigint PRIMARY KEY); \
             COMMIT;",
        )
        .execute(db.org())
        .await?;
        let outcome = db.approve_proposal(staff_row_id, "owner").await?;
        let proposals = db.proposals().await?;
        let mine = proposals.iter().find(|p| p.id == staff_row_id);
        let failed = match outcome {
            Outcome::Failed(reason) => reason.contains("already exists"),
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            failed
                && mine.is_some_and(|p| p.status == ProposalStatus::Failed)
                && status_of(&db, staff_migration_id).await? == Some(MigrationStatus::Failed),
        )
    });
    checks.result(
        "a row whose change stopped being possible fails and says why",
        rule_impossible_check,
    );

    let role_apply_by_rows_check = db.block_on(async {
        sqlx::raw_sql(
            "BEGIN; SET LOCAL ROLE org; \
             CREATE TABLE org.role_guard (id bigint PRIMARY KEY); \
             COMMIT;",
        )
        .execute(db.org())
        .await?;
        let up = r#"DO $$ BEGIN
            IF EXISTS (SELECT 1 FROM org.role_guard) THEN
                EXECUTE 'ALTER ROLE org SET statement_timeout = ''5s''';
            END IF;
        END $$;"#;
        let migration = match db
            .propose_migration("ai", "Guard role settings by rows", up, "SELECT 1;")
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        sqlx::query("INSERT INTO org.role_guard (id) VALUES (1)")
            .execute(db.org())
            .await?;
        let settings_before = role_settings(&db).await?;
        let outcome = db.apply_migration(id, "owner").await?;
        let settings_after = role_settings(&db).await?;
        let migrations = db.migrations().await?;
        let mine = migrations.iter().find(|m| m.id == id);
        let refused = match outcome {
            Outcome::Failed(reason) => reason == ROLE_SETTINGS_PROBLEM,
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            refused
                && settings_after == settings_before
                && mine.is_some_and(|m| {
                    m.status == MigrationStatus::Failed
                        && m.error.as_deref() == Some(ROLE_SETTINGS_PROBLEM)
                }),
        )
    });
    checks.result(
        "a change that alters the role's settings after its trial is not applied",
        role_apply_by_rows_check,
    );

    let role_apply_by_sequence_check = db.block_on(async {
        sqlx::raw_sql("BEGIN; SET LOCAL ROLE org; CREATE SEQUENCE org.apply_counter; COMMIT;")
            .execute(db.org())
            .await?;
        let up = r#"DO $$ BEGIN
            IF nextval('org.apply_counter') = 3 THEN
                EXECUTE 'ALTER ROLE org SET default_transaction_read_only = on';
            END IF;
        END $$;"#;
        let migration = match db
            .propose_migration("ai", "Guard role settings by a sequence", up, "SELECT 1;")
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        let settings_before = role_settings(&db).await?;
        let outcome = db.apply_migration(id, "owner").await?;
        let settings_after = role_settings(&db).await?;
        let migrations = db.migrations().await?;
        let mine = migrations.iter().find(|m| m.id == id);
        let refused = match outcome {
            Outcome::Failed(reason) => reason == ROLE_SETTINGS_PROBLEM,
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            refused
                && settings_after == settings_before
                && mine.is_some_and(|m| {
                    m.status == MigrationStatus::Failed
                        && m.error.as_deref() == Some(ROLE_SETTINGS_PROBLEM)
                }),
        )
    });
    checks.result(
        "a change that alters the role's settings only when really applied is not applied",
        role_apply_by_sequence_check,
    );

    let role_undo_check = db.block_on(async {
        sqlx::raw_sql("BEGIN; SET LOCAL ROLE org; CREATE SEQUENCE org.undo_counter; COMMIT;")
            .execute(db.org())
            .await?;
        let up = "CREATE TABLE org.role_undo_dynamic (id bigint PRIMARY KEY);";
        let down = r#"DROP TABLE org.role_undo_dynamic;
        DO $$ BEGIN
            IF nextval('org.undo_counter') = 4 THEN
                EXECUTE 'ALTER ROLE org SET default_transaction_read_only = on';
            END IF;
        END $$;"#;
        let migration = match db
            .propose_migration("ai", "Guard role settings when undoing", up, down)
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let id = migration.id;
        let applied = db.apply_migration(id, "owner").await?;
        let settings_before = role_settings(&db).await?;
        let undo = db.undo_migration(id, "owner").await?;
        let settings_after = role_settings(&db).await?;
        let migrations = db.migrations().await?;
        let mine = migrations.iter().find(|m| m.id == id);
        let refused = match undo {
            Outcome::Failed(reason) => reason == ROLE_SETTINGS_PROBLEM,
            Outcome::Done => false,
        };
        Ok::<_, anyhow::Error>(
            applied == Outcome::Done
                && refused
                && settings_after == settings_before
                && table_exists(&db, "org.role_undo_dynamic").await?
                && mine.is_some_and(|m| {
                    m.status == MigrationStatus::Applied
                        && m.error.as_deref() == Some(ROLE_SETTINGS_PROBLEM)
                }),
        )
    });
    checks.result(
        "a change whose undo alters the role's settings only when really undone is not undone",
        role_undo_check,
    );

    let check16 = db.block_on(async {
        let entries = db.audit_log().await?;
        let has = |actor: &str, action: &str| {
            entries
                .iter()
                .any(|entry| entry.actor == actor && entry.action == action)
        };
        let pairs = has("ai", "migration.proposed")
            && has("owner", "migration.applied")
            && has("owner", "migration.undone")
            && has("owner", "migration.failed")
            && has("owner", "migration.rejected")
            && has("owner", "migration.undo_failed");
        let before = entries.len();
        let update = sqlx::query("UPDATE blank_core.audit_log SET actor = 'x'")
            .execute(db.core())
            .await;
        let delete = sqlx::query("DELETE FROM blank_core.audit_log")
            .execute(db.core())
            .await;
        let after = db.audit_log().await?.len();
        Ok::<_, anyhow::Error>(pairs && update.is_err() && delete.is_err() && after == before)
    });
    checks.result(
        "the audit log has the expected lines and cannot be changed",
        check16,
    );

    let before_restart = db.block_on(async {
        let list = db.migrations().await?;
        Ok::<_, anyhow::Error>(
            list.into_iter()
                .map(|migration| (migration.id, migration.status))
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
        install_dir,
        state_dir,
        person: None,
    })?;
    let check14 = db.block_on(async {
        let list = db.migrations().await?;
        let after: Vec<(i64, MigrationStatus)> = list
            .into_iter()
            .map(|migration| (migration.id, migration.status))
            .collect();
        Ok::<_, anyhow::Error>(
            before_restart.is_some_and(|before| before == after && !after.is_empty()),
        )
    });
    checks.result(
        "migrations have the same ids and statuses after a restart",
        check14,
    );
    match db.stop() {
        Ok(()) => checks.record("database stops after restart", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops after restart", false);
        }
    }
    drop(db);
    Ok(())
}

async fn table_exists(db: &Database, table: &str) -> anyhow::Result<bool> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
        .bind(table)
        .fetch_one(db.org())
        .await?;
    Ok(exists)
}

async fn status_of(db: &Database, id: i64) -> anyhow::Result<Option<MigrationStatus>> {
    Ok(db
        .migrations()
        .await?
        .into_iter()
        .find(|migration| migration.id == id)
        .map(|migration| migration.status))
}

async fn role_settings(db: &Database) -> anyhow::Result<Vec<String>> {
    let items = db.org_schema().await?;
    Ok(items
        .into_iter()
        .filter(|item| item.kind == "role settings")
        .map(|item| format!("{}: {}", item.name, item.definition))
        .collect())
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "blank_db_migrations_{}_{}",
        std::process::id(),
        nanos
    ))
}
