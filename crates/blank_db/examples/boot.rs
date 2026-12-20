use blank_db::{Database, DbConfig};
use std::path::PathBuf;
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
        install_dir,
        state_dir,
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
