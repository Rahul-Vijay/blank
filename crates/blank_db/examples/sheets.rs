use blank_core::{Memory, QuotePiece, Sheet, SheetField, SheetGroup, SheetRef, SheetRow};
use blank_db::{Database, DbConfig, FactOutcome, NewFact, NewProposal};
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
        person: None,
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
            row: None,
            fields: vec![
                SheetField {
                    label: "Jobs".to_string(),
                    value: "2".to_string(),
                    opens: None,
                    edit: None,
                },
                SheetField {
                    label: "Latest job".to_string(),
                    value: "Gutter clean".to_string(),
                    opens: Some(SheetRef {
                        kind: "job".to_string(),
                        key: "2".to_string(),
                    }),
                    edit: None,
                },
                SheetField {
                    label: "Account".to_string(),
                    value: "A-17".to_string(),
                    opens: None,
                    edit: None,
                },
            ],
            groups: vec![SheetGroup {
                name: "Jobs".to_string(),
                add: None,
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
            blocks: Vec::new(),
            actions: Vec::new(),
            memory: Vec::new(),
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
            row: None,
            fields: vec![SheetField {
                label: "Customer".to_string(),
                value: "First customer".to_string(),
                opens: Some(SheetRef {
                    kind: "customer".to_string(),
                    key: "1".to_string(),
                }),
                edit: None,
            }],
            groups: Vec::new(),
            blocks: Vec::new(),
            actions: Vec::new(),
            memory: Vec::new(),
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

    let check8 = db.block_on(async {
        sqlx::raw_sql(include_str!("sheets/visit.sql"))
            .execute(db.org())
            .await?;
        let fact = db
            .record_fact(
                "ai",
                NewFact {
                    kind: "visit".to_string(),
                    data: r#"{"customer": "1"}"#.to_string(),
                    source: "Call note".to_string(),
                    quote: r#"[{"text": "Came by at ", "marked": false}, {"text": "noon", "marked": true}]"#.to_string(),
                },
            )
            .await?;
        match db.handle_fact(fact.id, "ai").await? {
            FactOutcome::Prepared(ids) if ids.len() == 2 => {}
            other => anyhow::bail!("expected two proposals from the visit, got {other:?}"),
        }
        let cards = [
            (
                r#"{"about": {"sheet": "customer", "key": "1"}, "name": "Typed", "source": "Note you typed", "quote": [{"text": "Prefers mornings."}]}"#,
                false,
            ),
            (
                r#"{"about": {"sheet": "customer", "key": "2"}, "name": "Other", "source": "Call note", "quote": [{"text": "Someone else."}]}"#,
                false,
            ),
            (
                r#"{"about": {"sheet": "customer", "key": "1"}, "name": "No words"}"#,
                true,
            ),
        ];
        for (card, held) in cards {
            db.add_proposal(
                "ai",
                NewProposal {
                    card: card.to_string(),
                    changes: "[]".to_string(),
                    held,
                },
            )
            .await?;
        }
        let day: String = sqlx::query_scalar("SELECT to_char(current_date, 'Mon FMDD')")
            .fetch_one(db.core())
            .await?;
        let quote = |text: &str, marked: bool| QuotePiece {
            text: text.to_string(),
            marked,
        };
        let first = db.sheet("customer", "1").await?;
        let second = db.sheet("customer", "2").await?;
        let job = db.sheet("job", "1").await?;
        Ok::<_, anyhow::Error>(
            first.is_some_and(|sheet| {
                sheet.memory
                    == vec![
                        Memory {
                            day: day.clone(),
                            source: "Note you typed".to_string(),
                            quote: vec![quote("Prefers mornings.", false)],
                        },
                        Memory {
                            day: day.clone(),
                            source: "Call note".to_string(),
                            quote: vec![quote("Came by at ", false), quote("noon", true)],
                        },
                    ]
            })
                && second.is_some_and(|sheet| {
                    sheet.memory
                        == vec![Memory {
                            day: day.clone(),
                            source: "Call note".to_string(),
                            quote: vec![quote("Someone else.", false)],
                        }]
                })
                && job.is_some_and(|sheet| sheet.memory.is_empty()),
        )
    });
    checks.result(
        "what was captured about a thing is its memory, newest first and once per fact",
        check8,
    );

    let check9 = db.block_on(async {
        db.add_proposal(
            "ai",
            NewProposal {
                card: r#"{"about": {"sheet": "ghost", "key": "1"}, "name": "Ghost"}"#.to_string(),
                changes: "[]".to_string(),
                held: false,
            },
        )
        .await?;
        let today = db.today().await?;
        let about = |name: &str| {
            today
                .iter()
                .find(|item| item.name == name)
                .map(|item| item.about.clone())
        };
        Ok::<_, anyhow::Error>(
            about("Typed")
                == Some(Some(SheetRef {
                    kind: "customer".to_string(),
                    key: "1".to_string(),
                }))
                && about("Other")
                    == Some(Some(SheetRef {
                        kind: "customer".to_string(),
                        key: "2".to_string(),
                    }))
                && about("Ghost") == Some(None),
        )
    });
    checks.result(
        "a row on Today says what it is about, when that can be opened",
        check9,
    );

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
