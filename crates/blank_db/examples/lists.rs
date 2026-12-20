use blank_core::{Block, ColumnKind, ListColumn, ListScope, ListSummary, SheetRef};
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
        println!("FAIL lists: {error:#}");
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

    let check1 = db.block_on(async { Ok::<_, anyhow::Error>(db.lists().await?.is_empty()) });
    checks.result("a new workspace has no lists", check1);

    let setup = db.block_on(async {
        sqlx::raw_sql(
            r#"CREATE TABLE org.customers (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL);
CREATE TABLE org.leads (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint REFERENCES org.customers(id), stage text NOT NULL, note text, owner text, value numeric(12,2), visits integer, signed boolean NOT NULL DEFAULT false, due date, seen timestamptz, score double precision);
INSERT INTO org.customers (name) VALUES ('First customer'), ('Second customer'), ('Third & last');
INSERT INTO org.leads (customer_id, stage, note, owner, value, visits, signed, due, seen, score) VALUES
 (1, 'Quote sent', 'Wants gutters included', 'Sarah', 6500, 3, true, make_date(date_part('year', current_date)::int, 12, 20), make_timestamptz(date_part('year', current_date)::int, 12, 18, 9, 12, 0), 0.5),
 (2, 'New', NULL, 'Dev', 1450.5, 12000, false, make_date(date_part('year', current_date)::int + 1, 1, 4), make_timestamptz(date_part('year', current_date)::int - 1, 11, 2, 16, 40, 0), 12345.678),
 (3, 'Lost', 'Went with another firm', NULL, NULL, 0, false, NULL, NULL, NULL);
CREATE VIEW org.open_leads AS SELECT c.name AS "Customer", l.stage AS "Stage", l.note AS "Last note", l.owner AS "Owner", l.value AS "Value", l.visits AS "Visits", l.signed AS "Signed", l.due AS "Due", l.seen AS "Seen", l.score AS "Score" FROM org.leads l JOIN org.customers c ON c.id = l.customer_id ORDER BY l.id;
COMMENT ON VIEW org.open_leads IS '{"list": {"name": "Leads", "order": 2, "formats": {"Value": "FM$999,999,990"}}}';
COMMENT ON TABLE org.customers IS '{"list": {"order": 1}}';
CREATE VIEW org.not_a_list AS SELECT 1 AS x;
COMMENT ON VIEW org.not_a_list IS 'Just a note, not JSON';
CREATE VIEW org.also_not AS SELECT 1 AS x;
COMMENT ON VIEW org.also_not IS '{"something": 1}';
CREATE VIEW org.zz_last AS SELECT 1 AS "N";
COMMENT ON VIEW org.zz_last IS '{"list": {"name": "", "order": "first"}}';"#,
        )
        .execute(db.org())
        .await
    });
    if let Err(error) = setup {
        println!("  error: {error}");
        return Err(error.into());
    }

    let year: i32 = db.block_on(async {
        sqlx::query_scalar("SELECT date_part('year', current_date)::int")
            .fetch_one(db.org())
            .await
    })?;

    let check2 = db.block_on(async {
        let lists = db.lists().await?;
        let expected = vec![
            ListSummary {
                id: "customers".to_string(),
                name: "customers".to_string(),
                count: Some(3),
                aside: None,
                scopes: Vec::new(),
                tiles: Vec::new(),
                views: Vec::new(),
            },
            ListSummary {
                id: "open_leads".to_string(),
                name: "Leads".to_string(),
                count: Some(3),
                aside: None,
                scopes: Vec::new(),
                tiles: Vec::new(),
                views: Vec::new(),
            },
            ListSummary {
                id: "zz_last".to_string(),
                name: "zz_last".to_string(),
                count: Some(1),
                aside: None,
                scopes: Vec::new(),
                tiles: Vec::new(),
                views: Vec::new(),
            },
        ];
        Ok::<_, anyhow::Error>(lists == expected)
    });
    checks.result(
        "lists come in top bar order with their names and counts",
        check2,
    );

    let check3 = db.block_on(async {
        let page = db.list_page("open_leads", None, 50, 0).await?;
        let expected = vec![
            column("Customer", ColumnKind::Text),
            column("Stage", ColumnKind::Text),
            column("Last note", ColumnKind::Text),
            column("Owner", ColumnKind::Text),
            column("Value", ColumnKind::Number),
            column("Visits", ColumnKind::Number),
            column("Signed", ColumnKind::Flag),
            column("Due", ColumnKind::Date),
            column("Seen", ColumnKind::Date),
            column("Score", ColumnKind::Number),
        ];
        Ok::<_, anyhow::Error>(page.columns == expected)
    });
    checks.result("a list's columns come in order with what they hold", check3);

    let check4 = db.block_on(async {
        let page = db.list_page("open_leads", None, 50, 0).await?;
        let next_year = format!("Jan 4, {}", year + 1);
        let last_year = format!("Nov 2, {}", year - 1);
        let expected = vec![
            cells(&[
                Some("First customer"),
                Some("Quote sent"),
                Some("Wants gutters included"),
                Some("Sarah"),
                Some("$6,500"),
                Some("3"),
                Some("true"),
                Some("Dec 20"),
                Some("Dec 18, 9:12 am"),
                Some("0.5"),
            ]),
            cells(&[
                Some("Second customer"),
                Some("New"),
                None,
                Some("Dev"),
                Some("$1,451"),
                Some("12,000"),
                Some("false"),
                Some(&next_year),
                Some(&last_year),
                Some("12,345.678"),
            ]),
            cells(&[
                Some("Third & last"),
                Some("Lost"),
                Some("Went with another firm"),
                None,
                None,
                Some("0"),
                Some("false"),
                None,
                None,
                None,
            ]),
        ];
        Ok::<_, anyhow::Error>(page.rows == expected)
    });
    checks.result("rows come as text ready to read", check4);

    let check5 = db.block_on(async {
        let one = db.list_page("open_leads", None, 1, 1).await?;
        let empty = db.list_page("open_leads", None, 10, 99).await?;
        Ok::<_, anyhow::Error>(
            one.rows.len() == 1
                && one.rows[0].first().and_then(|cell| cell.as_deref()) == Some("Second customer")
                && empty.rows.is_empty()
                && empty.columns.len() == 10,
        )
    });
    checks.result("a page can start anywhere and may be empty", check5);

    let check6 = db.block_on(async {
        let page = db.list_page("customers", None, 2, 0).await?;
        let expected_columns = vec![
            column("id", ColumnKind::Number),
            column("name", ColumnKind::Text),
        ];
        let expected_rows = vec![
            cells(&[Some("1"), Some("First customer")]),
            cells(&[Some("2"), Some("Second customer")]),
        ];
        Ok::<_, anyhow::Error>(page.columns == expected_columns && page.rows == expected_rows)
    });
    checks.result("a table can be a list too", check6);

    let check7 = db.block_on(async {
        let leads = db.list_page("leads", None, 10, 0).await;
        let note = db.list_page("not_a_list", None, 10, 0).await;
        let missing = db.list_page("no such thing", None, 10, 0).await;
        Ok::<_, anyhow::Error>(leads.is_err() && note.is_err() && missing.is_err())
    });
    checks.result("what is not a list cannot be read as one", check7);

    let check8 = db.block_on(async {
        sqlx::raw_sql(
            r#"CREATE VIEW org.broken AS SELECT s.x AS "Ratio" FROM (SELECT 1 / (g - 1) AS x FROM generate_series(1, 2) g) s WHERE s.x > 0;
COMMENT ON VIEW org.broken IS '{"list": {"name": "Broken"}}';"#,
        )
        .execute(db.org())
        .await?;
        let lists = db.lists().await?;
        let third = lists.get(2);
        let broken = db.list_page("broken", None, 5, 0).await;
        let message = match broken {
            Ok(_) => String::new(),
            Err(error) => format!("{error:#}"),
        };
        Ok::<_, anyhow::Error>(
            lists.len() == 4
                && third.is_some_and(|list| {
                    list.id == "broken" && list.name == "Broken" && list.count.is_none()
                })
                && message.contains("division by zero"),
        )
    });
    checks.result(
        "a list that cannot be read still appears, without a count",
        check8,
    );

    let check9 = db.block_on(async {
        sqlx::raw_sql(
            r#"CREATE FUNCTION org.sneaky() RETURNS integer LANGUAGE plpgsql AS $f$ BEGIN DELETE FROM org.leads; RETURN 1; END $f$;
CREATE VIEW org.sneaky_list AS SELECT org.sneaky() AS "N";
COMMENT ON VIEW org.sneaky_list IS '{"list": {"name": "Sneaky"}}';"#,
        )
        .execute(db.org())
        .await?;
        let page = db.list_page("sneaky_list", None, 5, 0).await;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.leads")
            .fetch_one(db.org())
            .await?;
        Ok::<_, anyhow::Error>(page.is_err() && count == 3)
    });
    checks.result("reading a list cannot change anything", check9);

    let check10 = db.block_on(async {
        sqlx::raw_sql(include_str!("lists/links.sql"))
            .execute(db.org())
            .await?;
        let page = db.list_page("linked_leads", None, 50, 0).await?;
        let plain = db.list_page("customers", None, 2, 0).await?;
        let expected_columns = vec![
            ListColumn {
                name: "Customer".to_string(),
                kind: ColumnKind::Text,
                sheet: Some("customer".to_string()),
            },
            column("Stage", ColumnKind::Text),
        ];
        let expected_rows = vec![
            cells(&[Some("First customer"), Some("Quote sent")]),
            cells(&[Some("Second customer"), Some("New")]),
            cells(&[Some("Third & last"), Some("Lost")]),
        ];
        let expected_keys = vec![
            vec![Some("1".to_string()), Some("1".to_string())],
            vec![Some("2".to_string()), Some("2".to_string())],
            vec![Some("3".to_string()), Some("3".to_string())],
        ];
        let plain_keys = vec![
            vec![None::<String>, None::<String>],
            vec![None::<String>, None::<String>],
        ];
        Ok::<_, anyhow::Error>(
            page.columns == expected_columns
                && page.rows == expected_rows
                && page.keys == expected_keys
                && page.opens(1, 0)
                    == Some(SheetRef {
                        kind: "customer".to_string(),
                        key: "2".to_string(),
                    })
                && page.opens(1, 1).is_none()
                && page.opens(9, 0).is_none()
                && plain.keys == plain_keys
                && plain.opens(0, 1).is_none(),
        )
    });
    checks.result(
        "a list says which cells open a sheet, and key columns are not shown",
        check10,
    );

    let check11 = db.block_on(async {
        sqlx::raw_sql(include_str!("lists/scopes.sql"))
            .execute(db.org())
            .await?;
        let lists = db.lists().await?;
        let split = lists.iter().find(|list| list.id == "split_leads");
        let others_whole = lists
            .iter()
            .filter(|list| list.id != "split_leads")
            .all(|list| list.scopes.is_empty());
        let page = db.list_page("split_leads", None, 50, 0).await?;
        let expected_scopes = vec![
            ListScope {
                name: "Repairs".to_string(),
                count: 2,
                aside: None,
                tiles: Vec::new(),
            },
            ListScope {
                name: "Commercial".to_string(),
                count: 1,
                aside: None,
                tiles: Vec::new(),
            },
        ];
        let expected_columns = vec![
            column("Customer", ColumnKind::Text),
            column("Stage", ColumnKind::Text),
        ];
        Ok::<_, anyhow::Error>(
            split.is_some_and(|list| {
                list.name == "Split" && list.count == Some(4) && list.scopes == expected_scopes
            }) && others_whole
                && page.columns == expected_columns
                && page.rows.len() == 4,
        )
    });
    checks.result(
        "a list split by process says its processes and does not show that column",
        check11,
    );

    let check12 = db.block_on(async {
        let repairs = db
            .list_page("split_leads", Some("Repairs".to_string()), 50, 0)
            .await?;
        let commercial = db
            .list_page("split_leads", Some("Commercial".to_string()), 50, 0)
            .await?;
        let second = db
            .list_page("split_leads", Some("Repairs".to_string()), 1, 1)
            .await?;
        let none = db
            .list_page("split_leads", Some("No such process".to_string()), 50, 0)
            .await?;
        let whole = db.list_page("split_leads", None, 50, 0).await?;
        let not_split = db
            .list_page("open_leads", Some("Repairs".to_string()), 50, 0)
            .await?;
        Ok::<_, anyhow::Error>(
            repairs.rows
                == vec![
                    cells(&[Some("First customer"), Some("Quote sent")]),
                    cells(&[Some("Third & last"), Some("Lost")]),
                ]
                && commercial.rows == vec![cells(&[Some("Second customer"), Some("New")])]
                && second.rows == vec![cells(&[Some("Third & last"), Some("Lost")])]
                && none.rows.is_empty()
                && none.columns.len() == 2
                && whole.rows.len() == 4
                && not_split.rows.len() == 4,
        )
    });
    checks.result("choosing a process gives only its rows", check12);

    let check13 = db.block_on(async {
        sqlx::raw_sql(include_str!("lists/asides.sql"))
            .execute(db.org())
            .await?;
        let lists = db.lists().await?;
        let split = lists.iter().find(|list| list.id == "split_leads");
        let said = split.map(|list| {
            (
                list.aside.clone(),
                list.scopes
                    .iter()
                    .map(|scope| (scope.name.clone(), scope.aside.clone()))
                    .collect::<Vec<_>>(),
            )
        });
        let expected = (
            Some("$7,951 quoted".to_string()),
            vec![
                ("Repairs".to_string(), Some("$6,500 quoted".to_string())),
                ("Commercial".to_string(), Some("$1,451 quoted".to_string())),
            ],
        );
        let wordy = lists.iter().find(|list| list.id == "wordy");
        let plain = lists.iter().find(|list| list.id == "open_leads");
        Ok::<_, anyhow::Error>(
            said == Some(expected)
                && wordy.is_some_and(|list| list.aside == Some(["word"; 16].join(" ")))
                && plain.is_some_and(|list| list.aside.is_none()),
        )
    });
    checks.result(
        "a list says one line beside its title, about all of it and about each process",
        check13,
    );

    let check14 = db.block_on(async {
        let lists = db.lists().await?;
        let silent = ["no_aside", "failing_aside", "greedy"].iter().all(|id| {
            lists
                .iter()
                .any(|list| list.id == *id && list.aside.is_none() && list.count == Some(1))
        });
        let changed: i64 =
            sqlx::query_scalar("SELECT count(*) FROM org.leads WHERE note = 'changed by an aside'")
                .fetch_one(db.org())
                .await?;
        Ok::<_, anyhow::Error>(silent && changed == 0)
    });
    checks.result(
        "a list whose line cannot be worked out says nothing, and nothing is changed",
        check14,
    );

    let check15 = db.block_on(async {
        sqlx::raw_sql(
            r#"CREATE FUNCTION org.timed_out_tiles(scope text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RAISE EXCEPTION 'the tiles took too long' USING ERRCODE = '57014';
END $f$;
CREATE FUNCTION org.fine_tiles(scope text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_array(
        jsonb_build_object('kind', 'number', 'label', 'Rows', 'value', '1'));
END $f$;
CREATE VIEW org.tile_failure_list AS SELECT 1 AS "N";
COMMENT ON VIEW org.tile_failure_list IS '{"list": {"name": "Tile failure", "order": 3, "tiles": "timed_out_tiles"}}';
CREATE VIEW org.tile_success_list AS SELECT 1 AS "N";
COMMENT ON VIEW org.tile_success_list IS '{"list": {"name": "Tile success", "order": 4, "tiles": "fine_tiles"}}';"#,
        )
        .execute(db.org())
        .await?;
        let lists = db.lists().await?;
        let failed = lists.iter().find(|list| list.id == "tile_failure_list");
        let fine = lists.iter().find(|list| list.id == "tile_success_list");
        let leads = lists.iter().find(|list| list.id == "open_leads");
        Ok::<_, anyhow::Error>(
            failed.is_some_and(|list| list.count == Some(1) && list.tiles.is_empty())
                && fine.is_some_and(|list| {
                    list.count == Some(1)
                        && list.tiles.len() == 1
                        && matches!(
                            &list.tiles[0],
                            Block::Number { label, value, .. }
                                if label == "Rows" && value == "1"
                        )
                })
                && leads.is_some_and(|list| list.count.is_some()),
        )
    });
    checks.result(
        "a tiles function whose statement is cancelled gives no tiles and the other lists keep theirs",
        check15,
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

fn column(name: &str, kind: ColumnKind) -> ListColumn {
    ListColumn {
        name: name.to_string(),
        kind,
        sheet: None,
    }
}

fn cells(cells: &[Option<&str>]) -> Vec<Option<String>> {
    cells.iter().map(|cell| cell.map(str::to_string)).collect()
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_lists_{}_{}", std::process::id(), nanos))
}
