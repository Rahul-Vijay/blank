use blank_db::{Database, DbConfig, MOST_READ_ROWS, ReadOutcome, ReadRows};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// What the map says of a workspace with nothing in it.
const EMPTY: &str = include_str!("map/empty.txt");
/// What the map says once `map/setup.sql` has run.
const EXPECTED: &str = include_str!("map/expected.txt");
/// What is told of the list `job_list` when it is asked for by name.
const JOB_LIST: &str = include_str!("map/job_list.txt");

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
        println!("FAIL map: {error:#}");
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

/// The rows a read gave, or nothing when it was refused.
async fn rows(db: &Database, sql: &str, limit: u32) -> anyhow::Result<Option<ReadRows>> {
    Ok(match db.read_rows(sql, limit, None).await? {
        ReadOutcome::Rows(rows) => Some(rows),
        ReadOutcome::Refused(_) => None,
    })
}

/// Why a read was refused, or nothing when it gave rows.
async fn refusal(db: &Database, sql: &str) -> anyhow::Result<Option<String>> {
    Ok(match db.read_rows(sql, 10, None).await? {
        ReadOutcome::Rows(_) => None,
        ReadOutcome::Refused(why) => Some(why),
    })
}

/// How many jobs the workspace holds.
async fn jobs(db: &Database) -> anyhow::Result<i64> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.jobs")
        .fetch_one(db.org())
        .await?;
    Ok(count)
}

fn run(install_dir: PathBuf, state_dir: PathBuf, checks: &mut Checks) -> anyhow::Result<()> {
    let db = Database::start(DbConfig {
        install_dir,
        state_dir,
        person: None,
    })?;

    let check = db.block_on(async {
        Ok::<_, anyhow::Error>(db.workspace_map().await?.trim_end() == EMPTY.trim_end())
    });
    checks.result("a new workspace's map says there is nothing", check);

    let check =
        db.block_on(async { Ok::<_, anyhow::Error>(db.workspace_item("jobs").await?.is_none()) });
    checks.result("nothing has a name in a new workspace", check);

    db.block_on(async {
        sqlx::raw_sql(include_str!("map/setup.sql"))
            .execute(db.org())
            .await
    })?;

    let check = db.block_on(async {
        let map = db.workspace_map().await?;
        let same = map.trim_end() == EXPECTED.trim_end();
        if !same {
            println!("{map}");
        }
        Ok::<_, anyhow::Error>(same)
    });
    checks.result("the map says what the workspace has", check);

    let check = db.block_on(async {
        let item = db.workspace_item("job_list").await?;
        Ok::<_, anyhow::Error>(item.as_deref().map(str::trim_end) == Some(JOB_LIST.trim_end()))
    });
    checks.result("a view is told as the statements that make it", check);

    let check = db.block_on(async {
        let item = db.workspace_item("on_job_won").await?;
        Ok::<_, anyhow::Error>(item.is_some_and(|item| {
            item.starts_with("CREATE OR REPLACE FUNCTION org.on_job_won(fact jsonb)")
                && item.ends_with(
                    "COMMENT ON FUNCTION org.on_job_won(jsonb) IS 'Reads title: the job that was won.';",
                )
        }))
    });
    checks.result("a function is told with its body and its comment", check);

    let check = db.block_on(async {
        let missing = db.workspace_item("nothing_here").await?;
        let empty = db.workspace_item("").await?;
        let odd = db.workspace_item("jobs; DROP TABLE org.jobs").await?;
        Ok::<_, anyhow::Error>(
            missing.is_none() && empty.is_none() && odd.is_none() && jobs(&db).await? == 3,
        )
    });
    checks.result("a name the workspace does not have gives nothing", check);

    let check = db.block_on(async {
        let read = rows(&db, "SELECT title, id FROM org.jobs ORDER BY id DESC", 10).await?;
        Ok::<_, anyhow::Error>(
            read == Some(ReadRows {
                rows: vec![
                    r#"{"title":"Fence","id":3}"#.to_string(),
                    r#"{"title":"Gutter clean","id":2}"#.to_string(),
                    r#"{"title":"Roof repair","id":1}"#.to_string(),
                ],
                more: false,
                cut: false,
            }),
        )
    });
    checks.result(
        "a read gives rows in the order asked, and their columns too",
        check,
    );

    let check = db.block_on(async {
        let sql = "SELECT id FROM org.jobs ORDER BY id";
        let two = rows(&db, sql, 2).await?;
        let none_asked = rows(&db, sql, 0).await?;
        let all = rows(&db, sql, MOST_READ_ROWS + 1).await?;
        Ok::<_, anyhow::Error>(
            two.is_some_and(|read| read.more && read.rows == [r#"{"id":1}"#, r#"{"id":2}"#])
                && none_asked.is_some_and(|read| read.more && read.rows == [r#"{"id":1}"#])
                && all.is_some_and(|read| !read.more && read.rows.len() == 3),
        )
    });
    checks.result(
        "a read gives no more rows than asked, and says there are more",
        check,
    );

    let check = db.block_on(async {
        let semicolon = rows(&db, "SELECT count(*) AS n FROM org.jobs;  ", 10).await?;
        let several = rows(&db, "SELECT 1 AS one;;\n; ", 10).await?;
        let comment = rows(&db, "SELECT 1 AS one -- done", 10).await?;
        Ok::<_, anyhow::Error>(
            semicolon.is_some_and(|read| read.rows == [r#"{"n":3}"#])
                && several.is_some_and(|read| read.rows == [r#"{"one":1}"#])
                && comment.is_some_and(|read| read.rows == [r#"{"one":1}"#]),
        )
    });
    checks.result("a read may end with a semicolon or a comment", check);

    let check = db.block_on(async {
        let sql = r#"SELECT "Job", "Price" FROM org.job_list WHERE "Stage" = 'Won'"#;
        let read = rows(&db, sql, 10).await?;
        Ok::<_, anyhow::Error>(
            read.is_some_and(|read| read.rows == [r#"{"Job":"Roof repair","Price":1200.00}"#]),
        )
    });
    checks.result("a list is read by the names people see", check);

    let check = db.block_on(async {
        let attempts = [
            "WITH gone AS (DELETE FROM org.jobs RETURNING *) SELECT * FROM gone",
            "SELECT blank.run('DELETE FROM org.jobs')",
            "SELECT nextval('org.jobs_id_seq')",
            "SELECT set_config('transaction_read_only', 'off', true)",
        ];
        let mut refused = true;
        for sql in attempts {
            refused &= refusal(&db, sql).await?.is_some();
        }
        Ok::<_, anyhow::Error>(refused && jobs(&db).await? == 3)
    });
    checks.result("a read cannot change anything", check);

    let check = db.block_on(async {
        let turns = refusal(&db, "SELECT * FROM blank_core.turns").await?;
        let proposals = refusal(&db, "SELECT card FROM blank_core.proposals").await?;
        let denied = |why: Option<String>| why.is_some_and(|why| why.contains("permission denied"));
        Ok::<_, anyhow::Error>(denied(turns) && denied(proposals))
    });
    checks.result("a read cannot reach what Blank keeps for itself", check);

    let check = db.block_on(async {
        // The last two close the brackets a read is put in, so that what follows would be
        // commands of their own, and open them again so that the whole is still well formed.
        let attempts = [
            "SELECT 1; DELETE FROM org.jobs",
            "SELECT 1) AS given LIMIT 1) AS q; DELETE FROM org.jobs; \
             SELECT 1 FROM (SELECT * FROM (SELECT 1",
            "SELECT 1) AS given LIMIT 1) AS q; COMMIT; DELETE FROM org.jobs; \
             SELECT 1 FROM (SELECT * FROM (SELECT 1",
        ];
        let mut refused = true;
        for sql in attempts {
            refused &= refusal(&db, sql).await?.is_some();
        }
        Ok::<_, anyhow::Error>(refused && jobs(&db).await? == 3)
    });
    checks.result("a read cannot bring a second statement along", check);

    let check = db.block_on(async {
        let wrong = refusal(&db, "SELEC 1").await?;
        let nothing = refusal(&db, "  ").await?;
        Ok::<_, anyhow::Error>(
            wrong.is_some_and(|why| why.contains("syntax error")) && nothing.is_some(),
        )
    });
    checks.result("a query that is wrong says why", check);

    let check = db.block_on(async {
        let read = rows(&db, "SELECT repeat('x', 30000) AS long", 10).await?;
        Ok::<_, anyhow::Error>(read.is_some_and(|read| {
            read.cut && read.rows.len() == 1 && read.rows[0].chars().count() == 20_000
        }))
    });
    checks.result("a row that is too long is cut", check);

    let check = db.block_on(async {
        let changes = r#"[
            {"op": "insert", "table": "customers", "as": "new", "row": {"name": "Third customer"}},
            {"op": "insert", "table": "jobs", "row": {"customer_id": {"$ref": "new.id"}, "title": "Deck"}},
            {"op": "update", "table": "jobs", "key": {"id": 1}, "set": {"price": 1500}},
            {"op": "delete", "table": "jobs", "key": {"id": 3}}
        ]"#;
        let why = db.try_rows(changes).await?;
        let sql = "SELECT (SELECT count(*) FROM org.customers) AS customers, \
                   (SELECT count(*) FROM org.jobs) AS jobs, \
                   (SELECT price FROM org.jobs WHERE id = 1) AS price";
        let kept = rows(&db, sql, 1).await?;
        Ok::<_, anyhow::Error>(
            why.is_none()
                && kept.is_some_and(|read| {
                    read.rows == [r#"{"customers":2,"jobs":3,"price":1200.00}"#]
                }),
        )
    });
    checks.result(
        "row changes that work can be tried, and none is kept",
        check,
    );

    let check = db.block_on(async {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO org.customers (name) VALUES ('Real customer') RETURNING id",
        )
        .fetch_one(db.org())
        .await?;
        Ok::<_, anyhow::Error>(id == 3)
    });
    checks.result("trying row changes leaves no gap in the numbers", check);

    let check = db.block_on(async {
        let ghost = db
            .try_rows(r#"[{"op": "insert", "table": "jobs", "row": {"customer_id": 999, "title": "Ghost"}}]"#)
            .await?;
        let no_table = db
            .try_rows(r#"[{"op": "insert", "table": "nothing", "row": {}}]"#)
            .await?;
        let not_json = db.try_rows("not json").await?;
        Ok::<_, anyhow::Error>(
            ghost.is_some_and(|why| {
                why.contains("foreign key") && why.contains("Detail: Key (customer_id)=(999)")
            }) && no_table.is_some_and(|why| why.contains("there is no table"))
                && not_json.is_some()
                && jobs(&db).await? == 3,
        )
    });
    checks.result("row changes that do not work say why", check);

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
    std::env::temp_dir().join(format!("blank_db_map_{}_{}", std::process::id(), nanos))
}
