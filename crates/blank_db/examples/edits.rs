use blank_core::{
    FieldKind, FieldSpec, GroupAdd, HistoryWhat, HistoryWho, Json, Origin, RowRef, SheetRef,
    parse_json,
};
use blank_db::{Database, DbConfig, MigrationProposal, NewProposal, Outcome};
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
        println!("FAIL edits: {error:#}");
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

    db.block_on(async { sqlx::raw_sql(SETUP).execute(db.org()).await })?;

    let before_first: String = db.block_on(async {
        sqlx::query_scalar("SELECT to_jsonb(t)::text FROM org.tasks t WHERE t.id = 1")
            .fetch_one(db.org())
            .await
    })?;
    let before_third: String = db.block_on(async {
        sqlx::query_scalar("SELECT to_jsonb(t)::text FROM org.tasks t WHERE t.id = 3")
            .fetch_one(db.org())
            .await
    })?;

    let list_specs = db.block_on(async {
        let page = db.list_page("hand_tasks", None, 50, 0).await?;
        let edit = page.edit.clone();
        Ok::<_, anyhow::Error>((page, edit))
    })?;
    let (page, edit) = list_specs;
    let edit = edit.ok_or_else(|| anyhow::anyhow!("the list declares no edit"))?;
    let spec = |name: &str| {
        let index = page.columns.iter().position(|column| column.name == name)?;
        edit.fields.get(index).cloned().flatten()
    };
    let columns: Vec<&str> = page
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    let expected_columns = vec![
        "Title", "Notes", "Email", "Phone", "Website", "Estimate", "Progress", "Count", "Due",
        "Remind", "Done", "Priority", "Grade", "Project", "Owner", "Score", "Slug", "Status",
        "Extra", "Doubled", "Id",
    ];
    let specs_ok = edit.table == "tasks"
        && edit.can_add
        && edit.can_delete
        && columns == expected_columns
        && edit.fields.len() == expected_columns.len()
        && spec("Title") == Some(expected("title", FieldKind::Text, true, &[]))
        && spec("Notes") == Some(expected("notes", FieldKind::LongText, false, &[]))
        && spec("Email") == Some(expected("email", FieldKind::Email, false, &[]))
        && spec("Phone") == Some(expected("phone", FieldKind::Phone, false, &[]))
        && spec("Website") == Some(expected("website", FieldKind::Web, false, &[]))
        && spec("Estimate") == Some(expected("estimate", FieldKind::Money, false, &[]))
        && spec("Progress") == Some(expected("progress", FieldKind::Percent, false, &[]))
        && spec("Count") == Some(expected("count", FieldKind::Number, false, &[]))
        && spec("Due") == Some(expected("due_on", FieldKind::Date, false, &[]))
        && spec("Remind") == Some(expected("remind_at", FieldKind::Moment, false, &[]))
        && spec("Done") == Some(expected("done", FieldKind::Flag, false, &[]))
        && spec("Priority")
            == Some(expected(
                "priority",
                FieldKind::Choice,
                false,
                &["Low", "Medium", "High"],
            ))
        && spec("Grade")
            == Some(expected(
                "grade",
                FieldKind::Choice,
                false,
                &["Large", "Small"],
            ))
        && spec("Project") == Some(expected("project_id", FieldKind::Link, false, &[]))
        && spec("Owner") == Some(expected("owner_id", FieldKind::Link, false, &[]))
        && spec("Score") == Some(expected("score", FieldKind::Number, false, &[]))
        && spec("Slug") == Some(expected("slug", FieldKind::Text, false, &[]))
        && spec("Status")
            == Some(expected(
                "status",
                FieldKind::Choice,
                false,
                &["Open", "Closed"],
            ))
        && spec("Extra").is_none()
        && spec("Doubled").is_none()
        && spec("Id").is_none();
    checks.record(
        "a list gives each declared column its field, with every kind and its hints",
        specs_ok,
    );

    checks.result(
        "a list that declares nothing gives no edit and no row keys",
        db.block_on(async {
            let plain = db.list_page("plain_tasks", None, 50, 0).await?;
            let names: Vec<&str> = plain
                .columns
                .iter()
                .map(|column| column.name.as_str())
                .collect();
            Ok::<_, anyhow::Error>(
                plain.edit.is_none()
                    && plain.row_keys.is_empty()
                    && plain.rows.len() == 3
                    && names == vec!["N", "Title"],
            )
        }),
    );

    checks.result(
        "a wrong declaration declares nothing and the list still opens",
        db.block_on(async {
            let bad = db.list_page("bad_tasks", None, 50, 0).await?;
            let names: Vec<&str> = bad
                .columns
                .iter()
                .map(|column| column.name.as_str())
                .collect();
            Ok::<_, anyhow::Error>(
                bad.edit.is_none()
                    && bad.row_keys.is_empty()
                    && bad.rows.len() == 3
                    && names == vec!["id", "Title"],
            )
        }),
    );

    checks.result(
        "row keys hold each row's key and a column only named as the key is hidden",
        db.block_on(async {
            let page = db.list_page("hand_tasks", None, 50, 0).await?;
            let keys = vec![
                json(r#"{"id": 1}"#),
                json(r#"{"id": 2}"#),
                json(r#"{"id": 3}"#),
            ];
            Ok::<_, anyhow::Error>(
                !page
                    .columns
                    .iter()
                    .any(|column| column.name == "task_id" || column.name == "id")
                    && page.row_keys == keys
                    && page.row_keys.len() == page.rows.len(),
            )
        }),
    );

    checks.result(
        "a sheet gives its row and each declared field its field",
        db.block_on(async {
            let Some(sheet) = db.sheet("task", "1").await? else {
                return Ok(false);
            };
            let labels: Vec<&str> = sheet
                .fields
                .iter()
                .map(|field| field.label.as_str())
                .collect();
            let field = |label: &str| sheet.fields.iter().find(|field| field.label == label);
            Ok::<_, anyhow::Error>(
                sheet.row
                    == Some(RowRef {
                        table: "tasks".to_string(),
                        key: json(r#"{"id": 1}"#),
                    })
                    && labels == vec!["Title", "Priority", "Due", "Project", "Notes"]
                    && field("Title").and_then(|field| field.edit.clone())
                        == Some(expected("title", FieldKind::Text, true, &[]))
                    && field("Priority").and_then(|field| field.edit.clone())
                        == Some(expected(
                            "priority",
                            FieldKind::Choice,
                            false,
                            &["Low", "Medium", "High"],
                        ))
                    && field("Due").and_then(|field| field.edit.clone())
                        == Some(expected("due_on", FieldKind::Date, false, &[]))
                    && field("Project").and_then(|field| field.edit.clone())
                        == Some(expected("project_id", FieldKind::Link, false, &[]))
                    && field("Notes").is_some_and(|field| {
                        field.value.is_empty()
                            && field.edit
                                == Some(expected("notes", FieldKind::LongText, false, &[]))
                    }),
            )
        }),
    );

    let list_origin = Origin::List {
        list: "hand_tasks".to_string(),
    };
    let sheet_origin = Origin::Sheet {
        at: SheetRef {
            kind: "task".to_string(),
            key: "1".to_string(),
        },
    };

    checks.result(
        "row gives the declared columns' stored values and none for a missing row",
        db.block_on(async {
            let row = RowRef {
                table: "tasks".to_string(),
                key: json(r#"{"id": 1}"#),
            };
            let Some(values) = db.row(list_origin.clone(), row.clone()).await? else {
                return Ok(false);
            };
            let Some(object) = values.as_object() else {
                return Ok(false);
            };
            let missing = RowRef {
                table: "tasks".to_string(),
                key: json(r#"{"id": 999}"#),
            };
            let absent = db.row(list_origin.clone(), missing).await?;
            let from_sheet = db.row(sheet_origin.clone(), row).await?;
            Ok::<_, anyhow::Error>(
                object.get("title").and_then(Json::as_str) == Some("First task")
                    && object.get("due_on").and_then(Json::as_str) == Some("2026-12-24")
                    && object.get("estimate").and_then(Json::as_f64) == Some(6500.0)
                    && object.get("progress").and_then(Json::as_f64) == Some(15.0)
                    && object.get("priority").and_then(Json::as_str) == Some("High")
                    && object.get("project_id").and_then(Json::as_i64) == Some(1)
                    && object.get("done").and_then(Json::as_bool) == Some(true)
                    && object.get("status").and_then(Json::as_str) == Some("Open")
                    && !object.contains_key("id")
                    && !object.contains_key("task_id")
                    && !object.contains_key("internal_note")
                    && absent.is_none()
                    && from_sheet
                        .as_ref()
                        .and_then(|values| values.get("title"))
                        .and_then(Json::as_str)
                        == Some("First task"),
            )
        }),
    );

    checks.result(
        "options answer by label, filter without regard to capitals and say when there are more",
        db.block_on(async {
            let first = db
                .options(
                    list_origin.clone(),
                    "tasks".to_string(),
                    "project_id".to_string(),
                    None,
                    2,
                )
                .await?;
            let labels: Vec<&str> = first
                .options
                .iter()
                .map(|choice| choice.label.as_str())
                .collect();
            let searched = db
                .options(
                    list_origin.clone(),
                    "tasks".to_string(),
                    "project_id".to_string(),
                    Some("BETA".to_string()),
                    10,
                )
                .await?;
            let own = db
                .options(
                    list_origin.clone(),
                    "tasks".to_string(),
                    "owner_id".to_string(),
                    None,
                    10,
                )
                .await?;
            let own_labels: Vec<&str> = own
                .options
                .iter()
                .map(|choice| choice.label.as_str())
                .collect();
            Ok::<_, anyhow::Error>(
                labels == vec!["Alpha project", "Beta project"]
                    && first.more
                    && first.options.len() == 2
                    && searched.options.len() == 1
                    && searched.options[0].label == "Beta project"
                    && searched.options[0].key == json("2")
                    && !searched.more
                    && own_labels == vec!["PRJ-A", "PRJ-B", "PRJ-C", "PRJ-D"]
                    && !own.more,
            )
        }),
    );

    let mut edit_id = 0i64;
    let mut add_id = 0i64;
    let mut delete_id = 0i64;

    checks.result(
        "an edit, an add and a delete from a list are done and audited to admin",
        db.block_on(async {
            let edit = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},
                            "set":{"title":"Edited task","progress":25,"priority":"Medium","project_id":2,"due_on":"2026-12-25"}}]"#,
                    ),
                )
                .await?;
            edit_id = edit.change.unwrap_or(0);
            let add = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks",
                            "row":{"title":"Added task","priority":"Low","due_on":"2027-01-02"}}]"#,
                    ),
                )
                .await?;
            add_id = add.change.unwrap_or(0);
            let delete = db
                .change(
                    list_origin.clone(),
                    changes(r#"[{"op":"delete","table":"tasks","key":{"id":3}}]"#),
                )
                .await?;
            delete_id = delete.change.unwrap_or(0);
            let title: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let added: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM org.tasks WHERE title = 'Added task')",
            )
            .fetch_one(db.org())
            .await?;
            let count: i64 =
                sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                    .fetch_one(db.org())
                    .await?;
            let audit = db.audit_log().await?;
            let audited = [edit_id, add_id, delete_id].iter().all(|id| {
                audit.iter().any(|entry| {
                    entry.actor == "admin" && entry.subject == format!("change:{id}")
                })
            });
            Ok::<_, anyhow::Error>(
                edit.done
                    && add.done
                    && delete.done
                    && edit_id != 0
                    && add_id != 0
                    && delete_id != 0
                    && title == "Edited task"
                    && added
                    && count == 3
                    && audited,
            )
        }),
    );

    checks.result(
        "undo puts the edit, the add and the delete back exactly",
        db.block_on(async {
            let undo_edit = db.undo_change(edit_id).await?;
            let undo_add = db.undo_change(add_id).await?;
            let undo_delete = db.undo_change(delete_id).await?;
            let after_first: String =
                sqlx::query_scalar("SELECT to_jsonb(t)::text FROM org.tasks t WHERE t.id = 1")
                    .fetch_one(db.org())
                    .await?;
            let after_third: String =
                sqlx::query_scalar("SELECT to_jsonb(t)::text FROM org.tasks t WHERE t.id = 3")
                    .fetch_one(db.org())
                    .await?;
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                undo_edit.done
                    && undo_add.done
                    && undo_delete.done
                    && after_first == before_first
                    && after_third == before_third
                    && count == 3,
            )
        }),
    );

    checks.result(
        "a second undo of the same change is refused with its sentence",
        db.block_on(async {
            let again = db.undo_change(edit_id).await?;
            Ok::<_, anyhow::Error>(
                !again.done && again.refusal.as_deref() == Some("There is nothing to take back."),
            )
        }),
    );

    checks.result(
        "an edit from a sheet is done and a change to another row is refused",
        db.block_on(async {
            let edited = db
                .change(
                    sheet_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"title":"Sheet title"}}]"#,
                    ),
                )
                .await?;
            let other = db
                .change(
                    sheet_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"title":"Wrong row"}}]"#,
                    ),
                )
                .await?;
            let title_one: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let title_two: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 2")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                edited.done
                    && title_one == "Sheet title"
                    && !other.done
                    && other.refusal.as_deref() == Some("That cannot be changed by hand.")
                    && title_two == "Second task",
            )
        }),
    );

    let grouped_origin = Origin::Sheet {
        at: SheetRef {
            kind: "grouped".to_string(),
            key: "1".to_string(),
        },
    };

    checks.result(
        "a group keeps its add only for a list that can be added to",
        db.block_on(async {
            let Some(sheet) = db.sheet("grouped", "1").await? else {
                return Ok(false);
            };
            let adds: Vec<Option<GroupAdd>> = sheet.groups.iter().map(|g| g.add.clone()).collect();
            Ok::<_, anyhow::Error>(
                adds == vec![
                    Some(GroupAdd {
                        list: "hand_tasks".to_string(),
                        set: json(r#"{"project_id": 1}"#),
                    }),
                    None,
                    None,
                    None,
                ],
            )
        }),
    );

    checks.result(
        "a row can be added from a sheet's group and is undone with undo_change",
        db.block_on(async {
            let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            let added = db
                .change(
                    grouped_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"Added from a project","notes":"On the sheet","project_id":1}}]"#,
                    ),
                )
                .await?;
            let change = added.change.unwrap_or(0);
            let row: Option<(i64, String)> = sqlx::query_as(
                "SELECT project_id, notes FROM org.tasks WHERE title = 'Added from a project'",
            )
            .fetch_optional(db.org())
            .await?;
            let count_during: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            let back = if change != 0 {
                db.undo_change(change).await?
            } else {
                return Ok(false);
            };
            let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                added.done
                    && row == Some((1, "On the sheet".to_string()))
                    && count_during == count_before + 1
                    && back.done
                    && count_after == count_before,
            )
        }),
    );

    checks.result(
        "an insert from a sheet's group with another set value is refused and nothing changes",
        db.block_on(async {
            let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            let refused = db
                .change(
                    grouped_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"Wrong project","project_id":2}}]"#,
                    ),
                )
                .await?;
            let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref() == Some("That cannot be changed by hand.")
                    && count_after == count_before,
            )
        }),
    );

    checks.result(
        "an insert from a sheet's group with an undeclared column is refused",
        db.block_on(async {
            let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            let refused = db
                .change(
                    grouped_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"Extra column","project_id":1,"internal_note":"not declared"}}]"#,
                    ),
                )
                .await?;
            let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref() == Some("That cannot be changed by hand.")
                    && count_after == count_before,
            )
        }),
    );

    checks.result(
        "an insert into a table from a sheet without such a group is refused",
        db.block_on(async {
            let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            let refused = db
                .change(
                    sheet_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"No group offers it","project_id":1}}]"#,
                    ),
                )
                .await?;
            let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref() == Some("That cannot be changed by hand.")
                    && count_after == count_before,
            )
        }),
    );

    checks.result(
        "a rule of the table still gives its sentence for a row added from a sheet's group",
        db.block_on(async {
            let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            let refused = db
                .change(
                    grouped_origin.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"Forbidden title","project_id":1}}]"#,
                    ),
                )
                .await?;
            let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref() == Some("This task is locked.")
                    && count_after == count_before,
            )
        }),
    );

    checks.result(
        "a sheet whose function raises is refused in plain words",
        db.block_on(async {
            let broken = Origin::Sheet {
                at: SheetRef {
                    kind: "broken".to_string(),
                    key: "1".to_string(),
                },
            };
            let refused = db
                .change(
                    broken,
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"title":"Nope"}}]"#,
                    ),
                )
                .await?;
            let title: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref()
                        == Some("This could not be saved, and nothing was changed.")
                    && title != "Nope",
            )
        }),
    );

    let mut first_newer = 0i64;
    checks.result(
        "an undo after a newer change is refused and the newer value stays",
        db.block_on(async {
            let first = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"title":"Newer one"}}]"#,
                    ),
                )
                .await?;
            first_newer = first.change.unwrap_or(0);
            let second = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"title":"Newer two"}}]"#,
                    ),
                )
                .await?;
            let back = db.undo_change(first_newer).await?;
            let title: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 2")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                first.done
                    && second.done
                    && !back.done
                    && back.refusal.as_deref()
                        == Some("This was changed again since, so it cannot be taken back.")
                    && title == "Newer two",
            )
        }),
    );

    checks.result(
        "undeclared columns and tables, and a disabled add or delete, are refused",
        db.block_on(async {
            let no_change = Origin::List {
                list: "no_add_delete".to_string(),
            };
            let column = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"internal_note":"changed"}}]"#,
                    ),
                )
                .await?;
            let table = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"projects","key":{"id":1},"set":{"name":"Hacked"}}]"#,
                    ),
                )
                .await?;
            let add = db
                .change(
                    no_change.clone(),
                    changes(
                        r#"[{"op":"insert","table":"tasks","row":{"title":"Not allowed"}}]"#,
                    ),
                )
                .await?;
            let delete = db
                .change(
                    no_change,
                    changes(r#"[{"op":"delete","table":"tasks","key":{"id":2}}]"#),
                )
                .await?;
            let hidden: String = sqlx::query_scalar(
                "SELECT internal_note FROM org.tasks WHERE id = 2",
            )
            .fetch_one(db.org())
            .await?;
            let project: String =
                sqlx::query_scalar("SELECT name FROM org.projects WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let count: i64 =
                sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                    .fetch_one(db.org())
                    .await?;
            let sentence = Some("That cannot be changed by hand.");
            Ok::<_, anyhow::Error>(
                !column.done
                    && !table.done
                    && !add.done
                    && !delete.done
                    && column.refusal.as_deref() == sentence
                    && table.refusal.as_deref() == sentence
                    && add.refusal.as_deref() == sentence
                    && delete.refusal.as_deref() == sentence
                    && hidden == "hidden two"
                    && project == "Alpha project"
                    && count == 3,
            )
        }),
    );

    checks.result(
        "a generated column, a jsonb column and an identity column are refused by hand",
        db.block_on(async {
            let generated = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"doubled":99}}]"#,
                    ),
                )
                .await?;
            let json = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"extra":{"a":1}}}]"#,
                    ),
                )
                .await?;
            let identity = db
                .change(
                    list_origin.clone(),
                    changes(r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"id":99}}]"#),
                )
                .await?;
            let id: i64 = sqlx::query_scalar("SELECT id FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let doubled: Option<i32> =
                sqlx::query_scalar("SELECT doubled FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let extra: Option<String> =
                sqlx::query_scalar("SELECT extra::text FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let sentence = Some("That cannot be changed by hand.");
            Ok::<_, anyhow::Error>(
                !generated.done
                    && !json.done
                    && !identity.done
                    && generated.refusal.as_deref() == sentence
                    && json.refusal.as_deref() == sentence
                    && identity.refusal.as_deref() == sentence
                    && id == 1
                    && doubled == Some(6)
                    && extra.is_none(),
            )
        }),
    );

    checks.result(
        "a value outside a column's declared choices is refused and one inside is saved",
        db.block_on(async {
            let outside = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"status":"Maybe"}}]"#,
                    ),
                )
                .await?;
            let after_outside: String =
                sqlx::query_scalar("SELECT status FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let inside = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"status":"Closed"}}]"#,
                    ),
                )
                .await?;
            let after_inside: String =
                sqlx::query_scalar("SELECT status FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                !outside.done
                    && outside.refusal.as_deref()
                        == Some("That value is not allowed here. Nothing was saved.")
                    && after_outside == "Open"
                    && inside.done
                    && after_inside == "Closed",
            )
        }),
    );

    checks.result(
        "a delete of a row a child points at is refused even when the child would cascade or lose its link",
        db.block_on(async {
            let project_origin = Origin::List {
                list: "hand_projects".to_string(),
            };
            let cascade = db
                .change(
                    project_origin.clone(),
                    changes(r#"[{"op":"delete","table":"projects","key":{"id":3}}]"#),
                )
                .await?;
            let set_null = db
                .change(
                    project_origin,
                    changes(r#"[{"op":"delete","table":"projects","key":{"id":4}}]"#),
                )
                .await?;
            let project_three: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM org.projects WHERE id = 3)",
            )
            .fetch_one(db.org())
            .await?;
            let child: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM org.project_notes WHERE project_id = 3)",
            )
            .fetch_one(db.org())
            .await?;
            let project_four: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM org.projects WHERE id = 4)",
            )
            .fetch_one(db.org())
            .await?;
            let linked: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM org.project_links WHERE project_id = 4)",
            )
            .fetch_one(db.org())
            .await?;
            let sentence = Some("Other things still point to this, so it cannot be deleted.");
            Ok::<_, anyhow::Error>(
                !cascade.done
                    && cascade.refusal.as_deref() == sentence
                    && !set_null.done
                    && set_null.refusal.as_deref() == sentence
                    && project_three
                    && child
                    && project_four
                    && linked,
            )
        }),
    );

    checks.result(
        "a check, a missing value, a duplicate and a missing link each give their sentence",
        db.block_on(async {
            let project_origin = Origin::List {
                list: "hand_projects".to_string(),
            };
            let check = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"score":-1}}]"#,
                    ),
                )
                .await?;
            let missing = db
                .change(
                    list_origin.clone(),
                    changes(r#"[{"op":"insert","table":"tasks","row":{"priority":"Low"}}]"#),
                )
                .await?;
            let duplicate = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"slug":"first"}}]"#,
                    ),
                )
                .await?;
            let link = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"project_id":9999}}]"#,
                    ),
                )
                .await?;
            let referenced = db
                .change(
                    project_origin,
                    changes(r#"[{"op":"delete","table":"projects","key":{"id":1}}]"#),
                )
                .await?;
            let score: i32 = sqlx::query_scalar("SELECT score FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let slug: String = sqlx::query_scalar("SELECT slug FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            let project_id: i64 =
                sqlx::query_scalar("SELECT project_id FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let project: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM org.projects WHERE id = 1)",
            )
            .fetch_one(db.org())
            .await?;
            let count: i64 =
                sqlx::query_scalar("SELECT count(*) FROM org.tasks")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                !check.done
                    && check.refusal.as_deref()
                        == Some("That value is not allowed here. Nothing was saved.")
                    && !missing.done
                    && missing.refusal.as_deref()
                        == Some("A value that is needed was left empty. Nothing was saved.")
                    && !duplicate.done
                    && duplicate.refusal.as_deref()
                        == Some("Another row already has that value. Nothing was saved.")
                    && !link.done
                    && link.refusal.as_deref()
                        == Some("The thing it points to is no longer there. Nothing was saved.")
                    && !referenced.done
                    && referenced.refusal.as_deref()
                        == Some("Other things still point to this, so it cannot be deleted.")
                    && score == 5
                    && slug == "second"
                    && project_id == 1
                    && project
                    && count == 3,
            )
        }),
    );

    checks.result(
        "a message raised by a trigger of the workspace reaches the person as it is",
        db.block_on(async {
            let blocked = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"title":"Forbidden title"}}]"#,
                    ),
                )
                .await?;
            let title: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                !blocked.done
                    && blocked.refusal.as_deref() == Some("This task is locked.")
                    && title == "Sheet title",
            )
        }),
    );

    checks.result(
        "two changes in one call are applied both or neither",
        db.block_on(async {
            let half = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"title":"Half done"}},
                            {"op":"update","table":"tasks","key":{"id":1},"set":{"score":-5}}]"#,
                    ),
                )
                .await?;
            let after_half: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            let both = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":1},"set":{"title":"Together one"}},
                            {"op":"update","table":"tasks","key":{"id":2},"set":{"title":"Together two"}}]"#,
                    ),
                )
                .await?;
            let one: String = sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 1")
                .fetch_one(db.org())
                .await?;
            let two: String = sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !half.done
                    && after_half == "Sheet title"
                    && both.done
                    && one == "Together one"
                    && two == "Together two",
            )
        }),
    );

    checks.result(
        "an error from a deferred constraint is a refusal with its sentence and nothing is changed",
        db.block_on(async {
            let refused = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"title":"Together one"}}]"#,
                    ),
                )
                .await?;
            let title: String = sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref()
                        == Some("Another row already has that value. Nothing was saved.")
                    && title == "Together two",
            )
        }),
    );

    checks.result(
        "an error from a deferred constraint on an undo is a refusal with its sentence",
        db.block_on(async {
            let first = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":3},"set":{"title":"Moved"}}]"#,
                    ),
                )
                .await?;
            let second = db
                .change(
                    list_origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"tasks","key":{"id":2},"set":{"title":"Third task"}}]"#,
                    ),
                )
                .await?;
            let back = db.undo_change(first.change.unwrap_or(0)).await?;
            let third_title: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 3")
                    .fetch_one(db.org())
                    .await?;
            let second_title: String =
                sqlx::query_scalar("SELECT title FROM org.tasks WHERE id = 2")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                first.done
                    && second.done
                    && !back.done
                    && back.refusal.as_deref()
                        == Some("This could not be taken back, and nothing was changed.")
                    && third_title == "Moved"
                    && second_title == "Third task",
            )
        }),
    );

    let mut hand_row = 0i64;
    checks.result(
        "a row nothing has happened to gives no history entries and more is false",
        db.block_on(async {
            hand_row = sqlx::query_scalar(
                "INSERT INTO org.tasks (title, priority) VALUES ('History hand', 'Medium') RETURNING id",
            )
            .fetch_one(db.org())
            .await?;
            let history =
                history_of(&db, "task_any", &hand_row.to_string(), "tasks", task_key(hand_row), 20, 0)
                    .await?;
            Ok::<_, anyhow::Error>(history.entries.is_empty() && !history.more)
        }),
    );

    checks.result(
        "a hand edit of a declared column writes one line and its undo writes one more, the other way round",
        db.block_on(async {
            let sheet_origin = sheet_task_any(hand_row);
            let edited = db
                .change(
                    sheet_origin,
                    changes(&format!(
                        r#"[{{"op":"update","table":"tasks","key":{{"id":{hand_row}}},"set":{{"title":"History edited"}}}}]"#
                    )),
                )
                .await?;
            let kept =
                history_of(&db, "task_any", &hand_row.to_string(), "tasks", task_key(hand_row), 20, 0)
                    .await?;
            let change_id = edited.change.unwrap_or(0);
            let undone = db.undo_change(change_id).await?;
            let taken_back =
                history_of(&db, "task_any", &hand_row.to_string(), "tasks", task_key(hand_row), 20, 0)
                    .await?;
            let first = kept.entries.first();
            let second = taken_back.entries.first();
            Ok::<_, anyhow::Error>(
                edited.done
                    && kept.entries.len() == 1
                    && first.is_some_and(|entry| {
                        entry.who == HistoryWho::You
                            && entry.what == HistoryWhat::Changed
                            && entry.others == 0
                            && entry.changes.len() == 1
                            && entry.changes[0].label == "Title"
                            && entry.changes[0].before == "History hand"
                            && entry.changes[0].after == "History edited"
                    })
                    && undone.done
                    && change_id != 0
                    && taken_back.entries.len() == 2
                    && second.is_some_and(|entry| {
                        entry.who == HistoryWho::Undo
                            && entry.what == HistoryWhat::Changed
                            && entry.changes.len() == 1
                            && entry.changes[0].label == "Title"
                            && entry.changes[0].before == "History edited"
                            && entry.changes[0].after == "History hand"
                    }),
            )
        }),
    );

    let mut format_row = 0i64;
    checks.result(
        "a day, a moment, a number, a flag and a link come back ready to read",
        db.block_on(async {
            format_row = sqlx::query_scalar(
                "INSERT INTO org.tasks (title, count, done, project_id, priority) \
                 VALUES ('Format row', 0, false, 1, 'Medium') RETURNING id",
            )
            .fetch_one(db.org())
            .await?;
            let edited = db
                .change(
                    sheet_task_any(format_row),
                    changes(&format!(
                        r#"[{{"op":"update","table":"tasks","key":{{"id":{format_row}}},"set":{{"due_on":"2026-12-24","remind_at":"2026-12-19T09:12:00+00:00","count":1200,"done":true,"project_id":2}}}}]"#
                    )),
                )
                .await?;
            let expected_moment: String = sqlx::query_scalar(
                "SELECT to_char('2026-12-19T09:12:00+00:00'::timestamptz, \
                        CASE WHEN date_part('year', '2026-12-19T09:12:00+00:00'::timestamptz) = date_part('year', current_date) \
                             THEN 'Mon FMDD, FMHH12:MI am' ELSE 'Mon FMDD, YYYY' END)",
            )
            .fetch_one(db.org())
            .await?;
            let history =
                history_of(&db, "task_any", &format_row.to_string(), "tasks", task_key(format_row), 20, 0)
                    .await?;
            let entry = history.entries.first();
            let value = |label: &str| {
                entry
                    .and_then(|entry| entry.changes.iter().find(|change| change.label == label))
            };
            let labels: Vec<&str> = entry
                .map(|entry| {
                    entry
                        .changes
                        .iter()
                        .map(|change| change.label.as_str())
                        .collect()
                })
                .unwrap_or_default();
            Ok::<_, anyhow::Error>(
                edited.done
                    && labels == vec!["Due", "Remind", "Project", "Done", "Count"]
                    && value("Due").is_some_and(|change| {
                        change.before.is_empty() && change.after == "Dec 24"
                    })
                    && value("Remind").is_some_and(|change| {
                        change.before.is_empty() && change.after == expected_moment
                    })
                    && value("Project").is_some_and(|change| {
                        change.before == "Alpha project" && change.after == "Beta project"
                    })
                    && value("Done").is_some_and(|change| {
                        change.before == "No" && change.after == "Yes"
                    })
                    && value("Count").is_some_and(|change| {
                        change.before == "0" && change.after == "1,200"
                    }),
            )
        }),
    );

    checks.result(
        "a link whose row is gone comes back as its stored key",
        db.block_on(async {
            let project_id: i64 = sqlx::query_scalar(
                "INSERT INTO org.projects (code, name) VALUES ('PRJ-HIST', 'History project') RETURNING id",
            )
            .fetch_one(db.org())
            .await?;
            let edited = db
                .change(
                    sheet_task_any(format_row),
                    changes(&format!(
                        r#"[{{"op":"update","table":"tasks","key":{{"id":{format_row}}},"set":{{"project_id":{project_id}}}}}]"#
                    )),
                )
                .await?;
            sqlx::query("UPDATE org.tasks SET project_id = NULL WHERE id = $1")
                .bind(format_row)
                .execute(db.org())
                .await?;
            sqlx::query("DELETE FROM org.projects WHERE id = $1")
                .bind(project_id)
                .execute(db.org())
                .await?;
            let history =
                history_of(&db, "task_any", &format_row.to_string(), "tasks", task_key(format_row), 20, 0)
                    .await?;
            let project = history
                .entries
                .first()
                .and_then(|entry| entry.changes.iter().find(|change| change.label == "Project"));
            Ok::<_, anyhow::Error>(
                edited.done
                    && project.is_some_and(|change| {
                        change.before == "Beta project" && change.after == project_id.to_string()
                    }),
            )
        }),
    );

    checks.result(
        "an added row gives added and deleting it gives deleted on the same key",
        db.block_on(async {
            let list_origin = Origin::List {
                list: "hand_tasks".to_string(),
            };
            let added = db
                .change(
                    list_origin.clone(),
                    changes(r#"[{"op":"insert","table":"tasks","row":{"title":"History added row","priority":"Low"}}]"#),
                )
                .await?;
            let added_row: i64 =
                sqlx::query_scalar("SELECT id FROM org.tasks WHERE title = 'History added row'")
                    .fetch_one(db.org())
                    .await?;
            let after_add =
                history_of(&db, "task_any", &added_row.to_string(), "tasks", task_key(added_row), 20, 0)
                    .await?;
            let deleted = db
                .change(
                    list_origin,
                    changes(&format!(
                        r#"[{{"op":"delete","table":"tasks","key":{{"id":{added_row}}}}}]"#
                    )),
                )
                .await?;
            let after_delete =
                history_of(&db, "task_any", &added_row.to_string(), "tasks", task_key(added_row), 20, 0)
                    .await?;
            Ok::<_, anyhow::Error>(
                added.done
                    && deleted.done
                    && after_add.entries.len() == 1
                    && after_add.entries[0].who == HistoryWho::You
                    && after_add.entries[0].what == HistoryWhat::Added
                    && after_add.entries[0].changes.is_empty()
                    && after_add.entries[0].others == 0
                    && after_delete.entries.len() == 2
                    && after_delete.entries[0].who == HistoryWho::You
                    && after_delete.entries[0].what == HistoryWhat::Deleted
                    && after_delete.entries[0].changes.is_empty()
                    && after_delete.entries[0].others == 0,
            )
        }),
    );

    checks.result(
        "approving a row from Today, taking it back and approving it again each write a line",
        db.block_on(async {
            let today_row: i64 = sqlx::query_scalar(
                "INSERT INTO org.tasks (title) VALUES ('Today before') RETURNING id",
            )
            .fetch_one(db.org())
            .await?;
            let proposal = db
                .add_proposal(
                    "owner",
                    NewProposal {
                        card: "{}".to_string(),
                        changes: format!(
                            r#"[{{"op":"update","table":"tasks","key":{{"id":{today_row}}},"set":{{"title":"Today after"}}}}]"#
                        ),
                        held: false,
                    },
                )
                .await?;
            let first = db.approve_proposal(proposal.id, "owner").await?;
            let after_first =
                history_of(&db, "task_any", &today_row.to_string(), "tasks", task_key(today_row), 20, 0)
                    .await?;
            let undone = db.undo_proposal(proposal.id, "owner").await?;
            let after_undo =
                history_of(&db, "task_any", &today_row.to_string(), "tasks", task_key(today_row), 20, 0)
                    .await?;
            let again = db.approve_proposal(proposal.id, "owner").await?;
            let after_again =
                history_of(&db, "task_any", &today_row.to_string(), "tasks", task_key(today_row), 20, 0)
                    .await?;
            Ok::<_, anyhow::Error>(
                first == Outcome::Done
                    && undone == Outcome::Done
                    && again == Outcome::Done
                    && after_first.entries.len() == 1
                    && after_first.entries[0].who == HistoryWho::Ai
                    && after_first.entries[0].what == HistoryWhat::Changed
                    && after_first.entries[0].changes.len() == 1
                    && after_first.entries[0].changes[0].label == "Title"
                    && after_first.entries[0].changes[0].before == "Today before"
                    && after_first.entries[0].changes[0].after == "Today after"
                    && after_undo.entries.len() == 2
                    && after_undo.entries[0].who == HistoryWho::Undo
                    && after_undo.entries[0].changes[0].before == "Today after"
                    && after_undo.entries[0].changes[0].after == "Today before"
                    && after_again.entries.len() == 3
                    && after_again.entries[0].who == HistoryWho::Ai
                    && after_again.entries[0].changes[0].before == "Today before"
                    && after_again.entries[0].changes[0].after == "Today after",
            )
        }),
    );

    let mut others_row = 0i64;
    checks.result(
        "a changed column the sheet does not declare is counted in others and named nowhere",
        db.block_on(async {
            others_row = sqlx::query_scalar(
                "INSERT INTO org.tasks (title) VALUES ('Others before') RETURNING id",
            )
            .fetch_one(db.org())
            .await?;
            let proposal = db
                .add_proposal(
                    "owner",
                    NewProposal {
                        card: "{}".to_string(),
                        changes: format!(
                            r#"[{{"op":"update","table":"tasks","key":{{"id":{others_row}}},"set":{{"title":"Others after","internal_note":"hidden","score":4}}}}]"#
                        ),
                        held: false,
                    },
                )
                .await?;
            let approved = db.approve_proposal(proposal.id, "owner").await?;
            let history =
                history_of(&db, "task_any", &others_row.to_string(), "tasks", task_key(others_row), 20, 0)
                    .await?;
            let entry = history.entries.first();
            Ok::<_, anyhow::Error>(
                approved == Outcome::Done
                    && entry.is_some_and(|entry| {
                        entry.others == 2
                            && entry.changes.len() == 1
                            && entry.changes[0].label == "Title"
                            && entry.changes[0].before == "Others before"
                            && entry.changes[0].after == "Others after"
                    }),
            )
        }),
    );

    checks.result(
        "a refused change leaves no history line",
        db.block_on(async {
            let before: i64 =
                sqlx::query_scalar("SELECT count(*) FROM blank_core.row_history")
                    .fetch_one(db.core())
                    .await?;
            let refused = db
                .change(
                    sheet_task_any(others_row),
                    changes(&format!(
                        r#"[{{"op":"update","table":"tasks","key":{{"id":{others_row}}},"set":{{"title":"Forbidden title"}}}}]"#
                    )),
                )
                .await?;
            let after: i64 = sqlx::query_scalar("SELECT count(*) FROM blank_core.row_history")
                .fetch_one(db.core())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref() == Some("This task is locked.")
                    && before == after,
            )
        }),
    );

    let mut many_row = 0i64;
    checks.result(
        "25 changes read as 20 with more and then 5 without",
        db.block_on(async {
            many_row = sqlx::query_scalar(
                "INSERT INTO org.tasks (title) VALUES ('Many 0') RETURNING id",
            )
            .fetch_one(db.org())
            .await?;
            for step in 1..=25 {
                let changed = db
                    .change(
                        sheet_task_any(many_row),
                        changes(&format!(
                            r#"[{{"op":"update","table":"tasks","key":{{"id":{many_row}}},"set":{{"title":"Many {step}"}}}}]"#
                        )),
                    )
                    .await?;
                if !changed.done {
                    return Ok(false);
                }
            }
            let first =
                history_of(&db, "task_any", &many_row.to_string(), "tasks", task_key(many_row), 20, 0)
                    .await?;
            let second =
                history_of(&db, "task_any", &many_row.to_string(), "tasks", task_key(many_row), 20, 20)
                    .await?;
            Ok::<_, anyhow::Error>(
                first.entries.len() == 20
                    && first.more
                    && second.entries.len() == 5
                    && !second.more
                    && first
                        .entries
                        .first()
                        .and_then(|entry| entry.changes.first())
                        .is_some_and(|change| change.after == "Many 25")
                    && second
                        .entries
                        .last()
                        .and_then(|entry| entry.changes.first())
                        .is_some_and(|change| change.before == "Many 0" && change.after == "Many 1"),
            )
        }),
    );

    checks.result(
        "asking from a list or for a row that is not that sheet's own gives no entries",
        db.block_on(async {
            let from_list = db
                .history(
                    Origin::List {
                        list: "hand_tasks".to_string(),
                    },
                    RowRef {
                        table: "tasks".to_string(),
                        key: task_key(many_row),
                    },
                    20,
                    0,
                )
                .await?;
            let other_sheet = history_of(
                &db,
                "task_any",
                &hand_row.to_string(),
                "tasks",
                task_key(2),
                20,
                0,
            )
            .await?;
            let row_two = history_of(&db, "task_any", "2", "tasks", task_key(2), 20, 0).await?;
            let string_key = history_of(
                &db,
                "task_any",
                &hand_row.to_string(),
                "tasks",
                string_task_key(hand_row),
                20,
                0,
            )
            .await?;
            let text_declared =
                history_of(&db, "task_text", "1", "tasks", task_key(1), 20, 0).await?;
            Ok::<_, anyhow::Error>(
                from_list.entries.is_empty()
                    && !from_list.more
                    && other_sheet.entries.is_empty()
                    && !other_sheet.more
                    && !row_two.entries.is_empty()
                    && string_key.entries.len() == 2
                    && !text_declared.entries.is_empty(),
            )
        }),
    );

    checks.result(
        "as org the history cannot be read, added to, changed or removed, and no free function writes a line",
        db.block_on(async {
            let before: i64 =
                sqlx::query_scalar("SELECT count(*) FROM blank_core.row_history")
                    .fetch_one(db.core())
                    .await?;
            let core_guarded = sqlx::query("UPDATE blank_core.row_history SET what = 'deleted'")
                .execute(db.core())
                .await
                .is_err()
                && sqlx::query("DELETE FROM blank_core.row_history")
                    .execute(db.core())
                    .await
                    .is_err()
                && sqlx::query("TRUNCATE blank_core.row_history")
                    .execute(db.core())
                    .await
                    .is_err();
            let org_insert = sqlx::query(
                "INSERT INTO blank_core.row_history (table_name, row_key, what, who) \
                 VALUES ('tasks', '{}'::jsonb, 'added', 'you')",
            )
            .execute(db.org())
            .await
            .is_err();
            let org_update = sqlx::query("UPDATE blank_core.row_history SET what = 'deleted'")
                .execute(db.org())
                .await
                .is_err();
            let org_delete = sqlx::query("DELETE FROM blank_core.row_history")
                .execute(db.org())
                .await
                .is_err();
            let org_read = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM blank_core.row_history")
                .fetch_one(db.org())
                .await
                .is_err();
            let forged_proposal_approved = sqlx::query(
                "SELECT blank.proposal_approved(1, gen_random_uuid(), '[]'::jsonb)",
            )
            .execute(db.org())
            .await
            .is_err();
            let forged_proposal_undone =
                sqlx::query("SELECT blank.proposal_undone(1, gen_random_uuid())")
                    .execute(db.org())
                    .await
                    .is_err();
            let forged_hand_kept = sqlx::query(
                "SELECT blank.hand_change_kept(1, gen_random_uuid(), '[]'::jsonb, 0)",
            )
            .execute(db.org())
            .await
            .is_err();
            let forged_hand_undone =
                sqlx::query("SELECT blank.hand_change_undone(1, gen_random_uuid())")
                    .execute(db.org())
                    .await
                    .is_err();
            let after: i64 =
                sqlx::query_scalar("SELECT count(*) FROM blank_core.row_history")
                    .fetch_one(db.core())
                    .await?;
            let writers: Vec<String> = sqlx::query_scalar(
                "SELECT p.proname::text FROM pg_proc p \
                  WHERE p.pronamespace = 'blank'::regnamespace \
                    AND has_function_privilege('org', p.oid, 'EXECUTE') \
                    AND pg_get_functiondef(p.oid) ILIKE '%row_history%' \
                  ORDER BY p.proname::text",
            )
            .fetch_all(db.core())
            .await?;
            let helper_open: bool = sqlx::query_scalar(
                "SELECT has_function_privilege('org', \
                        'blank_core.record_row_history(jsonb, text, boolean)'::regprocedure, 'EXECUTE')",
            )
            .fetch_one(db.core())
            .await?;
            Ok::<_, anyhow::Error>(
                core_guarded
                    && org_insert
                    && org_update
                    && org_delete
                    && org_read
                    && forged_proposal_approved
                    && forged_proposal_undone
                    && forged_hand_kept
                    && forged_hand_undone
                    && before == after
                    && writers
                        == vec![
                            "hand_change_kept".to_string(),
                            "hand_change_undone".to_string(),
                            "proposal_approved".to_string(),
                            "proposal_undone".to_string(),
                        ]
                    && !helper_open,
            )
        }),
    );

    let mut kim_row = 0i64;
    let made_kim = db.block_on(async {
        let migration = match db
            .propose_migration(
                "admin",
                "Add kim",
                "CREATE ROLE kim LOGIN; COMMENT ON ROLE kim IS 'Kim Rivera'",
                "DROP ROLE kim",
            )
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let proposal = db
            .add_rule(
                "admin",
                migration.id,
                r#"{"name":"Add kim","plan":"Make a person called kim."}"#,
            )
            .await?;
        let outcome = db.approve_proposal(proposal.id, "admin").await?;
        sqlx::query("GRANT SELECT, UPDATE ON org.tasks TO kim")
            .execute(db.org())
            .await?;
        sqlx::query("GRANT SELECT ON org.projects TO kim")
            .execute(db.org())
            .await?;
        kim_row =
            sqlx::query_scalar("INSERT INTO org.tasks (title) VALUES ('Kim before') RETURNING id")
                .fetch_one(db.org())
                .await?;
        Ok::<_, anyhow::Error>(outcome == Outcome::Done)
    });
    checks.result(
        "a structure change approved as admin makes a person kim with a name",
        made_kim,
    );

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
        person: Some("kim".to_string()),
    })?;
    let kim_change = db.block_on(async {
        let edited = db
            .change(
                sheet_task_any(kim_row),
                changes(&format!(
                    r#"[{{"op":"update","table":"tasks","key":{{"id":{kim_row}}},"set":{{"title":"Kim after"}}}}]"#
                )),
            )
            .await?;
        let history =
            history_of(&db, "task_any", &kim_row.to_string(), "tasks", task_key(kim_row), 20, 0)
                .await?;
        let entry = history.entries.first();
        Ok::<_, anyhow::Error>(
            edited.done
                && history.entries.len() == 1
                && entry.is_some_and(|entry| {
                    entry.person.is_none()
                        && entry.who == HistoryWho::You
                        && entry.what == HistoryWhat::Changed
                        && entry.changes.len() == 1
                        && entry.changes[0].label == "Title"
                        && entry.changes[0].before == "Kim before"
                        && entry.changes[0].after == "Kim after"
                }),
        )
    });
    checks.result(
        "a change by hand made as kim writes a history line with no other name for her",
        kim_change,
    );
    match db.stop() {
        Ok(()) => checks.record("database stops as kim", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops as kim", false);
        }
    }
    drop(db);

    let db = Database::start(DbConfig {
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: None,
    })?;
    let admin_history = db.block_on(async {
        let comment: Option<String> = sqlx::query_scalar(
            "SELECT shobj_description(oid, 'pg_authid') FROM pg_roles WHERE rolname = 'kim'",
        )
        .fetch_one(db.core())
        .await?;
        let history = history_of(
            &db,
            "task_any",
            &kim_row.to_string(),
            "tasks",
            task_key(kim_row),
            20,
            0,
        )
        .await?;
        let entry = history.entries.first();
        Ok::<_, anyhow::Error>(
            comment.as_deref() == Some("Kim Rivera")
                && history.entries.len() == 1
                && entry.is_some_and(|entry| {
                    entry.person.as_deref() == comment.as_deref()
                        && entry.who == HistoryWho::You
                        && entry.what == HistoryWhat::Changed
                        && entry.changes.len() == 1
                        && entry.changes[0].label == "Title"
                        && entry.changes[0].before == "Kim before"
                        && entry.changes[0].after == "Kim after"
                }),
        )
    });
    checks.result(
        "admin's history shows kim's comment as the name for her change",
        admin_history,
    );
    match db.stop() {
        Ok(()) => checks.record("database stops after returning to admin", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops after returning to admin", false);
        }
    }
    drop(db);
    check_row_rules(&install_dir, &state_dir, checks)?;
    Ok(())
}

/// Approves a change as admin that makes a person lee with row rules on a table they may
/// update only their own rows of, then opens the workspace as lee and checks what a refused
/// hand change says.
fn check_row_rules(
    install_dir: &Path,
    state_dir: &Path,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let config = |person: Option<&str>| DbConfig {
        install_dir: install_dir.to_path_buf(),
        state_dir: state_dir.to_path_buf(),
        person: person.map(str::to_string),
    };

    let db = Database::start(config(None))?;
    checks.result(
        "a change approved as admin turns row rules on for a table lee may update only their own rows of",
        db.block_on(async {
            let migration = match db
                .propose_migration("admin", "Add lee and row rules", REFUSED_UP, REFUSED_DOWN)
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
                    r#"{"name":"Add lee and row rules","plan":"Make a person lee and a list whose rows they may change only their own of."}"#,
                )
                .await?;
            let outcome = db.approve_proposal(proposal.id, "admin").await?;
            Ok::<_, anyhow::Error>(outcome == Outcome::Done)
        }),
    );
    db.stop()?;
    drop(db);

    let db = Database::start(config(Some("lee")))?;
    let origin = Origin::List {
        list: "lee_list".to_string(),
    };
    checks.result(
        "changing a row lee may see but not change says they may not change it",
        db.block_on(async {
            let refused = db
                .change(
                    origin.clone(),
                    changes(
                        r#"[{"op":"update","table":"lee_notes","key":{"id":2},"set":{"title":"Changed other"}}]"#,
                    ),
                )
                .await?;
            let title: String = sqlx::query_scalar("SELECT title FROM org.lee_notes WHERE id = 2")
                .fetch_one(db.org())
                .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref()
                        == Some("You are not allowed to change this. Nothing was saved.")
                    && refused.kind == "not_allowed"
                    && title == "Other note",
            )
        }),
    );
    checks.result(
        "changing a column lee may not update says they may not change it",
        db.block_on(async {
            let refused = db
                .change(
                    origin,
                    changes(
                        r#"[{"op":"update","table":"lee_notes","key":{"id":1},"set":{"owner":"sam"}}]"#,
                    ),
                )
                .await?;
            let row: (String, String) =
                sqlx::query_as("SELECT title, owner FROM org.lee_notes WHERE id = 1")
                    .fetch_one(db.org())
                    .await?;
            Ok::<_, anyhow::Error>(
                !refused.done
                    && refused.refusal.as_deref()
                        == Some("You are not allowed to change this. Nothing was saved.")
                    && refused.kind == "not_allowed"
                    && row == ("Lee note".to_string(), "lee".to_string()),
            )
        }),
    );
    db.stop()?;
    drop(db);
    Ok(())
}

const REFUSED_UP: &str = r#"
CREATE ROLE lee LOGIN;
CREATE TABLE org.lee_notes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL,
    owner text NOT NULL
);
INSERT INTO org.lee_notes (title, owner) VALUES
    ('Lee note', 'lee'),
    ('Other note', 'sam');
CREATE VIEW org.lee_list WITH (security_invoker = true) AS
    SELECT n.id AS note_id, n.title AS "Title", n.owner AS "Owner"
      FROM org.lee_notes n ORDER BY n.id;
COMMENT ON VIEW org.lee_list IS '{"list": {"name": "Lee list", "order": 30,
    "rows": {"table": "lee_notes", "key": {"id": "note_id"}},
    "edit": {"Title": "title", "Owner": "owner"}}}';
ALTER TABLE org.lee_notes ENABLE ROW LEVEL SECURITY;
CREATE POLICY lee_notes_seen ON org.lee_notes FOR SELECT TO lee USING (true);
CREATE POLICY lee_notes_changed ON org.lee_notes FOR UPDATE TO lee
    USING (owner = current_user) WITH CHECK (owner = current_user);
GRANT SELECT ON org.lee_list TO lee;
GRANT SELECT (id, title, owner) ON org.lee_notes TO lee;
GRANT UPDATE (title) ON org.lee_notes TO lee;
"#;

const REFUSED_DOWN: &str = r#"
DROP VIEW org.lee_list;
DROP TABLE org.lee_notes;
DROP ROLE lee;
"#;

const SETUP: &str = r#"
CREATE TYPE org.priority AS ENUM ('Low', 'Medium', 'High');
CREATE TABLE org.projects (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code text NOT NULL UNIQUE,
    name text NOT NULL
);
CREATE TABLE org.tasks (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL,
    notes text,
    email text,
    phone text,
    website text,
    estimate numeric(12,2),
    progress numeric(5,2),
    count integer,
    due_on date,
    remind_at timestamptz,
    done boolean NOT NULL DEFAULT false,
    priority org.priority NOT NULL DEFAULT 'Low',
    grade text CHECK (grade IN ('Small', 'Large')),
    project_id bigint REFERENCES org.projects (id),
    owner_id bigint REFERENCES org.projects (id),
    score integer CHECK (score >= 0),
    slug text UNIQUE,
    internal_note text,
    status text NOT NULL DEFAULT 'Open',
    extra jsonb,
    doubled integer GENERATED ALWAYS AS (count * 2) STORED
);
ALTER TABLE org.tasks ADD CONSTRAINT tasks_title_unique
    UNIQUE (title) DEFERRABLE INITIALLY DEFERRED;
CREATE TABLE org.project_notes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id bigint NOT NULL REFERENCES org.projects (id) ON DELETE CASCADE,
    body text
);
CREATE TABLE org.project_links (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id bigint REFERENCES org.projects (id) ON DELETE SET NULL,
    note text
);
INSERT INTO org.projects (code, name) VALUES
    ('PRJ-A', 'Alpha project'), ('PRJ-B', 'Beta project'),
    ('PRJ-C', 'Gamma works'), ('PRJ-D', 'Delta site');
INSERT INTO org.project_notes (project_id, body)
    SELECT id, 'Gamma child' FROM org.projects WHERE code = 'PRJ-C';
INSERT INTO org.project_links (project_id, note)
    SELECT id, 'Delta link' FROM org.projects WHERE code = 'PRJ-D';
INSERT INTO org.tasks (title, notes, email, phone, website, estimate, progress,
                       count, due_on, remind_at, done, priority, grade,
                       project_id, owner_id, score, slug, internal_note) VALUES
    ('First task', NULL, 'a@example.com', '555-0100', 'https://example.com',
     6500, 15, 3, '2026-12-24', '2026-12-24 09:30:00+00', true, 'High', 'Large',
     1, 1, 5, 'first', 'hidden one'),
    ('Second task', NULL, NULL, NULL, NULL,
     1200.5, 20, 0, NULL, NULL, false, 'Low', 'Small',
     2, 2, 1, 'second', 'hidden two'),
    ('Third task', NULL, NULL, NULL, NULL,
     NULL, NULL, NULL, NULL, NULL, false, 'Medium', NULL,
     NULL, NULL, NULL, 'third', 'hidden three');
CREATE FUNCTION org.guard_task() RETURNS trigger LANGUAGE plpgsql AS $f$
BEGIN
    IF NEW.title = 'Forbidden title' THEN
        RAISE EXCEPTION 'This task is locked.';
    END IF;
    RETURN NEW;
END $f$;
CREATE TRIGGER tasks_guard BEFORE INSERT OR UPDATE ON org.tasks
    FOR EACH ROW EXECUTE FUNCTION org.guard_task();
CREATE VIEW org.hand_tasks AS
    SELECT t.id AS task_id, t.title AS "Title", t.notes AS "Notes",
           t.email AS "Email", t.phone AS "Phone", t.website AS "Website",
           t.estimate AS "Estimate", t.progress AS "Progress", t.count AS "Count",
           t.due_on AS "Due", t.remind_at AS "Remind", t.done AS "Done",
           t.priority AS "Priority", t.grade AS "Grade",
           t.project_id AS "Project", t.owner_id AS "Owner",
           t.score AS "Score", t.slug AS "Slug",
           t.status AS "Status", t.extra AS "Extra", t.doubled AS "Doubled",
           t.id AS "Id"
      FROM org.tasks t ORDER BY t.id;
COMMENT ON VIEW org.hand_tasks IS '{"list": {"name": "Hand tasks", "order": 1,
    "rows": {"table": "tasks", "key": {"id": "task_id"}},
    "edit": {
        "Title": "title",
        "Notes": {"column": "notes", "as": "long_text"},
        "Email": {"column": "email", "as": "email"},
        "Phone": {"column": "phone", "as": "phone"},
        "Website": {"column": "website", "as": "web"},
        "Estimate": {"column": "estimate", "as": "money"},
        "Progress": {"column": "progress", "as": "percent"},
        "Count": "count",
        "Due": "due_on",
        "Remind": "remind_at",
        "Done": "done",
        "Priority": "priority",
        "Grade": {"column": "grade", "choices": ["Large", "Small"]},
        "Project": {"column": "project_id", "label": "name"},
        "Owner": {"column": "owner_id"},
        "Score": "score",
        "Slug": "slug",
        "Status": {"column": "status", "choices": ["Open", "Closed"]},
        "Extra": "extra",
        "Doubled": "doubled",
        "Id": "id"
    }, "add": true, "delete": true}}';
CREATE VIEW org.plain_tasks AS
    SELECT t.id AS "N", t.title AS "Title" FROM org.tasks t ORDER BY t.id;
COMMENT ON VIEW org.plain_tasks IS '{"list": {"name": "Plain", "order": 2}}';
CREATE VIEW org.bad_tasks AS
    SELECT t.id AS "id", t.title AS "Title" FROM org.tasks t ORDER BY t.id;
COMMENT ON VIEW org.bad_tasks IS '{"list": {"name": "Bad", "order": 3,
    "rows": {"table": "no_such_table", "key": {"id": "id"}},
    "edit": {"Title": "title"}}}';
CREATE VIEW org.no_add_delete AS
    SELECT t.id AS task_id, t.title AS "Title" FROM org.tasks t ORDER BY t.id;
COMMENT ON VIEW org.no_add_delete IS '{"list": {"name": "No add or delete", "order": 4,
    "rows": {"table": "tasks", "key": {"id": "task_id"}},
    "edit": {"Title": "title"}, "add": false, "delete": false}}';
CREATE VIEW org.hand_projects AS
    SELECT p.id AS project_id, p.code AS "Code", p.name AS "Name"
      FROM org.projects p ORDER BY p.id;
COMMENT ON VIEW org.hand_projects IS '{"list": {"name": "Hand projects", "order": 5,
    "rows": {"table": "projects", "key": {"id": "project_id"}},
    "edit": {"Code": "code", "Name": "name"}}}';
CREATE FUNCTION org.sheet_task(key text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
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
            jsonb_build_object('label', 'Title', 'value', t.title, 'edit', 'title'),
            jsonb_build_object('label', 'Priority', 'value', t.priority::text, 'edit', 'priority'),
            jsonb_build_object('label', 'Due',
                'value', coalesce(to_char(t.due_on, 'YYYY-MM-DD'), ''),
                'edit', 'due_on'),
            jsonb_build_object('label', 'Project',
                'value', coalesce((SELECT p.name FROM org.projects p WHERE p.id = t.project_id), ''),
                'sheet', 'project', 'key', coalesce(t.project_id::text, ''),
                'edit', jsonb_build_object('column', 'project_id', 'label', 'name')),
            jsonb_build_object('label', 'Notes', 'value', coalesce(t.notes, ''),
                'edit', jsonb_build_object('column', 'notes', 'as', 'long_text')),
            jsonb_build_object('label', 'Empty without edit', 'value', ''),
            jsonb_build_object('label', 'No value at all')));
END $f$;
CREATE FUNCTION org.sheet_task_any(key text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
DECLARE
    task_id bigint;
    t org.tasks;
BEGIN
    IF key !~ '^[0-9]+$' THEN
        RETURN NULL;
    END IF;
    task_id := key::bigint;
    SELECT * INTO t FROM org.tasks WHERE tasks.id = task_id;
    RETURN jsonb_build_object(
        'title', coalesce(t.title, 'Task'),
        'sub', 'Task',
        'row', jsonb_build_object('table', 'tasks', 'key', jsonb_build_object('id', task_id)),
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Title', 'value', coalesce(t.title, ''), 'edit', 'title'),
            jsonb_build_object('label', 'Notes', 'value', coalesce(t.notes, ''),
                'edit', jsonb_build_object('column', 'notes', 'as', 'long_text')),
            jsonb_build_object('label', 'Due',
                'value', coalesce(to_char(t.due_on, 'YYYY-MM-DD'), ''), 'edit', 'due_on'),
            jsonb_build_object('label', 'Remind', 'value', '', 'edit', 'remind_at'),
            jsonb_build_object('label', 'Project',
                'value', coalesce((SELECT p.name FROM org.projects p WHERE p.id = t.project_id), ''),
                'edit', jsonb_build_object('column', 'project_id', 'label', 'name')),
            jsonb_build_object('label', 'Done',
                'value', CASE WHEN t.done THEN 'Yes' ELSE 'No' END, 'edit', 'done'),
            jsonb_build_object('label', 'Count', 'value', coalesce(t.count::text, ''), 'edit', 'count'),
            jsonb_build_object('label', 'Priority', 'value', coalesce(t.priority::text, ''),
                'edit', 'priority')
        )
    );
END $f$;
CREATE FUNCTION org.sheet_task_text(key text) RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object(
        'title', 'Task',
        'row', jsonb_build_object('table', 'tasks', 'key', jsonb_build_object('id', key)),
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Title',
                'value', coalesce((SELECT title FROM org.tasks WHERE id::text = key), ''),
                'edit', 'title')
        )
    );
$f$;
CREATE FUNCTION org.sheet_grouped(key text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    IF key <> '1' THEN
        RETURN NULL;
    END IF;
    RETURN jsonb_build_object(
        'title', 'Grouped tasks',
        'sub', 'Task',
        'row', jsonb_build_object('table', 'tasks', 'key', jsonb_build_object('id', 1)),
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Title', 'value', 'First task', 'edit', 'title')),
        'groups', jsonb_build_array(
            jsonb_build_object('name', 'Tasks',
                'add', jsonb_build_object('list', 'hand_tasks',
                    'set', jsonb_build_object('project_id', 1)),
                'rows', '[]'::jsonb),
            jsonb_build_object('name', 'Missing list',
                'add', jsonb_build_object('list', 'no_such_list', 'set', '{}'::jsonb),
                'rows', '[]'::jsonb),
            jsonb_build_object('name', 'No rows',
                'add', jsonb_build_object('list', 'plain_tasks', 'set', '{}'::jsonb),
                'rows', '[]'::jsonb),
            jsonb_build_object('name', 'No add',
                'add', jsonb_build_object('list', 'no_add_delete', 'set', '{}'::jsonb),
                'rows', '[]'::jsonb)));
END $f$;
CREATE FUNCTION org.sheet_broken(key text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
BEGIN
    RAISE EXCEPTION 'The broken sheet cannot be read.';
END $f$;
"#;

fn expected(column: &str, kind: FieldKind, required: bool, choices: &[&str]) -> FieldSpec {
    FieldSpec {
        column: column.to_string(),
        kind,
        required,
        choices: choices.iter().map(|choice| choice.to_string()).collect(),
    }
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

fn task_key(id: i64) -> Json {
    json(&format!("{{\"id\": {id}}}"))
}

fn string_task_key(id: i64) -> Json {
    json(&format!("{{\"id\": \"{id}\"}}"))
}

fn sheet_task_any(id: i64) -> Origin {
    Origin::Sheet {
        at: SheetRef {
            kind: "task_any".to_string(),
            key: id.to_string(),
        },
    }
}

async fn history_of(
    db: &Database,
    kind: &str,
    key: &str,
    table: &str,
    row_key: Json,
    limit: u32,
    offset: u32,
) -> anyhow::Result<blank_core::History> {
    db.history(
        Origin::Sheet {
            at: SheetRef {
                kind: kind.to_string(),
                key: key.to_string(),
            },
        },
        RowRef {
            table: table.to_string(),
            key: row_key,
        },
        limit,
        offset,
    )
    .await
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_edits_{}_{}", std::process::id(), nanos))
}
