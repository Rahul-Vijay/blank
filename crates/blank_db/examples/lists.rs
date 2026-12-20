use blank_core::{
    Block, ColumnKind, Filter, ListColumn, ListLook, ListScope, ListSummary, Open, SheetRef, SortBy,
};
use blank_db::{Database, DbConfig, FindError, ListFind, MigrationProposal, Outcome};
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
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: None,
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
                label: "Customer".to_string(),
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

    db.block_on(async { sqlx::raw_sql(FIND_SETUP).execute(db.org()).await })?;

    checks.result(
        "a plain read gives exactly what it gave before",
        db.block_on(async {
            let plain = db.list_page("find_list", None, 50, 0).await?;
            let found = db
                .find_list_page(ListFind {
                    list: "find_list".to_string(),
                    scope: None,
                    limit: 50,
                    offset: 0,
                    sort: None,
                    search: None,
                    filters: Vec::new(),
                })
                .await?;
            Ok::<_, anyhow::Error>(plain == found && found.matching.is_none())
        }),
    );

    checks.result(
        "a list sorts by a text column both ways, without regard to capitals, empty values last",
        db.block_on(async {
            let ascending = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Title", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            let descending = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Title", true),
                    None,
                    Vec::new(),
                ))
                .await?;
            let by_owner_up = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Owner", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            let by_owner_down = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Owner", true),
                    None,
                    Vec::new(),
                ))
                .await?;
            let ts = titles(&ascending);
            let td = titles(&descending);
            Ok::<_, anyhow::Error>(
                ts.len() == 15
                    && td.len() == 15
                    && text_is_ordered(&ts, false)
                    && text_is_ordered(&td, true)
                    && ts.first().map(String::as_str) == Some("100% done_now \\ path")
                    && td.last().map(String::as_str) == Some("100% done_now \\ path")
                    && ts.iter().position(|title| title == "site survey")
                        < ts.iter().position(|title| title == "Tie 01")
                    && owner_empty_last(&by_owner_up)
                    && owner_empty_last(&by_owner_down)
                    && by_owner_up.rows.len() == 15
                    && by_owner_down.rows.len() == 15,
            )
        }),
    );

    checks.result(
        "a list sorts by a number column and a day column both ways, empty values last",
        db.block_on(async {
            let amounts_up = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Amount", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            let amounts_down = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Amount", true),
                    None,
                    Vec::new(),
                ))
                .await?;
            let due_up = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Due", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            let due_down = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Due", true),
                    None,
                    Vec::new(),
                ))
                .await?;
            let amount_values = raw_column_numbers(&db, &amounts_up, "amount").await?;
            let amount_values_down = raw_column_numbers(&db, &amounts_down, "amount").await?;
            let due_values = raw_column_strings(&db, &due_up, "due").await?;
            let due_values_down = raw_column_strings(&db, &due_down, "due").await?;
            Ok::<_, anyhow::Error>(
                ordered_numbers(&amount_values, false)
                    && ordered_numbers(&amount_values_down, true)
                    && ordered_strings(&due_values, false)
                    && ordered_strings(&due_values_down, true)
                    && amount_values.last().copied().flatten().is_none()
                    && amount_values_down.last().copied().flatten().is_none()
                    && due_values.last().cloned().flatten().is_none()
                    && due_values_down.last().cloned().flatten().is_none()
                    && titles(&amounts_up).first().map(String::as_str) == Some("site survey")
                    && titles(&amounts_down).first().map(String::as_str)
                        == Some("O'Brien's job; -- done")
                    && titles(&due_up).first().map(String::as_str) == Some("Gutter clean")
                    && titles(&due_down).first().map(String::as_str) == Some("site survey"),
            )
        }),
    );

    checks.result(
        "two pages of a sorted list with many ties hold every row once",
        db.block_on(async {
            let all = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    500,
                    0,
                    sort_by("Amount", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            let all_ids = ids(&all);
            let mut paged = Vec::new();
            let mut offset = 0;
            loop {
                let page = db
                    .find_list_page(find_ask(
                        "find_list",
                        None,
                        2,
                        offset,
                        sort_by("Amount", false),
                        None,
                        Vec::new(),
                    ))
                    .await?;
                if page.rows.is_empty() {
                    break;
                }
                paged.extend(ids(&page));
                offset += 2;
            }
            let mut unique = paged.clone();
            unique.sort_unstable();
            unique.dedup();
            Ok::<_, anyhow::Error>(
                paged.len() == 15 && unique.len() == 15 && paged == all_ids && all_ids.len() == 15,
            )
        }),
    );

    checks.result(
        "a search finds words in any shown column, in two columns, and a day as the list shows it",
        db.block_on(async {
            let roof = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    Some("ROOF"),
                    Vec::new(),
                ))
                .await?;
            let two_words = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    Some("Rahul roof"),
                    Vec::new(),
                ))
                .await?;
            let owner = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    Some("dev"),
                    Vec::new(),
                ))
                .await?;
            let day = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    Some("DEC"),
                    Vec::new(),
                ))
                .await?;
            let long_search = format!("roof{}zzzz", " ".repeat(196));
            let capped = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    Some(&long_search),
                    Vec::new(),
                ))
                .await?;
            Ok::<_, anyhow::Error>(
                titles(&roof) == vec!["Roof repair".to_string()]
                    && roof.matching == Some(1)
                    && titles(&two_words) == vec!["Roof repair".to_string()]
                    && owner.rows.len() == 2
                    && owner.matching == Some(2)
                    && day.rows.len() == 13
                    && day.matching == Some(13)
                    && day.rows.iter().all(|row| {
                        row.get(3)
                            .and_then(|cell| cell.as_deref())
                            .is_some_and(|cell| cell.to_lowercase().contains("dec"))
                    })
                    && titles(&capped) == vec!["Roof repair".to_string()],
            )
        }),
    );

    checks.result(
        "a search with SQL characters in it is harmless and matches only rows that hold them",
        db.block_on(async {
            let before = table_fingerprint(&db).await?;
            let mut ok = true;
            for (needle, expected) in [
                ("%", "100% done_now \\ path"),
                ("_", "100% done_now \\ path"),
                ("\\", "100% done_now \\ path"),
                ("'", "O'Brien's job; -- done"),
                (";", "O'Brien's job; -- done"),
                ("--", "O'Brien's job; -- done"),
            ] {
                let page = db
                    .find_list_page(find_ask(
                        "find_list",
                        None,
                        50,
                        0,
                        None,
                        Some(needle),
                        Vec::new(),
                    ))
                    .await?;
                if titles(&page) != vec![expected.to_string()] || page.matching != Some(1) {
                    ok = false;
                }
            }
            let after = table_fingerprint(&db).await?;
            Ok::<_, anyhow::Error>(ok && before == after)
        }),
    );

    checks.result(
        "filters keep values, the empty value, ranges, two at once and with a scope, with matching right",
        db.block_on(async {
            let two = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Owner", &["Rahul", "Dev"], None, None)],
                ))
                .await?;
            let empty = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Owner", &[""], None, None)],
                ))
                .await?;
            let days = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter(
                        "Due",
                        &[],
                        Some(&format!("{year}-12-01")),
                        Some(&format!("{year}-12-24")),
                    )],
                ))
                .await?;
            let numbers = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Amount", &[], Some("1000"), Some("4200"))],
                ))
                .await?;
            let both = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![
                        filter("Owner", &["Rahul"], None, None),
                        filter("Amount", &[], Some("4000"), None),
                    ],
                ))
                .await?;
            let scoped = db
                .find_list_page(find_ask(
                    "find_list",
                    Some("Sales"),
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Amount", &[], None, Some("1000"))],
                ))
                .await?;
            let sorted_plain = db
                .find_list_page(find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Title", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            Ok::<_, anyhow::Error>(
                two.rows.len() == 14
                    && two.matching == Some(14)
                    && empty.rows.len() == 1
                    && titles(&empty) == vec!["100% done_now \\ path".to_string()]
                    && empty.matching == Some(1)
                    && days.rows.len() == 13
                    && days.matching == Some(13)
                    && numbers.rows.len() == 12
                    && numbers.matching == Some(12)
                    && both.rows.len() == 1
                    && titles(&both) == vec!["Roof repair".to_string()]
                    && both.matching == Some(1)
                    && scoped.rows.len() == 1
                    && titles(&scoped) == vec!["site survey".to_string()]
                    && scoped.matching == Some(1)
                    && sorted_plain.matching.is_none(),
            )
        }),
    );

    checks.result(
        "a column the list does not show or does not have is refused in sort, filter and values",
        db.block_on(async {
            let sentence = Some("This list has no such column.".to_string());
            let sort_missing = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Nope", false),
                    None,
                    Vec::new(),
                ),
            )
            .await?;
            let sort_hidden = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("Stage", false),
                    None,
                    Vec::new(),
                ),
            )
            .await?;
            let sort_key = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    sort_by("item_id", false),
                    None,
                    Vec::new(),
                ),
            )
            .await?;
            let filter_missing = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Nope", &["x"], None, None)],
                ),
            )
            .await?;
            let filter_hidden = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("item_id", &["1"], None, None)],
                ),
            )
            .await?;
            let values_missing = match db
                .column_values("find_list".to_string(), "Nope".to_string(), None, 10)
                .await
            {
                Ok(_) => None,
                Err(error) => error_sentence(&error),
            };
            let values_hidden = match db
                .column_values("find_list".to_string(), "item_id".to_string(), None, 10)
                .await
            {
                Ok(_) => None,
                Err(error) => error_sentence(&error),
            };
            Ok::<_, anyhow::Error>(
                sort_missing == sentence
                    && sort_hidden == sentence
                    && sort_key == sentence
                    && filter_missing == sentence
                    && filter_hidden == sentence
                    && values_missing == sentence
                    && values_hidden == sentence,
            )
        }),
    );

    checks.result(
        "a range on a text column and a from that is no day are refused with their sentences",
        db.block_on(async {
            let not_range = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Title", &[], Some("a"), Some("b"))],
                ),
            )
            .await?;
            let bad_day = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Due", &[], Some("not a day"), None)],
                ),
            )
            .await?;
            let bad_number = refusal(
                &db,
                find_ask(
                    "find_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Amount", &[], Some("lots"), None)],
                ),
            )
            .await?;
            Ok::<_, anyhow::Error>(
                not_range.as_deref()
                    == Some("That column cannot be filtered from one value to another.")
                    && bad_day.as_deref()
                        == Some("That is not a value this column can be filtered by.")
                    && bad_number.as_deref()
                        == Some("That is not a value this column can be filtered by."),
            )
        }),
    );

    checks.result(
        "saved views arrive as declared, and nameless, hidden-column and ninth views are left out",
        db.block_on(async {
            let lists = db.lists().await?;
            let Some(list) = lists.iter().find(|list| list.id == "find_list") else {
                return Ok(false);
            };
            let names: Vec<&str> = list.views.iter().map(|view| view.name.as_str()).collect();
            let mine = list.views.iter().find(|view| view.name == "Mine");
            let big = list.views.iter().find(|view| view.name == "Big");
            Ok::<_, anyhow::Error>(
                names == vec!["Mine", "Big", "V3", "V4", "V5", "V6", "V7", "V8"]
                    && mine.is_some_and(|view| {
                        view.filters
                            == vec![Filter {
                                column: "Owner".to_string(),
                                keep: vec!["Rahul".to_string()],
                                from: None,
                                to: None,
                            }]
                            && view.sort
                                == Some(SortBy {
                                    column: "Due".to_string(),
                                    descending: false,
                                })
                    })
                    && big.is_some_and(|view| {
                        view.filters
                            == vec![Filter {
                                column: "Amount".to_string(),
                                keep: Vec::new(),
                                from: Some("1000".to_string()),
                                to: Some("5000".to_string()),
                            }]
                            && view.sort
                                == Some(SortBy {
                                    column: "Amount".to_string(),
                                    descending: true,
                                })
                    }),
            )
        }),
    );

    checks.result(
        "values come in enum order, alphabet order with empty last, capped, with more, and for a scope column",
        db.block_on(async {
            let priority = db
                .column_values("find_list".to_string(), "Priority".to_string(), None, 10)
                .await?;
            let priority_values: Vec<(String, u64)> = priority
                .values
                .iter()
                .map(|count| (count.value.clone(), count.count))
                .collect();
            let owner = db
                .column_values("find_list".to_string(), "Owner".to_string(), None, 10)
                .await?;
            let owner_values: Vec<(String, u64)> = owner
                .values
                .iter()
                .map(|count| (count.value.clone(), count.count))
                .collect();
            let capped = db
                .column_values("find_list".to_string(), "Owner".to_string(), None, 2)
                .await?;
            let scoped = db
                .column_values(
                    "find_list".to_string(),
                    "Stage".to_string(),
                    Some("Repairs".to_string()),
                    10,
                )
                .await?;
            let scoped_values: Vec<(String, u64)> = scoped
                .values
                .iter()
                .map(|count| (count.value.clone(), count.count))
                .collect();
            let many = db
                .column_values("many_values_list".to_string(), "Label".to_string(), None, 200)
                .await?;
            Ok::<_, anyhow::Error>(
                priority_values
                    == vec![
                        ("Low".to_string(), 1),
                        ("Medium".to_string(), 11),
                        ("High".to_string(), 3),
                    ]
                    && !priority.more
                    && owner_values
                        == vec![
                            ("Dev".to_string(), 2),
                            ("Rahul".to_string(), 12),
                            (String::new(), 1),
                        ]
                    && !owner.more
                    && capped.values.len() == 2
                    && capped.more
                    && scoped_values == vec![("Repairs".to_string(), 3)]
                    && !scoped.more
                    && many.values.len() == 100
                    && many.more
                    && many.values.first().map(|value| value.value.as_str()) == Some("V001")
                    && many.values.last().map(|value| value.value.as_str()) == Some("V100"),
            )
        }),
    );

    db.block_on(async { sqlx::raw_sql(LOOK_SETUP).execute(db.org()).await })?;

    checks.result(
        "a list never arranged reads as before, with its look empty",
        db.block_on(async {
            let page = db.list_page("look_list", None, 50, 0).await?;
            let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
            let labels: Vec<&str> = page.columns.iter().map(|c| c.label.as_str()).collect();
            let fields: Vec<bool> = page
                .edit
                .as_ref()
                .map(|edit| edit.fields.iter().map(Option::is_some).collect())
                .unwrap_or_default();
            Ok::<_, anyhow::Error>(
                names == vec!["Title", "Secret", "Owner", "Amount", "Customer"]
                    && labels == names
                    && page.look.is_empty()
                    && page.rows
                        == vec![
                            cells(&[
                                Some("Roof"),
                                Some("hidden-secret"),
                                Some("Rahul"),
                                Some("100"),
                                Some("First customer"),
                            ]),
                            cells(&[
                                Some("Gutter"),
                                Some("other-secret"),
                                Some("Dev"),
                                Some("200"),
                                Some("Second customer"),
                            ]),
                            cells(&[
                                Some("Survey"),
                                None,
                                Some("Rahul"),
                                Some("300"),
                                Some("Third & last"),
                            ]),
                        ]
                    && page.keys[0] == cells(&[None, None, None, None, Some("1")])
                    && page.opens(0, 4)
                        == Some(SheetRef {
                            kind: "customer".to_string(),
                            key: "1".to_string(),
                        })
                    && fields == vec![true, true, true, true, false],
            )
        }),
    );

    let renamed_look = ListLook {
        order: vec![
            "Customer".to_string(),
            "Owner".to_string(),
            "Title".to_string(),
        ],
        hidden: vec!["Secret".to_string()],
        labels: [("Owner".to_string(), "Assigned to".to_string())]
            .into_iter()
            .collect(),
    };

    checks.result(
        "a rename, a hide and a reorder show in columns, cells, keys and edit fields",
        db.block_on(async {
            let outcome = db
                .arrange("look_list".to_string(), renamed_look.clone())
                .await?;
            let page = db.list_page("look_list", None, 50, 0).await?;
            let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
            let labels: Vec<&str> = page.columns.iter().map(|c| c.label.as_str()).collect();
            let fields: Vec<Option<&str>> = page
                .edit
                .as_ref()
                .map(|edit| {
                    edit.fields
                        .iter()
                        .map(|field| field.as_ref().map(|spec| spec.column.as_str()))
                        .collect()
                })
                .unwrap_or_default();
            Ok::<_, anyhow::Error>(
                outcome.done
                    && outcome.refusal.is_none()
                    && names == vec!["Customer", "Owner", "Title", "Amount"]
                    && labels == vec!["Customer", "Assigned to", "Title", "Amount"]
                    && page.look == renamed_look
                    && page.rows[0]
                        == cells(&[
                            Some("First customer"),
                            Some("Rahul"),
                            Some("Roof"),
                            Some("100"),
                        ])
                    && page.rows[1]
                        == cells(&[
                            Some("Second customer"),
                            Some("Dev"),
                            Some("Gutter"),
                            Some("200"),
                        ])
                    && page.keys[0] == cells(&[Some("1"), None, None, None])
                    && page.opens(0, 0)
                        == Some(SheetRef {
                            kind: "customer".to_string(),
                            key: "1".to_string(),
                        })
                    && page.rows.iter().all(|row| {
                        !row.iter()
                            .any(|cell| cell.as_deref() == Some("hidden-secret"))
                    })
                    && fields == vec![None, Some("owner"), Some("title"), Some("amount")],
            )
        }),
    );

    checks.result(
        "sort, filter and values work on a hidden column while a search does not see it",
        db.block_on(async {
            let sorted = db
                .find_list_page(find_ask(
                    "look_list",
                    None,
                    50,
                    0,
                    sort_by("Secret", false),
                    None,
                    Vec::new(),
                ))
                .await?;
            let filtered = db
                .find_list_page(find_ask(
                    "look_list",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Secret", &["hidden-secret"], None, None)],
                ))
                .await?;
            let found = db
                .find_list_page(find_ask(
                    "look_list",
                    None,
                    50,
                    0,
                    None,
                    Some("hidden-secret"),
                    Vec::new(),
                ))
                .await?;
            let seen = db
                .find_list_page(find_ask(
                    "look_list",
                    None,
                    50,
                    0,
                    None,
                    Some("Roof"),
                    Vec::new(),
                ))
                .await?;
            let values = db
                .column_values("look_list".to_string(), "Secret".to_string(), None, 10)
                .await?;
            let titles = |page: &blank_core::ListPage| {
                let index = page
                    .columns
                    .iter()
                    .position(|column| column.name == "Title")
                    .unwrap_or(0);
                page.rows
                    .iter()
                    .map(|row| row[index].clone().unwrap_or_default())
                    .collect::<Vec<_>>()
            };
            let value_pairs: Vec<(String, u64)> = values
                .values
                .iter()
                .map(|count| (count.value.clone(), count.count))
                .collect();
            Ok::<_, anyhow::Error>(
                titles(&sorted) == vec!["Roof", "Gutter", "Survey"]
                    && titles(&filtered) == vec!["Roof"]
                    && filtered.matching == Some(1)
                    && found.rows.is_empty()
                    && found.matching == Some(0)
                    && titles(&seen) == vec!["Roof"]
                    && seen.matching == Some(1)
                    && value_pairs
                        == vec![
                            ("hidden-secret".to_string(), 1),
                            ("other-secret".to_string(), 1),
                            ("".to_string(), 1),
                        ],
            )
        }),
    );

    checks.result(
        "a column named in a look that the view does not have is cleaned",
        db.block_on(async {
            let look = ListLook {
                order: vec![
                    "Customer".to_string(),
                    "Gone".to_string(),
                    "Customer".to_string(),
                ],
                hidden: vec!["Gone".to_string()],
                labels: [
                    ("Owner".to_string(), "  Assigned  ".to_string()),
                    ("Gone".to_string(), "X".to_string()),
                    ("Title".to_string(), "Title".to_string()),
                ]
                .into_iter()
                .collect(),
            };
            let outcome = db.arrange("look_list".to_string(), look).await?;
            let page = db.list_page("look_list", None, 50, 0).await?;
            let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
            let expected_labels =
                std::collections::BTreeMap::from([("Owner".to_string(), "Assigned".to_string())]);
            Ok::<_, anyhow::Error>(
                outcome.done
                    && page.look.order == vec!["Customer"]
                    && page.look.hidden.is_empty()
                    && page.look.labels == expected_labels
                    && names == vec!["Customer", "Title", "Secret", "Owner", "Amount"]
                    && page.columns[3].label == "Assigned",
            )
        }),
    );

    checks.result(
        "hiding every column and two columns under one name are refused and the earlier look stays",
        db.block_on(async {
            let before = db.list_page("look_list", None, 50, 0).await?;
            let hidden_all = ListLook {
                hidden: vec![
                    "Title".to_string(),
                    "Secret".to_string(),
                    "Owner".to_string(),
                    "Amount".to_string(),
                    "Customer".to_string(),
                ],
                ..ListLook::default()
            };
            let refused_all = db.arrange("look_list".to_string(), hidden_all).await?;
            let same_name = ListLook {
                labels: [("Owner".to_string(), "Customer".to_string())]
                    .into_iter()
                    .collect(),
                ..ListLook::default()
            };
            let refused_name = db.arrange("look_list".to_string(), same_name).await?;
            let after = db.list_page("look_list", None, 50, 0).await?;
            Ok::<_, anyhow::Error>(
                !refused_all.done
                    && refused_all.refusal.as_deref() == Some("A list needs at least one column.")
                    && !refused_name.done
                    && refused_name.refusal.as_deref()
                        == Some("Another column already has that name.")
                    && after.columns == before.columns
                    && after.look == before.look,
            )
        }),
    );

    checks.result(
        "an empty look removes the arrangement and a column added later comes last",
        db.block_on(async {
            let placed = ListLook {
                order: vec!["Owner".to_string(), "Customer".to_string()],
                hidden: vec!["Secret".to_string()],
                labels: [("Owner".to_string(), "Assigned to".to_string())]
                    .into_iter()
                    .collect(),
            };
            let placed_outcome = db.arrange("look_list".to_string(), placed).await?;
            sqlx::raw_sql(
                r#"CREATE OR REPLACE VIEW org.look_list AS
SELECT l.id AS row_id, l.title AS "Title", l.secret AS "Secret", l.owner AS "Owner",
       l.amount AS "Amount", c.name AS "Customer", l.customer_id AS customer_id,
       l.title AS "Extra"
  FROM org.look_items l JOIN org.customers c ON c.id = l.customer_id ORDER BY l.id;"#,
            )
            .execute(db.org())
            .await?;
            let with_added = db.list_page("look_list", None, 50, 0).await?;
            let names: Vec<&str> = with_added.columns.iter().map(|c| c.name.as_str()).collect();
            let removed = db
                .arrange("look_list".to_string(), ListLook::default())
                .await?;
            let plain = db.list_page("look_list", None, 50, 0).await?;
            let plain_names: Vec<&str> = plain.columns.iter().map(|c| c.name.as_str()).collect();
            Ok::<_, anyhow::Error>(
                placed_outcome.done
                    && names == vec!["Owner", "Customer", "Title", "Amount", "Extra"]
                    && with_added.look.order == vec!["Owner", "Customer"]
                    && with_added.look.hidden == vec!["Secret"]
                    && removed.done
                    && plain.look.is_empty()
                    && plain_names
                        == vec!["Title", "Secret", "Owner", "Amount", "Customer", "Extra"],
            )
        }),
    );

    checks.result(
        "role org cannot write a look, and a look on a list that is gone harms nothing",
        db.block_on(async {
            let look = ListLook {
                order: vec!["Customer".to_string()],
                ..ListLook::default()
            };
            let outcome = db.arrange("look_list".to_string(), look).await?;
            let insert = sqlx::query(
                "INSERT INTO blank_core.list_looks (list_id, look) VALUES ('x', '{}'::jsonb)",
            )
            .execute(db.org())
            .await;
            let update = sqlx::query(
                "UPDATE blank_core.list_looks SET look = '{}'::jsonb WHERE list_id = 'look_list'",
            )
            .execute(db.org())
            .await;
            let delete = sqlx::query("DELETE FROM blank_core.list_looks")
                .execute(db.org())
                .await;
            let kept = db.list_page("look_list", None, 50, 0).await?;
            let gone = ListLook {
                order: vec!["Gone".to_string()],
                ..ListLook::default()
            };
            let gone_outcome = db.arrange("no_such_list".to_string(), gone).await?;
            Ok::<_, anyhow::Error>(
                outcome.done
                    && insert.is_err()
                    && update.is_err()
                    && delete.is_err()
                    && kept.look.order == vec!["Customer"]
                    && !gone_outcome.done,
            )
        }),
    );

    match db.stop() {
        Ok(()) => checks.record("database stops", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops", false);
        }
    }
    drop(db);
    check_people(&install_dir, &state_dir, checks)?;
    Ok(())
}

/// Opens the workspace as admin, approves one change that makes the people and lists
/// these checks use, then opens it as kim and as admin again to see what each may open.
fn check_people(install_dir: &Path, state_dir: &Path, checks: &mut Checks) -> anyhow::Result<()> {
    let config = |person: Option<&str>| DbConfig {
        install_dir: install_dir.to_path_buf(),
        state_dir: state_dir.to_path_buf(),
        person: person.map(str::to_string),
    };

    let db = Database::start(config(None))?;
    checks.result(
        "a structure change approved as admin makes people, lists, a page, a sheet and an action",
        db.block_on(async {
            let migration = match db
                .propose_migration("admin", "Add people and lists", PEOPLE_UP, PEOPLE_DOWN)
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
                    r#"{"name":"Add people and lists","plan":"Make lists, a page, a sheet, an action and a person called kim."}"#,
                )
                .await?;
            let outcome = db.approve_proposal(proposal.id, "admin").await?;
            Ok::<_, anyhow::Error>(outcome == Outcome::Done)
        }),
    );
    db.stop()?;
    drop(db);

    let db = Database::start(config(Some("kim")))?;
    checks.result(
        "kim sees only the list she can read in the top bar",
        db.block_on(async {
            let lists = db.lists().await?;
            Ok::<_, anyhow::Error>(
                lists.len() == 1
                    && lists[0].id == "kim_items"
                    && lists[0].name == "My items"
                    && lists[0].count == Some(2),
            )
        }),
    );
    checks.result(
        "a page shows only the links to lists the person can read",
        db.block_on(async {
            let Some(page) = db.page("overview").await? else {
                return Ok(false);
            };
            let opens: Vec<(String, Option<Open>)> = page
                .rows
                .iter()
                .flatten()
                .filter_map(|block| match block {
                    Block::Number { label, opens, .. } => Some((label.clone(), opens.clone())),
                    _ => None,
                })
                .collect();
            Ok::<_, anyhow::Error>(
                opens
                    == vec![
                        (
                            "My items".to_string(),
                            Some(Open::List {
                                list: "kim_items".to_string(),
                                scope: None,
                            }),
                        ),
                        ("Kept back".to_string(), None),
                    ],
            )
        }),
    );
    checks.result(
        "kim sees only the columns she can read, and their rows",
        db.block_on(async {
            let page = db.list_page("kim_items", None, 50, 0).await?;
            let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
            Ok::<_, anyhow::Error>(
                names == vec!["Item", "Amount"]
                    && page.rows
                        == vec![
                            cells(&[Some("Roof"), Some("100")]),
                            cells(&[Some("Gutter"), Some("1,200")]),
                        ],
            )
        }),
    );
    checks.result(
        "kim's search and filters work, and the hidden column is refused in sort, filter and values",
        db.block_on(async {
            let roof = db
                .find_list_page(find_ask(
                    "kim_items",
                    None,
                    50,
                    0,
                    None,
                    Some("Roof"),
                    Vec::new(),
                ))
                .await?;
            let secret_search = db
                .find_list_page(find_ask(
                    "kim_items",
                    None,
                    50,
                    0,
                    None,
                    Some("hidden"),
                    Vec::new(),
                ))
                .await?;
            let gutter = db
                .find_list_page(find_ask(
                    "kim_items",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Item", &["Gutter"], None, None)],
                ))
                .await?;
            let items = db
                .column_values("kim_items".to_string(), "Item".to_string(), None, 10)
                .await?;
            let item_values: Vec<(String, u64)> = items
                .values
                .iter()
                .map(|count| (count.value.clone(), count.count))
                .collect();
            let sentence = Some("This list has no such column.".to_string());
            let sort_hidden = refusal(
                &db,
                find_ask(
                    "kim_items",
                    None,
                    50,
                    0,
                    sort_by("Secret", false),
                    None,
                    Vec::new(),
                ),
            )
            .await?;
            let filter_hidden = refusal(
                &db,
                find_ask(
                    "kim_items",
                    None,
                    50,
                    0,
                    None,
                    None,
                    vec![filter("Secret", &["hidden roof"], None, None)],
                ),
            )
            .await?;
            let values_hidden = match db
                .column_values("kim_items".to_string(), "Secret".to_string(), None, 10)
                .await
            {
                Ok(_) => None,
                Err(error) => error_sentence(&error),
            };
            Ok::<_, anyhow::Error>(
                roof.rows == vec![cells(&[Some("Roof"), Some("100")])]
                    && roof.matching == Some(1)
                    && secret_search.rows.is_empty()
                    && secret_search.matching == Some(0)
                    && gutter.rows == vec![cells(&[Some("Gutter"), Some("1,200")])]
                    && gutter.matching == Some(1)
                    && item_values
                        == vec![("Gutter".to_string(), 1), ("Roof".to_string(), 1)]
                    && sort_hidden == sentence
                    && filter_hidden == sentence
                    && values_hidden == sentence,
            )
        }),
    );
    checks.result(
        "kim's page shows but the page, sheet and action she may not run do not",
        db.block_on(async {
            let pages = db.pages().await?;
            let ids: Vec<&str> = pages.iter().map(|page| page.id.as_str()).collect();
            let overview = db.page("overview").await?.is_some();
            let hidden = db.page("hidden").await?.is_some();
            let sheet = db.sheet("item", "Roof").await?.is_some();
            let sheet_listed: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM blank.sheets() AS kind WHERE kind = 'item')",
            )
            .fetch_one(db.org())
            .await?;
            let has_sheet: bool = sqlx::query_scalar("SELECT blank.has_sheet('item')")
                .fetch_one(db.org())
                .await?;
            let has_act: bool = sqlx::query_scalar("SELECT blank.has_act('echo')")
                .fetch_one(db.org())
                .await?;
            let run_action = db
                .run_action(
                    "echo".to_string(),
                    None,
                    blank_core::Json::Object(Default::default()),
                )
                .await;
            Ok::<_, anyhow::Error>(
                ids == vec!["overview"]
                    && overview
                    && !hidden
                    && !sheet
                    && !sheet_listed
                    && !has_sheet
                    && !has_act
                    && run_action.is_err(),
            )
        }),
    );
    checks.result(
        "the list's link to a sheet kim may not open is no link",
        db.block_on(async {
            let page = db.list_page("kim_items", None, 50, 0).await?;
            Ok::<_, anyhow::Error>(
                page.columns.iter().all(|column| column.sheet.is_none())
                    && page.opens(0, 0).is_none(),
            )
        }),
    );
    db.stop()?;
    drop(db);

    let db = Database::start(config(None))?;
    checks.result(
        "admin sees both lists in the top bar",
        db.block_on(async {
            let lists = db.lists().await?;
            let ids: Vec<&str> = lists.iter().map(|list| list.id.as_str()).collect();
            Ok::<_, anyhow::Error>(
                ids.contains(&"kim_items")
                    && ids.contains(&"kim_kept")
                    && lists
                        .iter()
                        .find(|list| list.id == "kim_items")
                        .is_some_and(|list| list.count == Some(2)),
            )
        }),
    );
    checks.result(
        "admin sees the hidden column too",
        db.block_on(async {
            let page = db.list_page("kim_items", None, 50, 0).await?;
            let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
            let values = db
                .column_values("kim_items".to_string(), "Secret".to_string(), None, 10)
                .await?;
            let secret_values: Vec<(String, u64)> = values
                .values
                .iter()
                .map(|count| (count.value.clone(), count.count))
                .collect();
            Ok::<_, anyhow::Error>(
                names == vec!["Item", "Amount", "Secret"]
                    && page.rows[0] == cells(&[Some("Roof"), Some("100"), Some("hidden roof")])
                    && secret_values
                        == vec![
                            ("hidden gutter".to_string(), 1),
                            ("hidden roof".to_string(), 1),
                        ],
            )
        }),
    );
    checks.result(
        "admin sees both pages, the sheet, the action and the link",
        db.block_on(async {
            let pages = db.pages().await?;
            let ids: Vec<&str> = pages.iter().map(|page| page.id.as_str()).collect();
            let hidden_page = db.page("hidden").await?.is_some();
            let sheet = db.sheet("item", "Roof").await?.is_some();
            let has_act: bool = sqlx::query_scalar("SELECT blank.has_act('echo')")
                .fetch_one(db.org())
                .await?;
            let action = db
                .run_action(
                    "echo".to_string(),
                    None,
                    blank_core::Json::Object(Default::default()),
                )
                .await?;
            let page = db.list_page("kim_items", None, 50, 0).await?;
            Ok::<_, anyhow::Error>(
                ids.contains(&"overview")
                    && ids.contains(&"hidden")
                    && hidden_page
                    && sheet
                    && has_act
                    && action.as_deref() == Some(r#"{"said": "Echo done."}"#)
                    && page.columns[0].sheet.as_deref() == Some("item")
                    && page.keys[0][0].as_deref() == Some("Roof")
                    && page.opens(0, 0)
                        == Some(SheetRef {
                            kind: "item".to_string(),
                            key: "Roof".to_string(),
                        }),
            )
        }),
    );
    db.stop()?;
    drop(db);
    Ok(())
}

fn column(name: &str, kind: ColumnKind) -> ListColumn {
    ListColumn {
        name: name.to_string(),
        label: name.to_string(),
        kind,
        sheet: None,
    }
}

fn cells(cells: &[Option<&str>]) -> Vec<Option<String>> {
    cells.iter().map(|cell| cell.map(str::to_string)).collect()
}

const FIND_SETUP: &str = r#"
CREATE TYPE org.find_priority AS ENUM ('Low', 'Medium', 'High');
CREATE TABLE org.find_items (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text,
    owner text,
    amount numeric(12,2),
    due date,
    stage text NOT NULL DEFAULT 'Repairs',
    priority org.find_priority NOT NULL DEFAULT 'Low',
    kind text
);
INSERT INTO org.find_items (title, owner, amount, due, stage, priority, kind) VALUES
    ('Roof repair', 'Rahul', 4200, make_date(date_part('year', current_date)::int, 12, 24), 'Repairs', 'High', 'Job'),
    ('Gutter clean', 'Rahul', 1200.5, make_date(date_part('year', current_date)::int, 12, 1), 'Repairs', 'Low', 'Job'),
    ('site survey', 'Dev', 800, make_date(date_part('year', current_date)::int + 1, 1, 4), 'Sales', 'Medium', 'Quote'),
    ('100% done_now \ path', NULL, NULL, NULL, 'Office', 'High', NULL),
    ('O''Brien''s job; -- done', 'Dev', 5000, make_date(date_part('year', current_date)::int, 12, 24), 'Repairs', 'High', 'Note: paid');
INSERT INTO org.find_items (title, owner, amount, due, stage, priority, kind)
SELECT 'Tie ' || lpad(g::text, 2, '0'), 'Rahul', 1200.5,
       make_date(date_part('year', current_date)::int, 12, 24), 'Sales', 'Medium', 'Job'
  FROM generate_series(1, 10) g;
CREATE VIEW org.find_list AS
    SELECT f.id AS item_id, f.title AS "Title", f.owner AS "Owner",
           f.amount AS "Amount", f.due AS "Due", f.stage AS "Stage",
           f.priority AS "Priority", f.kind AS "Kind"
      FROM org.find_items f ORDER BY f.id;
COMMENT ON VIEW org.find_list IS '{"list": {"name": "Find", "order": 10,
    "scope": "Stage",
    "rows": {"table": "find_items", "key": {"id": "item_id"}},
    "views": [
      {"name": "Mine", "filters": [{"column": "Owner", "keep": ["Rahul"]}],
       "sort": {"column": "Due", "descending": false}},
      {"name": "Big", "filters": [{"column": "Amount", "from": "1000", "to": "5000"}],
       "sort": {"column": "Amount", "descending": true}},
      {"filters": []},
      {"name": "Hidden", "filters": [{"column": "Stage", "keep": ["New"]}]},
      {"name": "Missing column", "filters": [{"column": "No such column", "keep": ["x"]}]},
      {"name": "Sort hidden", "sort": {"column": "Stage", "descending": true}},
      {"name": "V3"}, {"name": "V4"}, {"name": "V5"}, {"name": "V6"},
      {"name": "V7"}, {"name": "V8"}, {"name": "V9"}
    ]}}';
CREATE TABLE org.many_values (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    label text NOT NULL
);
INSERT INTO org.many_values (label)
SELECT 'V' || lpad(g::text, 3, '0') FROM generate_series(1, 105) g;
CREATE VIEW org.many_values_list AS SELECT m.label AS "Label" FROM org.many_values m;
COMMENT ON VIEW org.many_values_list IS '{"list": {"name": "Many", "order": 11}}';
"#;

const LOOK_SETUP: &str = r#"
CREATE TABLE org.look_items (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL,
    secret text,
    owner text,
    amount numeric(12,2),
    customer_id bigint REFERENCES org.customers(id)
);
INSERT INTO org.look_items (title, secret, owner, amount, customer_id) VALUES
    ('Roof', 'hidden-secret', 'Rahul', 100, 1),
    ('Gutter', 'other-secret', 'Dev', 200, 2),
    ('Survey', NULL, 'Rahul', 300, 3);
CREATE VIEW org.look_list AS
    SELECT l.id AS row_id, l.title AS "Title", l.secret AS "Secret",
           l.owner AS "Owner", l.amount AS "Amount", c.name AS "Customer",
           l.customer_id AS customer_id
      FROM org.look_items l JOIN org.customers c ON c.id = l.customer_id
     ORDER BY l.id;
COMMENT ON VIEW org.look_list IS '{"list": {"name": "Look", "order": 20,
    "rows": {"table": "look_items", "key": {"id": "row_id"}},
    "edit": {"Title": "title", "Secret": "secret", "Owner": "owner", "Amount": "amount"},
    "links": {"Customer": {"sheet": "customer", "key": "customer_id"}}}}';
"#;

const PEOPLE_UP: &str = r#"
CREATE ROLE kim LOGIN;
CREATE ROLE managers NOLOGIN;
CREATE TABLE org.kim_items (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    "Item" text NOT NULL,
    "Amount" integer NOT NULL,
    "Secret" text
);
INSERT INTO org.kim_items ("Item", "Amount", "Secret") VALUES
    ('Roof', 100, 'hidden roof'),
    ('Gutter', 1200, 'hidden gutter');
COMMENT ON TABLE org.kim_items IS '{"list": {"name": "My items", "order": 1,
    "rows": {"table": "kim_items", "key": {"id": "id"}},
    "links": {"Item": {"sheet": "item", "key": "Item"}}}}';
CREATE TABLE org.kim_kept (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    "Name" text NOT NULL
);
INSERT INTO org.kim_kept ("Name") VALUES ('One');
COMMENT ON TABLE org.kim_kept IS '{"list": {"name": "Kept back", "order": 2}}';
CREATE FUNCTION org.page_overview() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object(
        'rows', jsonb_build_array(
            jsonb_build_array(
                jsonb_build_object('kind', 'number', 'label', 'My items', 'value', '2',
                    'opens', jsonb_build_object('list', 'kim_items')),
                jsonb_build_object('kind', 'number', 'label', 'Kept back', 'value', '1',
                    'opens', jsonb_build_object('list', 'kim_kept'))
            )
        )
    )
$f$;
COMMENT ON FUNCTION org.page_overview() IS '{"page": {"name": "Overview", "order": 1}}';
CREATE FUNCTION org.page_hidden() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('rows', '[]'::jsonb)
$f$;
COMMENT ON FUNCTION org.page_hidden() IS '{"page": {"name": "Hidden", "order": 2}}';
CREATE FUNCTION org.sheet_item(key text) RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('title', 'Item ' || key);
$f$;
CREATE FUNCTION org.act_echo(key text, input jsonb) RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('said', 'Echo done.')
$f$;
GRANT SELECT (id, "Item", "Amount") ON org.kim_items TO kim;
GRANT SELECT ("Secret") ON org.kim_items TO managers;
GRANT EXECUTE ON FUNCTION org.page_overview() TO kim;
"#;

const PEOPLE_DOWN: &str = r#"
DROP FUNCTION org.act_echo(text, jsonb);
DROP FUNCTION org.sheet_item(text);
DROP FUNCTION org.page_hidden();
DROP FUNCTION org.page_overview();
DROP TABLE org.kim_kept;
DROP TABLE org.kim_items;
DROP ROLE kim;
DROP ROLE managers;
"#;

fn sort_by(column: &str, descending: bool) -> Option<SortBy> {
    Some(SortBy {
        column: column.to_string(),
        descending,
    })
}

fn filter(column: &str, keep: &[&str], from: Option<&str>, to: Option<&str>) -> Filter {
    Filter {
        column: column.to_string(),
        keep: keep.iter().map(|value| value.to_string()).collect(),
        from: from.map(str::to_string),
        to: to.map(str::to_string),
    }
}

fn find_ask(
    list: &str,
    scope: Option<&str>,
    limit: u32,
    offset: u32,
    sort: Option<SortBy>,
    search: Option<&str>,
    filters: Vec<Filter>,
) -> ListFind {
    ListFind {
        list: list.to_string(),
        scope: scope.map(str::to_string),
        limit,
        offset,
        sort,
        search: search.map(str::to_string),
        filters,
    }
}

fn titles(page: &blank_core::ListPage) -> Vec<String> {
    let index = page
        .columns
        .iter()
        .position(|column| column.name == "Title")
        .unwrap_or(0);
    page.rows
        .iter()
        .map(|row| {
            row.get(index)
                .and_then(|cell| cell.clone())
                .unwrap_or_default()
        })
        .collect()
}

fn ids(page: &blank_core::ListPage) -> Vec<i64> {
    page.row_keys
        .iter()
        .filter_map(|key| key.get("id").and_then(|id| id.as_i64()))
        .collect()
}

fn text_is_ordered(titles: &[String], descending: bool) -> bool {
    titles.windows(2).all(|pair| {
        let left = pair[0].to_lowercase();
        let right = pair[1].to_lowercase();
        if descending {
            left >= right
        } else {
            left <= right
        }
    })
}

fn owner_empty_last(page: &blank_core::ListPage) -> bool {
    let index = page
        .columns
        .iter()
        .position(|column| column.name == "Owner")
        .unwrap_or(0);
    let cells: Vec<Option<&str>> = page
        .rows
        .iter()
        .map(|row| row.get(index).and_then(|cell| cell.as_deref()))
        .collect();
    let Some(first_empty) = cells.iter().position(|cell| cell.is_none()) else {
        return false;
    };
    cells[first_empty..].iter().all(|cell| cell.is_none())
}

fn ordered_numbers(values: &[Option<f64>], descending: bool) -> bool {
    let mut empty_seen = false;
    let mut previous = None;
    for value in values {
        match value {
            None => empty_seen = true,
            Some(number) => {
                if empty_seen {
                    return false;
                }
                if let Some(prev) = previous {
                    if descending && *number > prev {
                        return false;
                    }
                    if !descending && *number < prev {
                        return false;
                    }
                }
                previous = Some(*number);
            }
        }
    }
    true
}

fn ordered_strings(values: &[Option<String>], descending: bool) -> bool {
    let mut empty_seen = false;
    let mut previous: Option<&str> = None;
    for value in values {
        match value {
            None => empty_seen = true,
            Some(text) => {
                if empty_seen {
                    return false;
                }
                if let Some(prev) = previous {
                    if descending && text.as_str() > prev {
                        return false;
                    }
                    if !descending && text.as_str() < prev {
                        return false;
                    }
                }
                previous = Some(text.as_str());
            }
        }
    }
    true
}

async fn raw_column_numbers(
    db: &Database,
    page: &blank_core::ListPage,
    column: &str,
) -> anyhow::Result<Vec<Option<f64>>> {
    let mut values = Vec::new();
    let sql = format!("SELECT {column}::double precision FROM org.find_items WHERE id = $1");
    for id in ids(page) {
        let value: Option<f64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
            .bind(id)
            .fetch_one(db.org())
            .await?;
        values.push(value);
    }
    Ok(values)
}

async fn raw_column_strings(
    db: &Database,
    page: &blank_core::ListPage,
    column: &str,
) -> anyhow::Result<Vec<Option<String>>> {
    let mut values = Vec::new();
    let sql = format!("SELECT {column}::text FROM org.find_items WHERE id = $1");
    for id in ids(page) {
        let value: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
            .bind(id)
            .fetch_one(db.org())
            .await?;
        values.push(value);
    }
    Ok(values)
}

async fn table_fingerprint(db: &Database) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(string_agg(coalesce(title, '') || ':' || coalesce(owner, '') || ':' || \
            coalesce(amount::text, '') || ':' || coalesce(due::text, '') || ':' || \
            coalesce(kind, ''), '|' ORDER BY id), '') FROM org.find_items",
    )
    .fetch_one(db.org())
    .await?)
}

async fn refusal(db: &Database, asked: ListFind) -> anyhow::Result<Option<String>> {
    match db.find_list_page(asked).await {
        Ok(_) => Ok(None),
        Err(error) => Ok(error_sentence(&error)),
    }
}

fn error_sentence(error: &anyhow::Error) -> Option<String> {
    error
        .downcast_ref::<FindError>()
        .map(|refusal| refusal.sentence().to_string())
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_lists_{}_{}", std::process::id(), nanos))
}
