use blank_core::{FieldKind, Json, Origin, SheetRef, parse_json};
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
        println!("FAIL acts: {error:#}");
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

    db.block_on(async { sqlx::raw_sql(SETUP).execute(db.org()).await })?;

    let sheet_task = Origin::Sheet {
        at: SheetRef {
            kind: "task".to_string(),
            key: "2".to_string(),
        },
    };
    let sheet_errors = Origin::Sheet {
        at: SheetRef {
            kind: "errors".to_string(),
            key: "1".to_string(),
        },
    };
    let sheet_more = Origin::Sheet {
        at: SheetRef {
            kind: "more".to_string(),
            key: "1".to_string(),
        },
    };
    let list_origin = Origin::List {
        list: "tasks_list".to_string(),
    };
    let page_origin = Origin::Page {
        page: "home".to_string(),
    };

    checks.result(
        "an action offered by a sheet is done, audited to owner and taken back",
        db.block_on(async {
            let audit_before = db.audit_log().await?.len();
            let done = db
                .act(
                    sheet_task.clone(),
                    "echo".to_string(),
                    json(r#"{"note":"hello","extra":"ignored"}"#),
                )
                .await?;
            let note: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let audit = db.audit_log().await?;
            let new_entries = audit.len().saturating_sub(audit_before);
            let change = done.change.unwrap_or(0);
            let audited = audit
                .iter()
                .any(|entry| entry.actor == "owner" && entry.subject == format!("change:{change}"));
            let taken_back = if change != 0 {
                db.undo_change(change).await?
            } else {
                return Ok(false);
            };
            let restored: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                done.done
                    && done.refusal.is_none()
                    && change != 0
                    && done.said.as_deref() == Some("Echo done.")
                    && note == "key=2;note=hello;extra=false"
                    && new_entries == 1
                    && audited
                    && taken_back.done
                    && restored == "one",
            )
        }),
    );

    checks.result(
        "an action that changes a table no list or sheet declares is done and taken back",
        db.block_on(async {
            let before: String = sqlx::query_scalar("SELECT label FROM org.marks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let done = db
                .act(
                    sheet_task.clone(),
                    "mark".to_string(),
                    json(r#"{"label":"changed"}"#),
                )
                .await?;
            let during: String = sqlx::query_scalar("SELECT label FROM org.marks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let change = done.change.unwrap_or(0);
            let back = db.undo_change(change).await?;
            let after: String = sqlx::query_scalar("SELECT label FROM org.marks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                done.done && change != 0 && during == "changed" && back.done && after == before,
            )
        }),
    );

    checks.result(
        "undo puts everything an action changed in two tables back",
        db.block_on(async {
            let done = db
                .act(sheet_task.clone(), "both".to_string(), json("{}"))
                .await?;
            let task: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            let added: i64 =
                sqlx::query_scalar("SELECT count(*) FROM org.marks WHERE label = 'both mark'")
                    .fetch_one(db.org())
                    .await?;
            let change = done.change.unwrap_or(0);
            let back = if change != 0 {
                db.undo_change(change).await?
            } else {
                return Ok(false);
            };
            let task_after: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            let added_after: i64 =
                sqlx::query_scalar("SELECT count(*) FROM org.marks WHERE label = 'both mark'")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                done.done
                    && change != 0
                    && task == "both task"
                    && added == 1
                    && back.done
                    && task_after == "two"
                    && added_after == 0,
            )
        }),
    );

    checks.result(
        "a needed value left empty refuses before the function is called",
        db.block_on(async {
            let before = db.audit_log().await?.len();
            let missing = db
                .act(sheet_task.clone(), "need".to_string(), json("{}"))
                .await?;
            let empty = db
                .act(
                    sheet_task.clone(),
                    "need".to_string(),
                    json(r#"{"needed":""}"#),
                )
                .await?;
            let null = db
                .act(
                    sheet_task.clone(),
                    "need".to_string(),
                    json(r#"{"needed":null}"#),
                )
                .await?;
            let after = db.audit_log().await?.len();
            let sentence = Some("A value that is needed was left empty. Nothing was changed.");
            Ok::<_, anyhow::Error>(
                !missing.done
                    && !empty.done
                    && !null.done
                    && missing.refusal.as_deref() == sentence
                    && empty.refusal.as_deref() == sentence
                    && null.refusal.as_deref() == sentence
                    && before == after,
            )
        }),
    );

    checks.result(
        "an action that refuses gives its own words and changes nothing",
        db.block_on(async {
            let before =
                sqlx::query_scalar::<_, String>("SELECT title FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let refused = db
                .act(sheet_task.clone(), "refuse".to_string(), json("{}"))
                .await?;
            let after = sqlx::query_scalar::<_, String>("SELECT title FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.change.is_none()
                    && refused.refusal.as_deref() == Some("This invoice is already paid.")
                    && before == after,
            )
        }),
    );

    checks.result(
        "an action whose changes break a check of the table gives its sentence and stores nothing",
        db.block_on(async {
            let audit_before = db.audit_log().await?.len();
            let records_before = hand_change_records(&db).await?;
            let refused = db
                .act(sheet_errors.clone(), "break_check".to_string(), json("{}"))
                .await?;
            let score: i32 = sqlx::query_scalar("SELECT score FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let audit_after = db.audit_log().await?.len();
            let records_after = hand_change_records(&db).await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref()
                        == Some("That value is not allowed here. Nothing was saved.")
                    && score == 5
                    && audit_before == audit_after
                    && records_before == records_after,
            )
        }),
    );

    checks.result(
        "an action whose changes break a trigger of the workspace gives its message and stores nothing",
        db.block_on(async {
            let audit_before = db.audit_log().await?.len();
            let records_before = hand_change_records(&db).await?;
            let refused = db
                .act(sheet_errors.clone(), "lock".to_string(), json("{}"))
                .await?;
            let title: String = sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let audit_after = db.audit_log().await?.len();
            let records_after = hand_change_records(&db).await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref() == Some("This task is locked.")
                    && title == "First task"
                    && audit_before == audit_after
                    && records_before == records_after,
            )
        }),
    );

    checks.result(
        "an action nobody offers is refused and its function is not called",
        db.block_on(async {
            let hidden = db
                .act(sheet_task.clone(), "hidden".to_string(), json("{}"))
                .await?;
            let from_list = db
                .act(list_origin.clone(), "echo".to_string(), json("{}"))
                .await?;
            let bad_name = db
                .act(sheet_task.clone(), "Bad-Name!".to_string(), json("{}"))
                .await?;
            let missing_sheet = db
                .act(
                    Origin::Sheet {
                        at: SheetRef {
                            kind: "no_such_sheet".to_string(),
                            key: "1".to_string(),
                        },
                    },
                    "echo".to_string(),
                    json("{}"),
                )
                .await?;
            let sentence = Some("That cannot be done from here.");
            let note: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !hidden.done
                    && !from_list.done
                    && !bad_name.done
                    && !missing_sheet.done
                    && hidden.refusal.as_deref() == sentence
                    && from_list.refusal.as_deref() == sentence
                    && bad_name.refusal.as_deref() == sentence
                    && missing_sheet.refusal.as_deref() == sentence
                    && note == "one",
            )
        }),
    );

    checks.result(
        "a failing function, a wrong result, too many changes and a missing function are refused",
        db.block_on(async {
            let generic = Some("This could not be done, and nothing was changed.");
            let failed = db
                .act(sheet_errors.clone(), "fail".to_string(), json("{}"))
                .await?;
            let weird = db
                .act(sheet_errors.clone(), "weird".to_string(), json("{}"))
                .await?;
            let many = db
                .act(sheet_more.clone(), "too_many".to_string(), json("{}"))
                .await?;
            let ghost = db
                .act(sheet_more.clone(), "ghost".to_string(), json("{}"))
                .await?;
            let note: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !failed.done
                    && !weird.done
                    && !many.done
                    && !ghost.done
                    && failed.refusal.as_deref() == generic
                    && weird.refusal.as_deref() == generic
                    && many.refusal.as_deref() == generic
                    && ghost.refusal.as_deref() == generic
                    && note == "one",
            )
        }),
    );

    checks.result(
        "an action that returns no changes with a said is done and stores nothing",
        db.block_on(async {
            let audit_before = db.audit_log().await?.len();
            let records_before = hand_change_records(&db).await?;
            let missing = db
                .act(sheet_errors.clone(), "nothing".to_string(), json("{}"))
                .await?;
            let empty = db
                .act(sheet_errors.clone(), "empty".to_string(), json("{}"))
                .await?;
            let audit_after = db.audit_log().await?.len();
            let records_after = hand_change_records(&db).await?;
            Ok::<_, anyhow::Error>(
                missing.done
                    && missing.change.is_none()
                    && missing.said.as_deref() == Some("Nothing to do.")
                    && empty.done
                    && empty.change.is_none()
                    && empty.said.as_deref() == Some("Nothing at all.")
                    && audit_before == audit_after
                    && records_before == records_after,
            )
        }),
    );

    checks.result(
        "an ask entry reads its kind as a field kind and link and an unknown kind as text",
        db.block_on(async {
            let Some(sheet) = db.sheet("more", "1").await? else {
                return Ok(false);
            };
            let Some(kinds) = sheet.actions.iter().find(|action| action.act == "kinds") else {
                return Ok(false);
            };
            Ok::<_, anyhow::Error>(
                kinds.ask.len() == 4
                    && kinds.ask[0].kind == FieldKind::Date
                    && kinds.ask[1].kind == FieldKind::Text
                    && kinds.ask[2].kind == FieldKind::Text
                    && kinds.ask[3].kind == FieldKind::Text,
            )
        }),
    );

    checks.result(
        "an action on a page gets a NULL key and only the input its ask declares",
        db.block_on(async {
            let done = db
                .act(
                    page_origin.clone(),
                    "page_note".to_string(),
                    json(r#"{"tag":"hello","extra":"ignored"}"#),
                )
                .await?;
            let note: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            let change = done.change.unwrap_or(0);
            let back = if change != 0 {
                db.undo_change(change).await?
            } else {
                return Ok(false);
            };
            let restored: String = sqlx::query_scalar("SELECT note FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                done.done
                    && done.said.as_deref() == Some("Page note.")
                    && change != 0
                    && note == "key=null;tag=hello"
                    && back.done
                    && restored == "two",
            )
        }),
    );

    checks.result(
        "a card's move on a board is done and can be taken back",
        db.block_on(async {
            let moved = db
                .change(
                    page_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"status":"Done"}}]"#,
                    ),
                )
                .await?;
            let status: String = sqlx::query_scalar("SELECT status FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let change = moved.change.unwrap_or(0);
            let back = if change != 0 {
                db.undo_change(change).await?
            } else {
                return Ok(false);
            };
            let restored: String = sqlx::query_scalar("SELECT status FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                moved.done && change != 0 && status == "Done" && back.done && restored == "Open",
            )
        }),
    );

    checks.result(
        "a move from a page that is not exactly a card's move is refused and changes nothing",
        db.block_on(async {
            let sentence = Some("That cannot be changed by hand.");
            let bad_value = db
                .change(
                    page_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"status":"Archived"}}]"#,
                    ),
                )
                .await?;
            let bad_row = db
                .change(
                    page_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":99},"set":{"status":"Done"}}]"#,
                    ),
                )
                .await?;
            let other_column = db
                .change(
                    page_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"status":"Done","note":"moved"}}]"#,
                    ),
                )
                .await?;
            let wrong_column = db
                .change(
                    page_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"title":"Changed"}}]"#,
                    ),
                )
                .await?;
            let insert = db
                .change(
                    page_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"New","status":"Done"}}]"#,
                    ),
                )
                .await?;
            let delete = db
                .change(
                    page_origin.clone(),
                    changes(r#"[{"op":"delete","table":"tasks","key":{"id":1}}]"#),
                )
                .await?;
            let status: String = sqlx::query_scalar("SELECT status FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !bad_value.done
                    && !bad_row.done
                    && !other_column.done
                    && !wrong_column.done
                    && !insert.done
                    && !delete.done
                    && bad_value.refusal.as_deref() == sentence
                    && bad_row.refusal.as_deref() == sentence
                    && other_column.refusal.as_deref() == sentence
                    && wrong_column.refusal.as_deref() == sentence
                    && insert.refusal.as_deref() == sentence
                    && delete.refusal.as_deref() == sentence
                    && status == "Open"
                    && count == 3,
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
    Ok(())
}

async fn hand_change_records(db: &Database) -> anyhow::Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM blank_core.hand_changes")
            .fetch_one(db.core())
            .await?,
    )
}

fn json(text: &str) -> Json {
    parse_json(text).expect("the test's own JSON reads")
}

fn changes(text: &str) -> Vec<Json> {
    match json(text) {
        Json::Array(items) => items,
        _ => panic!("the test's changes must be a list"),
    }
}

const SETUP: &str = r#"
CREATE TABLE org.tasks (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL,
    status text NOT NULL DEFAULT 'Open',
    score integer CHECK (score >= 0),
    note text
);
INSERT INTO org.tasks (title, status, score, note) VALUES
    ('First task', 'Open', 5, 'one'),
    ('Second task', 'Open', 1, 'two'),
    ('Third task', 'Done', 2, 'three');
CREATE TABLE org.marks (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    label text NOT NULL
);
INSERT INTO org.marks (label) VALUES ('before');
CREATE VIEW org.tasks_list AS
    SELECT t.id AS "Id", t.title AS "Title", t.status AS "Status", t.note AS "Note"
      FROM org.tasks t ORDER BY t.id;
COMMENT ON VIEW org.tasks_list IS '{"list": {"name": "Tasks", "order": 1}}';

CREATE FUNCTION org.guard_task() RETURNS trigger LANGUAGE plpgsql AS $f$
BEGIN
    IF NEW.title = 'Locked' THEN
        RAISE EXCEPTION 'This task is locked.';
    END IF;
    RETURN NEW;
END $f$;
CREATE TRIGGER tasks_guard BEFORE UPDATE ON org.tasks
    FOR EACH ROW EXECUTE FUNCTION org.guard_task();

CREATE FUNCTION org.act_echo(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(
            jsonb_build_object('op', 'update', 'table', 'tasks',
                'key', jsonb_build_object('id', 1),
                'set', jsonb_build_object('note',
                    'key=' || coalesce(key, 'null') ||
                    ';note=' || coalesce(input->>'note', '') ||
                    ';extra=' || (input ? 'extra')::text))),
        'said', 'Echo done.');
END $f$;

CREATE FUNCTION org.act_mark(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(
            jsonb_build_object('op', 'update', 'table', 'marks',
                'key', jsonb_build_object('id', 1),
                'set', jsonb_build_object('label', coalesce(input->>'label', '')))),
        'said', 'Marked.');
END $f$;

CREATE FUNCTION org.act_both(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(
            jsonb_build_object('op', 'update', 'table', 'tasks',
                'key', jsonb_build_object('id', 2),
                'set', jsonb_build_object('note', 'both task')),
            jsonb_build_object('op', 'insert', 'table', 'marks',
                'row', jsonb_build_object('label', 'both mark'))),
        'said', 'Both done.');
END $f$;

CREATE FUNCTION org.act_need(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RAISE EXCEPTION 'The needed action was called.';
END $f$;

CREATE FUNCTION org.act_refuse(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object('refused', 'This invoice is already paid.');
END $f$;

CREATE FUNCTION org.act_break_check(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(
            jsonb_build_object('op', 'update', 'table', 'tasks',
                'key', jsonb_build_object('id', 1),
                'set', jsonb_build_object('score', -1))));
END $f$;

CREATE FUNCTION org.act_lock(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(
            jsonb_build_object('op', 'update', 'table', 'tasks',
                'key', jsonb_build_object('id', 1),
                'set', jsonb_build_object('title', 'Locked'))));
END $f$;

CREATE FUNCTION org.act_fail(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    PERFORM 1 / 0;
    RETURN NULL;
END $f$;

CREATE FUNCTION org.act_weird(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object('something', 'else');
END $f$;

CREATE FUNCTION org.act_nothing(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object('said', 'Nothing to do.');
END $f$;

CREATE FUNCTION org.act_empty(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object('changes', '[]'::jsonb, 'said', 'Nothing at all.');
END $f$;

CREATE FUNCTION org.act_too_many(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', (SELECT jsonb_agg(jsonb_build_object('op', 'update', 'table', 'tasks',
                    'key', jsonb_build_object('id', 1),
                    'set', jsonb_build_object('note', 'many')))
                  FROM generate_series(1, 201)));
END $f$;

CREATE FUNCTION org.act_hidden(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RAISE EXCEPTION 'The hidden action was called.';
END $f$;

CREATE FUNCTION org.act_page_note(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(
            jsonb_build_object('op', 'update', 'table', 'tasks',
                'key', jsonb_build_object('id', 2),
                'set', jsonb_build_object('note',
                    'key=' || coalesce(key, 'null') ||
                    ';tag=' || coalesce(input->>'tag', '')))),
        'said', 'Page note.');
END $f$;

CREATE FUNCTION org.sheet_task(key text) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
DECLARE
    t org.tasks;
BEGIN
    SELECT * INTO t FROM org.tasks WHERE id::text = key;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    RETURN jsonb_build_object(
        'title', t.title,
        'sub', 'Task',
        'row', jsonb_build_object('table', 'tasks', 'key', jsonb_build_object('id', t.id)),
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Title', 'value', t.title, 'edit', 'title')),
        'actions', jsonb_build_array(
            jsonb_build_object('label', 'Echo', 'act', 'echo',
                'ask', jsonb_build_array(
                    jsonb_build_object('name', 'note', 'label', 'Note', 'kind', 'text'))),
            jsonb_build_object('label', 'Mark', 'act', 'mark',
                'ask', jsonb_build_array(
                    jsonb_build_object('name', 'label', 'label', 'Label', 'kind', 'text',
                                       'required', true))),
            jsonb_build_object('label', 'Both', 'act', 'both'),
            jsonb_build_object('label', 'Need', 'act', 'need',
                'ask', jsonb_build_array(
                    jsonb_build_object('name', 'needed', 'label', 'Needed', 'kind', 'text',
                                       'required', true))),
            jsonb_build_object('label', 'Refuse', 'act', 'refuse')));
END $f$;

CREATE FUNCTION org.sheet_errors(key text) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'title', 'Errors',
        'sub', 'Task',
        'row', jsonb_build_object('table', 'tasks', 'key', jsonb_build_object('id', 1)),
        'actions', jsonb_build_array(
            jsonb_build_object('label', 'Break check', 'act', 'break_check'),
            jsonb_build_object('label', 'Lock', 'act', 'lock'),
            jsonb_build_object('label', 'Fail', 'act', 'fail'),
            jsonb_build_object('label', 'Weird', 'act', 'weird'),
            jsonb_build_object('label', 'Nothing', 'act', 'nothing'),
            jsonb_build_object('label', 'Empty', 'act', 'empty')));
END $f$;

CREATE FUNCTION org.sheet_more(key text) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RETURN jsonb_build_object(
        'title', 'More',
        'sub', 'Task',
        'row', jsonb_build_object('table', 'tasks', 'key', jsonb_build_object('id', 1)),
        'actions', jsonb_build_array(
            jsonb_build_object('label', 'Too many', 'act', 'too_many'),
            jsonb_build_object('label', 'Ghost', 'act', 'ghost'),
            jsonb_build_object('label', 'Kinds', 'act', 'kinds',
                'ask', jsonb_build_array(
                    jsonb_build_object('name', 'd', 'label', 'D', 'kind', 'date'),
                    jsonb_build_object('name', 'l', 'label', 'L', 'kind', 'link'),
                    jsonb_build_object('name', 'u', 'label', 'U', 'kind', 'nonsense'),
                    jsonb_build_object('name', 't', 'label', 'T')))));
END $f$;

CREATE FUNCTION org.page_home() RETURNS jsonb
LANGUAGE sql STABLE AS $f$
    SELECT $json${
        "rows": [
            [{"kind": "board", "title": "Tasks",
              "columns": [
                {"name": "Open", "value": "Open", "cards": [
                  {"name": "First task", "row": {"id": 1}},
                  {"name": "Second task", "row": {"id": 2}}]},
                {"name": "Done", "value": "Done", "cards": [
                  {"name": "Third task", "row": {"id": 3}}]}],
              "move": {"table": "tasks", "column": "status"}}],
            [{"kind": "action", "label": "Page note", "act": "page_note",
              "ask": [{"name": "tag", "label": "Tag", "kind": "text"}]}]
        ]
    }$json$::jsonb
$f$;
COMMENT ON FUNCTION org.page_home() IS '{"page": {"name": "Home", "order": 1}}';
"#;

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_acts_{}_{}", std::process::id(), nanos))
}
