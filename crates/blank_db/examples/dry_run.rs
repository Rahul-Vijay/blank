use blank_db::{
    ChangeKind, CheckOutcome, Database, DbConfig, DryRunCheck, DryRunStep, SchemaChange, SchemaItem,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const JOBS_UP: &str = "CREATE TABLE org.jobs (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint NOT NULL REFERENCES org.customers(id), starts_on date); CREATE INDEX jobs_customer_idx ON org.jobs (customer_id);";
const JOBS_DOWN: &str = "DROP TABLE org.jobs;";
const ROLE_SETTINGS_PROBLEM: &str = "A change cannot alter the settings of the workspace's role.";
const LEAD_UP: &str = "ALTER TABLE org.customers ADD COLUMN lead_source text;";
const LEAD_DOWN: &str = "ALTER TABLE org.customers DROP COLUMN lead_source;";
const LEAD_ROWS: &str = r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"lead_source":"Referral"}},
 {"op":"update","table":"customers","key":{"id":2},"set":{"lead_source":"Website"}}]"#;
const WRONG_LEAD_ROWS: &str = r#"[{"op":"update","table":"customers","key":{"id":1},"set":{"lead_source":"Referral"}},
 {"op":"update","table":"customers","key":{"id":2},"set":{"name":null}}]"#;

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
        println!("FAIL dry_run: {error:#}");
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
             COMMIT;",
        )
        .execute(db.org())
        .await
    });
    if let Err(error) = setup {
        println!("  error: {error}");
        return Err(error.into());
    }

    let check1 = db.block_on(async {
        let numbers: Vec<i32> =
            sqlx::query_scalar("SELECT number FROM blank_core.own_sql_files ORDER BY number")
                .fetch_all(db.core())
                .await?;
        let n = numbers.len();
        let rising =
            numbers.first() == Some(&1) && numbers.windows(2).all(|pair| pair[0] < pair[1]);
        Ok::<_, anyhow::Error>((n >= 3 && rising).then_some(n as i64))
    });
    let expected_files = match check1 {
        Ok(Some(n)) => {
            checks.record("own_sql_files holds every file once, numbered from 1", true);
            n
        }
        Ok(None) => {
            checks.record(
                "own_sql_files holds every file once, numbered from 1",
                false,
            );
            0
        }
        Err(error) => {
            println!("  error: {error:#}");
            checks.record(
                "own_sql_files holds every file once, numbered from 1",
                false,
            );
            0
        }
    };

    let initial_schema = match db.block_on(db.org_schema()) {
        Ok(items) => {
            let ok = has_schema_item(&items, "table", "customers", Some(""))
                && has_schema_item(&items, "column", "customers.email", Some("text"))
                && has_schema_item(&items, "constraint", "customers.customers_pkey", None);
            checks.record(
                "org_schema has customers, customers.email and its primary key",
                ok,
            );
            items
        }
        Err(error) => {
            println!("  error: {error:#}");
            checks.record(
                "org_schema has customers, customers.email and its primary key",
                false,
            );
            Vec::new()
        }
    };

    let good = db.block_on(db.dry_run(JOBS_UP, JOBS_DOWN));
    let good_ok = match &good {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && has_change(&dry_run.changes, ChangeKind::Added, "table", "jobs")
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Added,
                    "column",
                    "jobs.starts_on",
                )
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Added,
                    "index",
                    "jobs_customer_idx",
                )
                && dry_run.left_after_undo.is_empty()
                && dry_run.rows_not_restored.is_empty()
                && dry_run.undo_restores()
        }
        Err(_) => false,
    };
    if let Err(error) = &good {
        println!("  error: {error:#}");
    }
    checks.record("a good change is reported and undone completely", good_ok);

    let kinds = db.block_on(db.dry_run(
        "CREATE RULE keep_customers AS ON DELETE TO org.customers DO INSTEAD NOTHING; \
         CREATE TYPE org.address AS (street text, city text);",
        "DROP TYPE org.address; DROP RULE keep_customers ON org.customers;",
    ));
    let kinds_ok = match &kinds {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Added,
                    "rule",
                    "customers.keep_customers",
                )
                && has_change(&dry_run.changes, ChangeKind::Added, "type", "address")
                && dry_run.undo_restores()
        }
        Err(_) => false,
    };
    if let Err(error) = &kinds {
        println!("  error: {error:#}");
    }
    checks.record(
        "a rule and a type made of fields are seen and undone",
        kinds_ok,
    );

    let rights = db.block_on(db.dry_run(
        "GRANT SELECT ON org.customers TO blank_core; \
         ALTER TABLE org.customers ENABLE ROW LEVEL SECURITY;",
        "ALTER TABLE org.customers DISABLE ROW LEVEL SECURITY;",
    ));
    let rights_ok = match &rights {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && has_change(&dry_run.changes, ChangeKind::Added, "rights", "customers")
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Added,
                    "row security",
                    "customers",
                )
                && dry_run.left_after_undo.len() == 1
                && has_change(
                    &dry_run.left_after_undo,
                    ChangeKind::Added,
                    "rights",
                    "customers",
                )
                && !dry_run.undo_restores()
        }
        Err(_) => false,
    };
    if let Err(error) = &rights {
        println!("  error: {error:#}");
    }
    checks.record(
        "a right that is given and not taken back is reported",
        rights_ok,
    );

    let role_settings_before = read_role_settings(&db).ok();

    let role_in_database = db.block_on(db.dry_run(
        "ALTER ROLE org IN DATABASE blank SET statement_timeout = '5s';",
        "ALTER ROLE org IN DATABASE blank RESET statement_timeout;",
    ));
    let role_in_database_ok = match &role_in_database {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && dry_run.undo_restores()
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Altered,
                    "role settings",
                    "org",
                )
                && dry_run.problem().as_deref() == Some(ROLE_SETTINGS_PROBLEM)
        }
        Err(_) => false,
    };
    if let Err(error) = &role_in_database {
        println!("  error: {error:#}");
    }
    checks.record(
        "a change that sets an option on the role is refused with the sentence, even though its down takes the option back",
        role_in_database_ok,
    );

    let role_in_down = db.block_on(db.dry_run(
        "CREATE TABLE org.jobs ();",
        "DROP TABLE org.jobs; ALTER ROLE org SET statement_timeout = '5s';",
    ));
    let role_in_down_ok = match &role_in_down {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && !dry_run.left_after_undo.is_empty()
                && dry_run.problem().as_deref() == Some(ROLE_SETTINGS_PROBLEM)
        }
        Err(_) => false,
    };
    if let Err(error) = &role_in_down {
        println!("  error: {error:#}");
    }
    checks.record(
        "a change that sets an option only in its down is refused with the sentence",
        role_in_down_ok,
    );

    let role_everywhere = db.block_on(db.dry_run(
        "ALTER ROLE org SET default_transaction_read_only = on;",
        "ALTER ROLE org RESET default_transaction_read_only;",
    ));
    let role_everywhere_ok = match &role_everywhere {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && dry_run.undo_restores()
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Added,
                    "role settings",
                    "org everywhere",
                )
                && dry_run.problem().as_deref() == Some(ROLE_SETTINGS_PROBLEM)
        }
        Err(_) => false,
    };
    if let Err(error) = &role_everywhere {
        println!("  error: {error:#}");
    }
    checks.record(
        "a change that sets an option for the role everywhere is refused with the sentence",
        role_everywhere_ok,
    );

    let role_settings_after = read_role_settings(&db);
    let role_settings_kept = match (&role_settings_before, role_settings_after) {
        (Some(before), Ok(after)) => before == &after,
        (None, _) | (_, Err(_)) => false,
    };
    checks.record(
        "after these trials the role's settings are what they were before",
        role_settings_kept,
    );

    let with_rows = db.block_on(db.dry_run_with_rows(LEAD_UP, LEAD_DOWN, LEAD_ROWS));
    let rows_kept = db.block_on(customer_rows(&db));
    let column_gone = column_is_gone(&db, "customers", "lead_source").unwrap_or(false);
    let with_rows_ok = match (&with_rows, &rows_kept) {
        (Ok(dry_run), Ok(kept)) => {
            dry_run.failure.is_none()
                && dry_run.rows_failure.is_none()
                && dry_run.problem().is_none()
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Added,
                    "column",
                    "customers.lead_source",
                )
                && dry_run.left_after_undo.is_empty()
                && dry_run.rows_not_restored.is_empty()
                && dry_run.undo_restores()
                && *kept
                    == "1:First customer:first@example.com,2:Second customer:second@example.com"
                && column_gone
        }
        _ => false,
    };
    if let Err(error) = &with_rows {
        println!("  error: {error:#}");
    }
    checks.record(
        "a new column and the rows that fill it are tried together and nothing is kept",
        with_rows_ok,
    );

    let wrong_rows = db.block_on(db.dry_run_with_rows(LEAD_UP, LEAD_DOWN, WRONG_LEAD_ROWS));
    let rows_kept = db.block_on(customer_rows(&db));
    let column_gone = column_is_gone(&db, "customers", "lead_source").unwrap_or(false);
    let wrong_rows_ok = match (&wrong_rows, &rows_kept) {
        (Ok(dry_run), Ok(kept)) => {
            let reason = dry_run.problem().unwrap_or_default();
            dry_run.failure.is_none()
                && dry_run.rows_failure.as_deref().is_some_and(|why| {
                    why.contains("null value in column \"name\"") && why.contains("customers")
                })
                && reason.contains("The row changes would not work:")
                && reason.contains("null value in column \"name\"")
                && *kept
                    == "1:First customer:first@example.com,2:Second customer:second@example.com"
                && column_gone
        }
        _ => false,
    };
    if let Err(error) = &wrong_rows {
        println!("  error: {error:#}");
    }
    checks.record(
        "a wrong value in the rows is reported with which change failed",
        wrong_rows_ok,
    );

    let login: String = db.block_on(async {
        sqlx::query_scalar("SELECT session_user")
            .fetch_one(db.org())
            .await
    })?;
    let trial_checks = vec![
        DryRunCheck {
            as_login: login.clone(),
            sql: "SELECT count(*) AS n FROM org.trial_rows;".to_string(),
        },
        DryRunCheck {
            as_login: login.clone(),
            sql: "UPDATE org.trial_rows SET name = 'changed' WHERE id = 1 RETURNING id".to_string(),
        },
        DryRunCheck {
            as_login: login.clone(),
            sql: "UPDATE org.trial_rows SET name = 'changed' WHERE id = 999 RETURNING id -- none"
                .to_string(),
        },
        DryRunCheck {
            as_login: login.clone(),
            sql: "SELECT * FROM org.no_such_table".to_string(),
        },
        DryRunCheck {
            as_login: login.clone(),
            sql: "SELECT count(*) AS n FROM org.trial_rows".to_string(),
        },
        DryRunCheck {
            as_login: "nobody_here".to_string(),
            sql: "SELECT 1 AS one".to_string(),
        },
        DryRunCheck {
            as_login: login.clone(),
            sql: "DELETE FROM org.trial_rows RETURNING id".to_string(),
        },
        DryRunCheck {
            as_login: login,
            sql: "SELECT count(*) AS n FROM org.trial_rows".to_string(),
        },
    ];
    let checked = db.block_on(db.dry_run_with_checks(
        "CREATE TABLE org.trial_rows (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, \
         name text); INSERT INTO org.trial_rows (name) VALUES ('one'), ('two');",
        "DROP TABLE org.trial_rows;",
        None,
        trial_checks,
    ));
    let (count_ok, update_ok, failed_ok, nobody_ok, delete_ok, kept_ok) = match &checked {
        Ok(dry_run) => {
            let outcomes: Vec<&CheckOutcome> =
                dry_run.checks.iter().map(|check| &check.outcome).collect();
            let good = dry_run.failure.is_none()
                && dry_run.rows_failure.is_none()
                && dry_run.undo_restores()
                && outcomes.len() == 8;
            let rows = |at: usize| match outcomes.get(at) {
                Some(CheckOutcome::Rows(read)) => Some(read),
                _ => None,
            };
            let refused = |at: usize| match outcomes.get(at) {
                Some(CheckOutcome::Refused(why)) => Some(why.as_str()),
                _ => None,
            };
            let count_ok =
                good && rows(0).is_some_and(|read| read.rows == [r#"{"n":2}"#] && !read.more);
            let update_ok = good
                && rows(1).is_some_and(|read| read.rows == [r#"{"id":1}"#])
                && rows(2).is_some_and(|read| read.rows.is_empty());
            let failed_ok = good
                && refused(3).is_some_and(|why| !why.is_empty())
                && rows(4).is_some_and(|read| read.rows == [r#"{"n":2}"#]);
            let nobody_ok = good && refused(5).is_some_and(|why| why.contains("nobody_here"));
            let delete_ok = good
                && rows(6).is_some_and(|read| read.rows.len() == 2)
                && rows(7).is_some_and(|read| read.rows == [r#"{"n":2}"#]);
            let kept_ok = table_is_gone(&db, "org.trial_rows").unwrap_or(false);
            (
                count_ok, update_ok, failed_ok, nobody_ok, delete_ok, kept_ok,
            )
        }
        Err(error) => {
            println!("  error: {error:#}");
            (false, false, false, false, false, false)
        }
    };
    checks.record("a check counts the rows as its person", count_ok);
    checks.record(
        "a check's update gives the row it matched, and no rows when it matched none",
        update_ok,
    );
    checks.record(
        "a check that fails gives a refusal and the checks after it still run",
        failed_ok,
    );
    checks.record(
        "a check as a login that is not there gives a refusal",
        nobody_ok,
    );
    checks.record(
        "a check that deletes every row is rolled back before the next check",
        delete_ok,
    );
    checks.record(
        "after a trial with checks nothing it made is there",
        kept_ok,
    );

    let fuller = db.block_on(db.dry_run(
        "ALTER TABLE org.customers SET (fillfactor = 70); \
         ALTER TABLE org.customers ALTER COLUMN email SET STATISTICS 500; \
         COMMENT ON SCHEMA org IS 'The workspace';",
        "COMMENT ON SCHEMA org IS NULL; \
         ALTER TABLE org.customers ALTER COLUMN email SET STATISTICS DEFAULT; \
         ALTER TABLE org.customers RESET (fillfactor);",
    ));
    let fuller_ok = match &fuller {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && has_change(&dry_run.changes, ChangeKind::Altered, "table", "customers")
                && has_change(
                    &dry_run.changes,
                    ChangeKind::Altered,
                    "column",
                    "customers.email",
                )
                && has_change(&dry_run.changes, ChangeKind::Added, "comment", "schema org")
                && dry_run.undo_restores()
        }
        Err(_) => false,
    };
    if let Err(error) = &fuller {
        println!("  error: {error:#}");
    }
    checks.record(
        "a table option, a column setting and a comment on the schema are seen and undone",
        fuller_ok,
    );

    let schema_kept = db.block_on(db.org_schema());
    checks.result(
        "the org schema is the same after the dry run",
        match schema_kept {
            Ok(items) => Ok(items == initial_schema),
            Err(error) => Err(error),
        },
    );

    let incomplete = db.block_on(db.dry_run(JOBS_UP, "SELECT 1;"));
    let incomplete_ok = match &incomplete {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && !dry_run.left_after_undo.is_empty()
                && !dry_run.undo_restores()
        }
        Err(_) => false,
    };
    if let Err(error) = &incomplete {
        println!("  error: {error:#}");
    }
    checks.record(
        "an undo that does not undo leaves a difference",
        incomplete_ok && table_is_gone(&db, "org.jobs").unwrap_or(false),
    );

    let lossy = db.block_on(db.dry_run(
        "ALTER TABLE org.customers DROP COLUMN email;",
        "ALTER TABLE org.customers ADD COLUMN email text;",
    ));
    let lossy_ok = match &lossy {
        Ok(dry_run) => {
            dry_run.failure.is_none()
                && dry_run.left_after_undo.is_empty()
                && dry_run.rows_not_restored == vec!["customers".to_string()]
                && !dry_run.undo_restores()
        }
        Err(_) => false,
    };
    if let Err(error) = &lossy {
        println!("  error: {error:#}");
    }
    checks.record(
        "an undo that loses rows is reported",
        lossy_ok && non_null_emails_still_there(&db).unwrap_or(false),
    );

    check_refusal(
        &db,
        checks,
        "a script that tries to commit is refused at up",
        "CREATE TABLE org.sneaky (); COMMIT;",
        "DROP TABLE org.sneaky;",
        DryRunStep::Up,
        None,
        Some("org.sneaky"),
    );

    check_refusal(
        &db,
        checks,
        "a commit hidden in a block is refused at up",
        "DO $$ BEGIN CREATE TABLE org.sneaky (); COMMIT; END $$;",
        "DROP TABLE org.sneaky;",
        DryRunStep::Up,
        None,
        Some("org.sneaky"),
    );

    check_refusal(
        &db,
        checks,
        "reaching for Blank's own tables is refused at up",
        "DELETE FROM blank_core.own_sql_files;",
        "SELECT 1;",
        DryRunStep::Up,
        Some("permission denied"),
        None,
    );
    let own_count = db.block_on(async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM blank_core.own_sql_files")
            .fetch_one(db.core())
            .await
    });
    checks.result(
        "own_sql_files is unchanged",
        match own_count {
            Ok(count) => Ok(count == expected_files),
            Err(error) => Err(error.into()),
        },
    );

    let failing_undo =
        db.block_on(db.dry_run("CREATE TABLE org.jobs ();", "DROP TABLE org.no_such_table;"));
    let failing_undo_ok = match &failing_undo {
        Ok(dry_run) => {
            matches!(
                &dry_run.failure,
                Some(failure) if failure.step == DryRunStep::Down
            ) && !dry_run.changes.is_empty()
        }
        Err(_) => false,
    };
    if let Err(error) = &failing_undo {
        println!("  error: {error:#}");
    }
    checks.record(
        "a failing undo is refused at down",
        failing_undo_ok && table_is_gone(&db, "org.jobs").unwrap_or(false),
    );

    let core_doorway = db.block_on(async {
        sqlx::query("SELECT blank.run('SELECT 1')")
            .execute(db.core())
            .await
            .is_err()
    });
    checks.record("the core role cannot use the doorway", core_doorway);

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
    let restart_ok = db.block_on(async {
        let own: i64 = sqlx::query_scalar("SELECT count(*) FROM blank_core.own_sql_files")
            .fetch_one(db.core())
            .await?;
        let customers: i64 = sqlx::query_scalar("SELECT count(*) FROM org.customers")
            .fetch_one(db.org())
            .await?;
        Ok::<_, anyhow::Error>(own == expected_files && customers == 2)
    });
    checks.result(
        "after a restart own_sql_files is unchanged and customers has 2",
        restart_ok,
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

#[allow(clippy::too_many_arguments)]
fn check_refusal(
    db: &Database,
    checks: &mut Checks,
    name: &str,
    up: &str,
    down: &str,
    step: DryRunStep,
    message_part: Option<&str>,
    gone_table: Option<&str>,
) {
    let result = db.block_on(db.dry_run(up, down));
    let ok = match &result {
        Ok(dry_run) => {
            let refused = matches!(
                &dry_run.failure,
                Some(failure) if failure.step == step
                    && message_part.is_none_or(|part| failure.message.contains(part))
            );
            let gone = gone_table
                .map(|table| table_is_gone(db, table))
                .transpose()
                .map(|gone| gone.unwrap_or(true));
            match gone {
                Ok(gone) => refused && gone,
                Err(error) => {
                    println!("  error: {error:#}");
                    false
                }
            }
        }
        Err(error) => {
            println!("  error: {error:#}");
            false
        }
    };
    checks.record(name, ok);
}

fn table_is_gone(db: &Database, table: &str) -> anyhow::Result<bool> {
    let table = table.to_string();
    let gone = db.block_on(async {
        sqlx::query_scalar::<_, bool>("SELECT to_regclass($1) IS NULL")
            .bind(table)
            .fetch_one(db.org())
            .await
    })?;
    Ok(gone)
}

fn read_role_settings(db: &Database) -> anyhow::Result<Vec<String>> {
    let items = db.block_on(db.org_schema())?;
    Ok(items
        .into_iter()
        .filter(|item| item.kind == "role settings")
        .map(|item| format!("{}: {}", item.name, item.definition))
        .collect())
}

fn non_null_emails_still_there(db: &Database) -> anyhow::Result<bool> {
    let count = db.block_on(async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM org.customers WHERE email IS NOT NULL")
            .fetch_one(db.org())
            .await
    })?;
    Ok(count == 2)
}

async fn customer_rows(db: &Database) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(string_agg(id || ':' || name || ':' || coalesce(email, ''), ',' ORDER BY id), '') FROM org.customers",
    )
    .fetch_one(db.org())
    .await?)
}

fn column_is_gone(db: &Database, table: &str, column: &str) -> anyhow::Result<bool> {
    let exists: bool = db.block_on(async {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_attribute a \
             JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
             WHERE c.relnamespace = 'org'::regnamespace AND c.relname = $1 \
               AND a.attname = $2 AND NOT a.attisdropped)",
        )
        .bind(table)
        .bind(column)
        .fetch_one(db.org())
        .await
    })?;
    Ok(!exists)
}

fn has_schema_item(items: &[SchemaItem], kind: &str, name: &str, definition: Option<&str>) -> bool {
    items.iter().any(|item| {
        item.kind == kind
            && item.name == name
            && definition.is_none_or(|definition| item.definition == definition)
    })
}

fn has_change(changes: &[SchemaChange], change: ChangeKind, kind: &str, name: &str) -> bool {
    changes
        .iter()
        .any(|item| item.change == change && item.kind == kind && item.name == name)
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_dry_run_{}_{}", std::process::id(), nanos))
}
