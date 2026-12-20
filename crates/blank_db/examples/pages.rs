use blank_core::{Block, ChartShape, FieldKind, Open, Page, PageSummary, Tone};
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
        println!("FAIL pages: {error:#}");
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

    let empty = db.block_on(async { Ok::<_, anyhow::Error>(db.pages().await?.is_empty()) });
    checks.result("a new workspace has no pages", empty);

    db.block_on(async { sqlx::raw_sql(INITIAL_SETUP).execute(db.org()).await })?;

    let ordered = db.block_on(async {
        let expected = vec![
            PageSummary {
                id: "first".to_string(),
                name: "First".to_string(),
            },
            PageSummary {
                id: "second".to_string(),
                name: "Second".to_string(),
            },
            PageSummary {
                id: "aa".to_string(),
                name: "AA".to_string(),
            },
            PageSummary {
                id: "extra".to_string(),
                name: "Extra".to_string(),
            },
            PageSummary {
                id: "unnamed".to_string(),
                name: "unnamed".to_string(),
            },
        ];
        let pages = db.pages().await?;
        let hidden = db.page("hidden").await?;
        let first = db.page("first").await?;
        Ok::<_, anyhow::Error>(
            pages == expected && hidden.is_none() && first == Some(Page { rows: Vec::new() }),
        )
    });
    checks.result(
        "pages come in order, a page without a name is called by its id, and a function without the comment is no page",
        ordered,
    );

    db.block_on(async { sqlx::raw_sql(PAGES_SETUP).execute(db.org()).await })?;

    let everything = db.block_on(async {
        let page = db
            .page("everything")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no page"))?;
        if page.rows.len() != 3
            || page.rows[0].len() != 4
            || page.rows[1].len() != 4
            || page.rows[2].len() != 1
        {
            return Ok::<_, anyhow::Error>(false);
        }
        let number = matches!(
            &page.rows[0][0],
            Block::Number { label, value, note, tone, opens }
                if label == "Open"
                    && value == "8"
                    && note.as_deref() == Some("3 late")
                    && tone == &Some(Tone::Bad)
                    && opens == &Some(Open::List {
                        list: "job_list".to_string(),
                        scope: Some("Open".to_string()),
                    })
        );
        let progress = matches!(
            &page.rows[0][1],
            Block::Progress { label, done, of, note }
                if label == "Launch"
                    && done.as_f64() == Some(3.0)
                    && of.as_f64() == Some(8.0)
                    && note.as_deref() == Some("3 of 8")
        );
        let chart = matches!(
            &page.rows[0][2],
            Block::Chart { shape, title, labels, series, format }
                if shape == &ChartShape::Bar
                    && title == "Leads"
                    && labels == &["Nov 30", "Dec 7", "Dec 14"]
                    && format.is_none()
                    && series.len() == 2
                    && series[0].name == "New"
                    && series[0].values.iter().map(|v| v.as_f64()).collect::<Vec<_>>()
                        == [Some(1200.0), Some(2500.0), Some(1450.5)]
                    && series[0].shown == ["1,200", "2,500", "1,450.5"]
                    && series[1].name == "Won"
                    && series[1].shown == ["5", "12", "8"]
        );
        let rows = matches!(
            &page.rows[1][0],
            Block::Rows { title, rows, opens }
                if title == "Due"
                    && opens == &Some(Open::List {
                        list: "job_list".to_string(),
                        scope: None,
                    })
                    && rows.len() == 1
                    && rows[0].name == "Roof repair"
                    && rows[0].detail == "Crestline"
                    && rows[0].amount == "Dec 23"
                    && rows[0].sheet.as_deref() == Some("job")
                    && rows[0].key.as_deref() == Some("1")
        );
        let board = matches!(
            &page.rows[1][1],
            Block::Board { title, columns, move_to }
                if title == "Jobs"
                    && columns.len() == 2
                    && columns[0].name == "New"
                    && columns[0].value == "New"
                    && columns[0].cards.len() == 1
                    && columns[0].cards[0].name == "Roof repair"
                    && columns[0].cards[0].detail == "Crestline"
                    && columns[0].cards[0].amount == "$6,500"
                    && columns[0].cards[0].sheet.as_deref() == Some("job")
                    && columns[0].cards[0].key.as_deref() == Some("1")
                    && columns[0].cards[0]
                        .row
                        .as_ref()
                        .and_then(|row| row.get("id"))
                        .and_then(|id| id.as_i64())
                        == Some(1)
                    && columns[1].name == "Won"
                    && columns[1].cards.is_empty()
                    && move_to.as_ref().is_some_and(|mv| mv.table == "jobs" && mv.column == "stage")
        );
        let calendar = matches!(
            &page.rows[1][2],
            Block::Calendar { title, items }
                if title == "Starts"
                    && items.len() == 1
                    && items[0].day == "2026-12-23"
                    && items[0].name == "Roof repair"
                    && items[0].detail == "Crestline"
                    && items[0].sheet.as_deref() == Some("job")
                    && items[0].key.as_deref() == Some("1")
        );
        let text = matches!(
            &page.rows[1][3],
            Block::Text { heading, body }
                if heading.as_deref() == Some("This month")
                    && body.as_deref() == Some("Figures count jobs.")
        );
        let action = matches!(
            &page.rows[2][0],
            Block::Action { label, act, ask }
                if label == "New lead"
                    && act == "new_lead"
                    && ask.len() == 1
                    && ask[0].name == "name"
                    && ask[0].label == "Name"
                    && ask[0].kind == FieldKind::Text
                    && ask[0].required
        );
        Ok::<_, anyhow::Error>(
            number && progress && chart && rows && board && calendar && text && action,
        )
    });
    checks.result(
        "a page with a block of every kind is read, each block as the function gave it",
        everything,
    );

    let formatted = db.block_on(async {
        let page = db
            .page("everything")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no page"))?;
        Ok::<_, anyhow::Error>(matches!(
            &page.rows[0][3],
            Block::Chart { shape, title, labels, series, format }
                if shape == &ChartShape::Line
                    && title == "Money"
                    && labels == &["Jul", "Aug"]
                    && format.as_deref() == Some("FM$999,999,990.00")
                    && series.len() == 1
                    && series[0].name == "In"
                    && series[0].values.iter().map(|v| v.as_f64()).collect::<Vec<_>>()
                        == [Some(8200.5), Some(9100.0)]
                    && series[0].shown == ["$8,200.50", "$9,100.00"]
        ))
    });
    checks.result(
        "a chart's figures come ready to read, with digit grouping and with its own format",
        formatted,
    );

    let unqualified = db.block_on(async {
        let page = db
            .page("unqualified")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no page"))?;
        Ok::<_, anyhow::Error>(
            page.rows.len() == 1
                && page.rows[0].len() == 1
                && matches!(
                    &page.rows[0][0],
                    Block::Number { label, value, .. } if label == "Jobs" && value == "2"
                ),
        )
    });
    checks.result(
        "a page's function can name a table in org without the schema",
        unqualified,
    );

    let broken = db.block_on(async {
        let page = db
            .page("broken")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no page"))?;
        Ok::<_, anyhow::Error>(
            page.rows.len() == 2
                && page.rows[0].len() == 2
                && matches!(
                    &page.rows[0][0],
                    Block::Number { label, .. } if label == "Before"
                )
                && matches!(
                    &page.rows[0][1],
                    Block::Progress { label, .. } if label == "After"
                )
                && page.rows[1].len() == 1
                && matches!(
                    &page.rows[1][0],
                    Block::Number { label, .. } if label == "Last"
                ),
        )
    });
    checks.result(
        "a broken block is left out, its neighbours stay, and a row left with no block is dropped",
        broken,
    );

    let limits = db.block_on(async {
        let page = db
            .page("limits")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no page"))?;
        let first = matches!(
            page.rows.first().and_then(|row| row.last()),
            Some(Block::Number { label, .. }) if label == "B4"
        );
        let last = matches!(
            page.rows.last().and_then(|row| row.first()),
            Some(Block::Number { label, .. }) if label == "R12"
        );
        Ok::<_, anyhow::Error>(page.rows.len() == 12 && page.rows[0].len() == 4 && first && last)
    });
    checks.result(
        "a thirteenth row and a fifth block in a row are cut",
        limits,
    );

    let links = db.block_on(async {
        let page = db
            .page("links")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no page"))?;
        let kept_open = matches!(
            &page.rows[0][0],
            Block::Number { opens: Some(Open::List { list, scope }), .. }
                if list == "job_list" && scope.as_deref() == Some("Open")
        );
        let dropped_list = matches!(&page.rows[0][1], Block::Number { opens: None, .. });
        let kept_sheet = matches!(
            &page.rows[0][2],
            Block::Number { opens: Some(Open::Sheet { sheet, key }), .. }
                if sheet == "job" && key == "1"
        );
        let dropped_sheet = matches!(&page.rows[0][3], Block::Number { opens: None, .. });
        let rows_dropped = matches!(
            &page.rows[1][0],
            Block::Rows { rows, opens: Some(Open::List { list, .. }), .. }
                if list == "job_list"
                    && rows.len() == 2
                    && rows[0].sheet.as_deref() == Some("job")
                    && rows[0].key.as_deref() == Some("1")
                    && rows[1].sheet.is_none()
                    && rows[1].key.is_none()
        );
        Ok::<_, anyhow::Error>(
            kept_open && dropped_list && kept_sheet && dropped_sheet && rows_dropped,
        )
    });
    checks.result(
        "links to a list and a sheet that exist are kept, and ones that do not are dropped",
        links,
    );

    let failing = db.block_on(async {
        let broken = db.page("broken_function").await?;
        let bad_shape = db.page("bad_shape").await?;
        let pages = db.pages().await?;
        let other = db.page("everything").await?;
        let lists = db.lists().await?;
        let sheet = db.sheet("job", "1").await?;
        Ok::<_, anyhow::Error>(
            broken.is_none()
                && bad_shape.is_none()
                && pages
                    .iter()
                    .any(|page| page.id == "first" && page.name == "First")
                && other.is_some()
                && lists.iter().any(|list| list.id == "job_list")
                && sheet.is_some(),
        )
    });
    checks.result(
        "a page that raises an error is not found, and pages, another page, the lists and a sheet still read",
        failing,
    );

    let sneaky = db.block_on(async {
        let page = db.page("sneaky").await?;
        let changed: i64 =
            sqlx::query_scalar("SELECT count(*) FROM org.jobs WHERE title = 'changed by page'")
                .fetch_one(db.org())
                .await?;
        Ok::<_, anyhow::Error>(page.is_none() && changed == 0)
    });
    checks.result(
        "a page's function cannot change a row, and the page is not found",
        sneaky,
    );

    let tiles = db.block_on(async {
        let lists = db.lists().await?;
        let jobs = lists.iter().find(|list| list.id == "job_list");
        let whole = jobs.is_some_and(|list| {
            list.tiles.len() == 4
                && matches!(&list.tiles[0], Block::Number { label, .. } if label == "Jobs")
                && matches!(&list.tiles[1], Block::Progress { label, .. } if label == "Done")
                && matches!(&list.tiles[2], Block::Number { label, .. } if label == "Worth")
                && matches!(&list.tiles[3], Block::Progress { label, .. } if label == "More")
        });
        let open_scope =
            jobs.and_then(|list| list.scopes.iter().find(|scope| scope.name == "Open"));
        let scope = open_scope.is_some_and(|scope| {
            scope.tiles.len() == 1
                && matches!(
                    &scope.tiles[0],
                    Block::Number { label, value, .. }
                        if label == "Open jobs" && value == "1"
                )
        });
        let failing = lists.iter().find(|list| list.id == "failing_tiles");
        Ok::<_, anyhow::Error>(
            whole
                && scope
                && failing.is_some_and(|list| list.tiles.is_empty() && list.count == Some(1)),
        )
    });
    checks.result(
        "a list shows its tiles and a scope's own; a failing tiles function gives none and the list still opens",
        tiles,
    );

    let sheet = db.block_on(async {
        let sheet = db
            .sheet("job", "1")
            .await?
            .ok_or_else(|| anyhow::anyhow!("no sheet"))?;
        let blocks = sheet.blocks.len() == 4
            && matches!(&sheet.blocks[0], Block::Number { label, value, .. } if label == "Left" && value == "2")
            && matches!(
                &sheet.blocks[1],
                Block::Progress { label, done, of, .. }
                    if label == "Tasks" && done.as_f64() == Some(3.0) && of.as_f64() == Some(8.0)
            )
            && matches!(
                &sheet.blocks[2],
                Block::Chart { title, series, format, .. }
                    if title == "By week"
                        && format.as_deref() == Some("FM$999,999,990")
                        && series.len() == 1
                        && series[0].shown == ["$1,000", "$2,500"]
            )
            && matches!(
                &sheet.blocks[3],
                Block::Rows { title, rows, .. }
                    if title == "Steps"
                        && rows.len() == 2
                        && rows[0].name == "Step one"
                        && rows[0].detail == "Now"
                        && rows[0].amount == "Dec 23"
                        && rows[0].sheet.as_deref() == Some("job")
                        && rows[0].key.as_deref() == Some("1")
                        && rows[1].name == "Ghost step"
                        && rows[1].sheet.is_none()
                        && rows[1].key.is_none()
            );
        let actions = sheet.actions.len() == 1
            && sheet.actions[0].label == "Mark as paid"
            && sheet.actions[0].act == "mark_paid"
            && sheet.actions[0].ask.len() == 4
            && sheet.actions[0].ask[0].name == "paid_on"
            && sheet.actions[0].ask[0].label == "Paid on"
            && sheet.actions[0].ask[0].kind == FieldKind::Date
            && !sheet.actions[0].ask[0].required
            && sheet.actions[0].ask[1].name == "kindless"
            && sheet.actions[0].ask[1].kind == FieldKind::Text
            && sheet.actions[0].ask[2].name == "note"
            && sheet.actions[0].ask[2].kind == FieldKind::Text
            && sheet.actions[0].ask[3].name == "stage"
            && sheet.actions[0].ask[3].kind == FieldKind::Choice
            && sheet.actions[0].ask[3].choices == ["New", "Won"];
        Ok::<_, anyhow::Error>(blocks && actions)
    });
    checks.result(
        "a sheet reads its blocks and its actions, with what the button asks; an action with a wrong act is left out",
        sheet,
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
    std::env::temp_dir().join(format!("blank_db_pages_{}_{}", std::process::id(), nanos))
}

const INITIAL_SETUP: &str = r#"
CREATE TABLE org.customers (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL
);
CREATE TABLE org.jobs (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    customer_id bigint REFERENCES org.customers (id),
    title text NOT NULL,
    stage text NOT NULL DEFAULT 'Open',
    price numeric(12, 2),
    starts_on date
);
INSERT INTO org.customers (name) VALUES ('Crestline Roof'), ('Harbor Plumbing');
INSERT INTO org.jobs (customer_id, title, stage, price, starts_on) VALUES
    (1, 'Roof repair', 'Open', 6500, DATE '2026-12-23'),
    (2, 'Gutter clean', 'Won', 300, DATE '2027-01-04');

CREATE VIEW org.job_list AS
SELECT j.id AS job_id, j.title AS "Job", c.name AS "Customer",
       j.stage AS "Stage", j.price AS "Price"
  FROM org.jobs j JOIN org.customers c ON c.id = j.customer_id
 ORDER BY j.id;
COMMENT ON VIEW org.job_list IS
    '{"list": {"name": "Jobs", "order": 1, "scope": "Stage", "tiles": "job_tiles"}}';

CREATE FUNCTION org.job_tiles(scope text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    IF scope = 'Open' THEN
        RETURN jsonb_build_array(
            jsonb_build_object('kind', 'number', 'label', 'Open jobs',
                               'value', (SELECT count(*)::text FROM org.jobs WHERE stage = 'Open')),
            jsonb_build_object('kind', 'text', 'body', 'not a tile'));
    END IF;
    RETURN jsonb_build_array(
        jsonb_build_object('kind', 'number', 'label', 'Jobs',
                           'value', (SELECT count(*)::text FROM org.jobs)),
        jsonb_build_object('kind', 'progress', 'label', 'Done',
                           'done', 1, 'of', 2, 'note', 'odd'),
        jsonb_build_object('kind', 'number', 'label', 'Worth', 'value', '$6,800'),
        jsonb_build_object('kind', 'progress', 'label', 'More', 'done', 2, 'of', 2),
        jsonb_build_object('kind', 'number', 'label', 'Fifth', 'value', '5'),
        jsonb_build_object('kind', 'text', 'heading', 'Not a tile'));
END $f$;

CREATE VIEW org.failing_tiles AS SELECT 1 AS "N";
COMMENT ON VIEW org.failing_tiles IS
    '{"list": {"name": "Failing tiles", "order": 2, "tiles": "broken_tiles"}}';

CREATE FUNCTION org.broken_tiles(scope text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RAISE EXCEPTION 'the tiles could not be worked out';
END $f$;

CREATE FUNCTION org.sheet_job(key text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
DECLARE
    j org.jobs;
BEGIN
    IF key !~ '^[0-9]{1,18}$' THEN
        RETURN NULL;
    END IF;
    SELECT * INTO j FROM org.jobs WHERE id = key::bigint;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    RETURN jsonb_build_object(
        'title', j.title,
        'sub', 'Job',
        'blocks', jsonb_build_array(
            jsonb_build_object('kind', 'number', 'label', 'Left', 'value', '2'),
            jsonb_build_object('kind', 'progress', 'label', 'Tasks', 'done', 3, 'of', 8),
            jsonb_build_object('kind', 'chart', 'shape', 'bar', 'title', 'By week',
                               'labels', jsonb_build_array('W1', 'W2'),
                               'series', jsonb_build_array(jsonb_build_object(
                                   'name', 'Done', 'values', jsonb_build_array(1000, 2500))),
                               'format', 'FM$999,999,990'),
            jsonb_build_object('kind', 'rows', 'title', 'Steps',
                               'rows', jsonb_build_array(
                                   jsonb_build_object('name', 'Step one', 'detail', 'Now',
                                                      'amount', 'Dec 23', 'sheet', 'job',
                                                      'key', j.id::text),
                                   jsonb_build_object('name', 'Ghost step', 'sheet', 'ghost',
                                                      'key', '1'))),
            jsonb_build_object('kind', 'board', 'title', 'Not allowed here')),
        'actions', jsonb_build_array(
            jsonb_build_object(
                'label', 'Mark as paid', 'act', 'mark_paid',
                'ask', jsonb_build_array(
                    jsonb_build_object('name', 'paid_on', 'label', 'Paid on', 'kind', 'date',
                                       'required', false),
                    jsonb_build_object('name', 'kindless', 'label', 'Kindless'),
                    jsonb_build_object('name', 'note', 'label', 'Note', 'kind', 'nope'),
                    jsonb_build_object('name', 'stage', 'label', 'Stage', 'kind', 'choice',
                                       'choices', jsonb_build_array('New', 'Won')))),
            jsonb_build_object('label', 'Bad act', 'act', 'Bad Act'),
            jsonb_build_object('label', 'No act')));
END $f$;

CREATE FUNCTION org.page_first() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": []}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_first() IS '{"page": {"name": "First", "order": 1}}';

CREATE FUNCTION org.page_second() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": []}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_second() IS '{"page": {"name": "Second", "order": 2}}';

CREATE FUNCTION org.page_aa() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": []}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_aa() IS '{"page": {"name": "AA"}}';

CREATE FUNCTION org.page_extra() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": []}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_extra() IS '{"page": {"name": "Extra", "order": "first"}}';

CREATE FUNCTION org.page_unnamed() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": []}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_unnamed() IS '{"page": {}}';

CREATE FUNCTION org.page_hidden() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": []}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_hidden() IS 'Just a note, not a page';
"#;

const PAGES_SETUP: &str = r##"
CREATE FUNCTION org.page_everything() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json$
    {"rows": [
      [
        {"kind": "number", "label": "Open", "value": "8", "note": "3 late", "tone": "bad",
         "opens": {"list": "job_list", "scope": "Open"}},
        {"kind": "progress", "label": "Launch", "done": 3, "of": 8, "note": "3 of 8"},
        {"kind": "chart", "shape": "bar", "title": "Leads",
         "labels": ["Nov 30", "Dec 7", "Dec 14"],
         "series": [{"name": "New", "values": [1200, 2500, 1450.5]},
                    {"name": "Won", "values": [5, 12, 8]}]},
        {"kind": "chart", "shape": "line", "title": "Money",
         "labels": ["Jul", "Aug"],
         "series": [{"name": "In", "values": [8200.5, 9100]}],
         "format": "FM$999,999,990.00"}
      ],
      [
        {"kind": "rows", "title": "Due",
         "rows": [{"name": "Roof repair", "detail": "Crestline", "amount": "Dec 23",
                   "sheet": "job", "key": "1"}],
         "opens": {"list": "job_list"}},
        {"kind": "board", "title": "Jobs",
         "columns": [
           {"name": "New", "value": "New",
            "cards": [{"name": "Roof repair", "detail": "Crestline", "amount": "$6,500",
                       "sheet": "job", "key": "1", "row": {"id": 1}}]},
           {"name": "Won", "value": "Won", "cards": []}],
         "move": {"table": "jobs", "column": "stage"}},
        {"kind": "calendar", "title": "Starts",
         "items": [{"day": "2026-12-23", "name": "Roof repair", "detail": "Crestline",
                    "sheet": "job", "key": "1"}]},
        {"kind": "text", "heading": "This month", "body": "Figures count jobs."}
      ],
      [
        {"kind": "action", "label": "New lead", "act": "new_lead",
         "ask": [{"name": "name", "label": "Name", "kind": "text", "required": true}]}
      ]
    ]}
    $json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_everything() IS '{"page": {"name": "Everything", "order": 10}}';

CREATE FUNCTION org.page_broken() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json$
    {"rows": [
      [
        {"kind": "number", "label": "Before", "value": "1"},
        {"kind": "number", "label": "No value"},
        {"kind": "progress", "label": "After", "done": 1, "of": 2}
      ],
      [
        {"kind": "chart", "shape": "pie", "title": "Bad", "labels": ["a"],
         "series": [{"name": "x", "values": [1]}]}
      ],
      [
        {"kind": "number", "label": "Last", "value": "2"}
      ]
    ]}
    $json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_broken() IS '{"page": {"name": "Broken", "order": 11}}';

CREATE FUNCTION org.page_limits() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json$
    {"rows": [
      [{"kind": "number", "label": "B1", "value": "1"},
       {"kind": "number", "label": "B2", "value": "2"},
       {"kind": "number", "label": "B3", "value": "3"},
       {"kind": "number", "label": "B4", "value": "4"},
       {"kind": "number", "label": "B5", "value": "5"},
       {"kind": "number", "label": "B6", "value": "6"}],
      [{"kind": "number", "label": "R2", "value": "2"}],
      [{"kind": "number", "label": "R3", "value": "3"}],
      [{"kind": "number", "label": "R4", "value": "4"}],
      [{"kind": "number", "label": "R5", "value": "5"}],
      [{"kind": "number", "label": "R6", "value": "6"}],
      [{"kind": "number", "label": "R7", "value": "7"}],
      [{"kind": "number", "label": "R8", "value": "8"}],
      [{"kind": "number", "label": "R9", "value": "9"}],
      [{"kind": "number", "label": "R10", "value": "10"}],
      [{"kind": "number", "label": "R11", "value": "11"}],
      [{"kind": "number", "label": "R12", "value": "12"}],
      [{"kind": "number", "label": "R13", "value": "13"}],
      [{"kind": "number", "label": "R14", "value": "14"}],
      [{"kind": "number", "label": "R15", "value": "15"}]
    ]}
    $json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_limits() IS '{"page": {"name": "Limits", "order": 12}}';

CREATE FUNCTION org.page_links() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json$
    {"rows": [
      [
        {"kind": "number", "label": "Good list", "value": "1",
         "opens": {"list": "job_list", "scope": "Open"}},
        {"kind": "number", "label": "Bad list", "value": "2",
         "opens": {"list": "no_such_list"}},
        {"kind": "number", "label": "Good sheet", "value": "3",
         "opens": {"sheet": "job", "key": "1"}},
        {"kind": "number", "label": "Bad sheet", "value": "4",
         "opens": {"sheet": "ghost", "key": "1"}}
      ],
      [
        {"kind": "rows", "title": "Linked",
         "rows": [
           {"name": "Good row", "sheet": "job", "key": "1"},
           {"name": "Bad row", "sheet": "ghost", "key": "1"}],
         "opens": {"list": "job_list"}}
      ]
    ]}
    $json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_links() IS '{"page": {"name": "Links", "order": 13}}';

CREATE FUNCTION org.page_broken_function() RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RAISE EXCEPTION 'the page could not be built';
END $f$;
COMMENT ON FUNCTION org.page_broken_function() IS '{"page": {"name": "Broken function", "order": 14}}';

CREATE FUNCTION org.page_bad_shape() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT $json${"rows": "not a list"}$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_bad_shape() IS '{"page": {"name": "Bad shape", "order": 15}}';

CREATE FUNCTION org.page_unqualified() RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object(
        'rows', jsonb_build_array(
            jsonb_build_array(
                jsonb_build_object(
                    'kind', 'number',
                    'label', 'Jobs',
                    'value', (SELECT count(*)::text FROM jobs)))))
$f$;
COMMENT ON FUNCTION org.page_unqualified() IS '{"page": {"name": "Unqualified", "order": 17}}';

CREATE FUNCTION org.page_sneaky() RETURNS jsonb LANGUAGE plpgsql AS $f$
BEGIN
    UPDATE org.jobs SET title = 'changed by page';
    RETURN $json${"rows": []}$json$::jsonb;
END $f$;
COMMENT ON FUNCTION org.page_sneaky() IS '{"page": {"name": "Sneaky", "order": 16}}';
"##;
