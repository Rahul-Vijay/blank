use blank_core::{Sheet, SheetField, SheetGroup, SheetRef, SheetRow};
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
        println!("FAIL sheets: {error:#}");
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
    })?;

    let check1 =
        db.block_on(async { Ok::<_, anyhow::Error>(db.sheet("customer", "1").await?.is_none()) });
    checks.result("a new workspace has no sheets", check1);

    db.block_on(async {
        sqlx::raw_sql(include_str!("sheets/setup.sql"))
            .execute(db.org())
            .await
    })?;

    let check2 = db.block_on(async {
        let expected = Sheet {
            title: "First customer".to_string(),
            sub: "Customer".to_string(),
            fields: vec![
                SheetField {
                    label: "Jobs".to_string(),
                    value: "2".to_string(),
                    opens: None,
                },
                SheetField {
                    label: "Latest job".to_string(),
                    value: "Gutter clean".to_string(),
                    opens: Some(SheetRef {
                        kind: "job".to_string(),
                        key: "2".to_string(),
                    }),
                },
                SheetField {
                    label: "Account".to_string(),
                    value: "A-17".to_string(),
                    opens: None,
                },
            ],
            groups: vec![SheetGroup {
                name: "Jobs".to_string(),
                rows: vec![
                    SheetRow {
                        name: "Roof repair".to_string(),
                        detail: "Done".to_string(),
                        amount: "$1200".to_string(),
                        opens: Some(SheetRef {
                            kind: "job".to_string(),
                            key: "1".to_string(),
                        }),
                    },
                    SheetRow {
                        name: "Gutter clean".to_string(),
                        detail: "Done".to_string(),
                        amount: "$300".to_string(),
                        opens: Some(SheetRef {
                            kind: "job".to_string(),
                            key: "2".to_string(),
                        }),
                    },
                ],
            }],
        };
        Ok::<_, anyhow::Error>(db.sheet("customer", "1").await? == Some(expected))
    });
    checks.result("the workspace's own function builds a sheet", check2);

    let check3 = db.block_on(async {
        let sheet = db.sheet("customer", "1").await?;
        Ok::<_, anyhow::Error>(sheet.is_some_and(|sheet| {
            sheet.fields[2].opens.is_none()
                && sheet.fields[1].opens
                    == Some(SheetRef {
                        kind: "job".to_string(),
                        key: "2".to_string(),
                    })
        }))
    });
    checks.result(
        "a link to a sheet the workspace does not have is dropped",
        check3,
    );

    let check4 = db.block_on(async {
        let missing = db.sheet("customer", "999").await?;
        let not_a_key = db.sheet("customer", "abc").await?;
        let no_job = db.sheet("job", "99").await?;
        Ok::<_, anyhow::Error>(missing.is_none() && not_a_key.is_none() && no_job.is_none())
    });
    checks.result("a thing that does not exist has no sheet", check4);

    let check5 = db.block_on(async {
        let account = db.sheet("account", "17").await?;
        let bad = db.sheet("Bad Kind", "1").await?;
        let empty = db.sheet("", "1").await?;
        Ok::<_, anyhow::Error>(account.is_none() && bad.is_none() && empty.is_none())
    });
    checks.result("a kind the workspace has no sheet for has none", check5);

    let check6 = db.block_on(async {
        let expected = Sheet {
            title: "Gutter clean".to_string(),
            sub: "Job".to_string(),
            fields: vec![SheetField {
                label: "Customer".to_string(),
                value: "First customer".to_string(),
                opens: Some(SheetRef {
                    kind: "customer".to_string(),
                    key: "1".to_string(),
                }),
            }],
            groups: Vec::new(),
        };
        Ok::<_, anyhow::Error>(db.sheet("job", "2").await? == Some(expected))
    });
    checks.result("a sheet can link to another", check6);

    let check7 = db.block_on(async {
        sqlx::raw_sql(include_str!("sheets/sneaky.sql"))
            .execute(db.org())
            .await?;
        let sneaky = db.sheet("sneaky", "1").await;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.jobs")
            .fetch_one(db.org())
            .await?;
        Ok::<_, anyhow::Error>(sneaky.is_err() && count == 2)
    });
    checks.result("a sheet cannot change anything", check7);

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
    std::env::temp_dir().join(format!("blank_db_sheets_{}_{}", std::process::id(), nanos))
}
