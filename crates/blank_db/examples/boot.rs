use blank_db::{Database, DbConfig, MigrationProposal, Outcome};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
        println!("FAIL boot: {error:#}");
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

    let version = db.block_on(async {
        sqlx::query_scalar::<_, String>("SELECT version()")
            .fetch_one(db.core())
            .await
    });
    match version {
        Ok(version) => {
            println!("server version: {version}");
            checks.record(
                "server is PostgreSQL 17",
                version.starts_with("PostgreSQL 17"),
            );
        }
        Err(error) => {
            println!("  error: {error}");
            checks.record("server is PostgreSQL 17", false);
        }
    }

    check_current_users(&db, "", checks);
    check_time_zone(&db, checks);

    let org_workspace = db.block_on(async {
        sqlx::query("CREATE TABLE org.boot_check (id int primary key, note text)")
            .execute(db.org())
            .await?;
        sqlx::query("INSERT INTO org.boot_check (id, note) VALUES (1, 'ok')")
            .execute(db.org())
            .await?;
        let note: String = sqlx::query_scalar("SELECT note FROM org.boot_check WHERE id = 1")
            .fetch_one(db.org())
            .await?;
        sqlx::query("DROP TABLE org.boot_check")
            .execute(db.org())
            .await?;
        Ok::<_, sqlx::Error>(note == "ok")
    });
    checks.result(
        "org can create, fill, read and drop a table in schema org",
        org_workspace.map_err(Into::into),
    );

    let core_created = db.block_on(async {
        sqlx::query("CREATE TABLE blank_core.x (id int)")
            .execute(db.core())
            .await
    });
    if let Err(error) = core_created {
        println!("  error: {error}");
        checks.record("org cannot create a table in schema blank_core", false);
        checks.record("org cannot read a table in schema blank_core", false);
    } else {
        let org_create = db.block_on(async {
            sqlx::query("CREATE TABLE blank_core.x (id int)")
                .execute(db.org())
                .await
        });
        let refused = matches!(&org_create, Err(error) if is_permission_denied(error));
        if let Err(error) = &org_create
            && !refused
        {
            println!("  unexpected error: {error}");
        }
        checks.record("org cannot create a table in schema blank_core", refused);

        let org_select = db.block_on(async {
            sqlx::query_scalar::<_, i32>("SELECT id FROM blank_core.x")
                .fetch_one(db.org())
                .await
        });
        let refused = matches!(&org_select, Err(error) if is_permission_denied(error));
        if let Err(error) = &org_select
            && !refused
        {
            println!("  unexpected error: {error}");
        }
        checks.record("org cannot read a table in schema blank_core", refused);

        if let Err(error) = db.block_on(async {
            sqlx::query("DROP TABLE blank_core.x")
                .execute(db.core())
                .await
        }) {
            println!("  error: {error}");
        }
    }

    {
        let second = Database::start(DbConfig {
            install_dir: install_dir.clone(),
            state_dir: state_dir.clone(),
            person: None,
        });
        let mut ok = false;
        match second {
            Ok(second_db) => {
                let _ = second_db.stop();
                drop(second_db);
            }
            Err(error) => {
                let message = format!("{error:#}");
                if !message.contains("already open") {
                    println!("  error: {message}");
                } else {
                    match db.block_on(async {
                        sqlx::query_scalar::<_, i32>("SELECT 1")
                            .fetch_one(db.core())
                            .await
                    }) {
                        Ok(1) => ok = true,
                        Ok(other) => println!("  unexpected answer: {other}"),
                        Err(error) => println!("  error: {error}"),
                    }
                }
            }
        }
        checks.record("a folder that is already open cannot be opened again", ok);
    }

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
    check_current_users(&db, "after restart, ", checks);
    match db.stop() {
        Ok(()) => checks.record("database stops after restart", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops after restart", false);
        }
    }
    drop(db);
    check_people(&install_dir, &state_dir, checks)?;
    Ok(())
}

fn config(install_dir: &Path, state_dir: &Path, person: Option<&str>) -> DbConfig {
    DbConfig {
        install_dir: install_dir.to_path_buf(),
        state_dir: state_dir.to_path_buf(),
        person: person.map(str::to_string),
    }
}

fn check_people(install_dir: &Path, state_dir: &Path, checks: &mut Checks) -> anyhow::Result<()> {
    let db = Database::start(config(install_dir, state_dir, None))?;
    let admin_open = db.block_on(async {
        let session_user: String = sqlx::query_scalar("SELECT session_user")
            .fetch_one(db.org())
            .await?;
        let in_org: bool = sqlx::query_scalar("SELECT pg_has_role('admin', 'org', 'USAGE')")
            .fetch_one(db.org())
            .await?;
        let in_ai: bool = sqlx::query_scalar("SELECT pg_has_role('admin', 'ai', 'USAGE')")
            .fetch_one(db.org())
            .await?;
        let org_can_login: bool =
            sqlx::query_scalar("SELECT rolcanlogin FROM pg_roles WHERE rolname = 'org'")
                .fetch_one(db.org())
                .await?;
        Ok::<_, anyhow::Error>(session_user == "admin" && in_org && in_ai && !org_can_login)
    });
    checks.result(
        "a new workspace opens as admin, which is in org and ai while org cannot log in",
        admin_open,
    );

    let made = db.block_on(async {
        let migration = match db
            .propose_migration(
                "admin",
                "Add pat and a table",
                "CREATE TABLE org.people_probe (id integer PRIMARY KEY); CREATE ROLE pat LOGIN",
                "DROP ROLE pat; DROP TABLE org.people_probe",
            )
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(report) => {
                println!("  error: {:?}", report.problem());
                return Ok(false);
            }
        };
        let proposal = db
            .add_rule(
                "admin",
                migration.id,
                r#"{"name":"Add pat","plan":"Make a table and a person called pat."}"#,
            )
            .await?;
        let outcome = db.approve_proposal(proposal.id, "admin").await?;
        let owner: Option<String> = sqlx::query_scalar(
            "SELECT pg_get_userbyid(relowner) FROM pg_class \
             WHERE oid = to_regclass('org.people_probe')",
        )
        .fetch_optional(db.org())
        .await?;
        let pat: Option<bool> =
            sqlx::query_scalar("SELECT rolcanlogin FROM pg_roles WHERE rolname = 'pat'")
                .fetch_optional(db.org())
                .await?;
        Ok::<_, anyhow::Error>(
            outcome == Outcome::Done && owner.as_deref() == Some("org") && pat == Some(true),
        )
    });
    checks.result(
        "a structure change approved as admin makes a table owned by org and a person pat",
        made,
    );
    db.stop()?;
    drop(db);

    let db = Database::start(config(install_dir, state_dir, Some("pat")))?;
    let pat_open = db.block_on(async {
        let session_user: String = sqlx::query_scalar("SELECT session_user")
            .fetch_one(db.org())
            .await?;
        let can_read: bool =
            sqlx::query_scalar("SELECT has_table_privilege('org.people_probe', 'SELECT')")
                .fetch_one(db.org())
                .await?;
        let mut conn = db.org().acquire().await?;
        let mut tx = sqlx::Connection::begin(&mut *conn).await?;
        let role_refused = sqlx::query("SET LOCAL ROLE org")
            .execute(&mut *tx)
            .await
            .is_err();
        let _ = tx.rollback().await;
        drop(conn);
        let stored_before = db.migrations().await?.len();
        let try_refused = match db
            .propose_migration(
                "pat",
                "Make a table",
                "CREATE TABLE org.pat_made (id integer)",
                "DROP TABLE org.pat_made",
            )
            .await?
        {
            MigrationProposal::Refused(report) => report.failure.is_some(),
            MigrationProposal::Recorded(_) => false,
        };
        let stored_after = db.migrations().await?.len();
        let made_table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('org.pat_made')::text")
                .fetch_one(db.org())
                .await?;
        Ok::<_, anyhow::Error>(
            session_user == "pat"
                && !can_read
                && role_refused
                && try_refused
                && stored_after == stored_before
                && made_table.is_none(),
        )
    });
    checks.result(
        "pat opens the workspace but cannot read the table, switch to org or make a table",
        pat_open,
    );
    db.stop()?;
    drop(db);

    let db = Database::start(config(install_dir, state_dir, None))?;
    let turned_off = db.block_on(async {
        let migration = match db
            .propose_migration(
                "admin",
                "Turn pat's login off",
                "ALTER ROLE pat NOLOGIN",
                "ALTER ROLE pat LOGIN",
            )
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(report) => {
                println!("  error: {:?}", report.problem());
                return Ok(false);
            }
        };
        let proposal = db
            .add_rule(
                "admin",
                migration.id,
                r#"{"name":"Turn pat's login off","plan":"Stop pat from opening the workspace."}"#,
            )
            .await?;
        let outcome = db.approve_proposal(proposal.id, "admin").await?;
        Ok::<_, anyhow::Error>(outcome == Outcome::Done)
    });
    checks.result(
        "a change approved as admin turns pat's login off",
        turned_off,
    );
    db.stop()?;
    drop(db);

    let pat_again = Database::start(config(install_dir, state_dir, Some("pat")));
    let refused = match pat_again {
        Ok(db) => {
            let _ = db.stop();
            drop(db);
            false
        }
        Err(error) => {
            let message = format!("{error:#}");
            if message != "pat can no longer open this workspace." {
                println!("  error: {message}");
            }
            message == "pat can no longer open this workspace."
        }
    };
    checks.record(
        "opening as pat fails because pat can no longer open this workspace",
        refused,
    );

    let nobody = Database::start(config(install_dir, state_dir, Some("nobody_here")));
    let refused = match nobody {
        Ok(db) => {
            let _ = db.stop();
            drop(db);
            false
        }
        Err(error) => {
            let message = format!("{error:#}");
            if message != "There is no person called nobody_here in this workspace." {
                println!("  error: {message}");
            }
            message == "There is no person called nobody_here in this workspace."
        }
    };
    checks.record(
        "opening as nobody_here fails because there is no such person",
        refused,
    );

    let db = Database::start(config(install_dir, state_dir, None))?;
    let admin_again = db.block_on(async {
        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('org.people_probe')::text")
                .fetch_one(db.org())
                .await?;
        let lists_ok = db.lists().await.is_ok();
        let today_ok = db.today().await.is_ok();
        Ok::<_, anyhow::Error>(table.is_some() && lists_ok && today_ok)
    });
    checks.result(
        "admin opens the workspace again and the table, lists and Today read",
        admin_again,
    );
    db.stop()?;
    drop(db);
    Ok(())
}

fn check_time_zone(db: &Database, checks: &mut Checks) {
    let zone = db.time_zone();
    println!("time zone: {zone}");
    let (core, org) = db.block_on(async {
        let core: Result<String, sqlx::Error> =
            sqlx::query_scalar("SELECT current_setting('TimeZone')")
                .fetch_one(db.core())
                .await;
        let org: Result<String, sqlx::Error> =
            sqlx::query_scalar("SELECT current_setting('TimeZone')")
                .fetch_one(db.org())
                .await;
        (core, org)
    });
    let mut ok = true;
    match core {
        Ok(name) if name == zone => {}
        Ok(name) => {
            println!("core TimeZone: {name}");
            ok = false;
        }
        Err(error) => {
            println!("  error: {error}");
            ok = false;
        }
    }
    match org {
        Ok(name) if name == zone => {}
        Ok(name) => {
            println!("org TimeZone: {name}");
            ok = false;
        }
        Err(error) => {
            println!("  error: {error}");
            ok = false;
        }
    }
    if std::env::var_os("TZ").is_none() {
        #[cfg(unix)]
        if let Ok(target) = std::fs::read_link("/etc/localtime")
            && let Some(path) = target.to_str()
            && path.contains("zoneinfo/")
        {
            let expected = path.split("zoneinfo/").nth(1).unwrap_or_default();
            if expected != zone {
                println!("computer zone: {expected}");
                ok = false;
            }
        }
    }
    checks.record("both pools use the computer's time zone", ok);
}

fn check_current_users(db: &Database, prefix: &str, checks: &mut Checks) {
    let (core, org) = db.block_on(async {
        let core: Result<String, sqlx::Error> = sqlx::query_scalar("SELECT current_user")
            .fetch_one(db.core())
            .await;
        let org: Result<String, sqlx::Error> = sqlx::query_scalar("SELECT current_user")
            .fetch_one(db.org())
            .await;
        (core, org)
    });

    match core {
        Ok(user) => {
            println!("core current_user: {user}");
            checks.record(
                &format!("{prefix}core pool current_user is blank_core"),
                user == "blank_core",
            );
        }
        Err(error) => {
            println!("  error: {error}");
            checks.record(
                &format!("{prefix}core pool current_user is blank_core"),
                false,
            );
        }
    }

    match org {
        Ok(user) => {
            println!("org current_user: {user}");
            checks.record(
                &format!("{prefix}org pool current_user is admin"),
                user == "admin",
            );
        }
        Err(error) => {
            println!("  error: {error}");
            checks.record(&format!("{prefix}org pool current_user is admin"), false);
        }
    }
}

fn is_permission_denied(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database) => database.code().as_deref() == Some("42501"),
        _ => false,
    }
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_boot_{}_{}", std::process::id(), nanos))
}
