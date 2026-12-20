//! Running the actions a sheet or a page offers, and checking a page's board moves.

use anyhow::Context;
use blank_core::{AskField, Block, Json, JsonMap, Origin, Page, Sheet, parse_json};
use sqlx::PgConnection;

use crate::Database;

/// How running an action went.
pub struct ActChanged {
    /// True when the workspace did what the action asked.
    pub done: bool,
    /// One plain sentence for the person when it was refused.
    pub refusal: Option<String>,
    /// The id to give `undo_change` when something was changed.
    pub change: Option<i64>,
    /// One line the action wants shown to the person.
    pub said: Option<String>,
    /// A short fixed word for a log line that says how it stands.
    pub kind: &'static str,
}

impl ActChanged {
    /// An action that was done, with its change id and what it wanted said.
    fn kept(change: Option<i64>, said: Option<String>) -> ActChanged {
        ActChanged {
            done: true,
            refusal: None,
            change,
            said,
            kind: "done",
        }
    }

    /// A refusal, with one plain sentence and the fixed word for a log line.
    fn refused(sentence: impl Into<String>, kind: &'static str) -> ActChanged {
        ActChanged {
            done: false,
            refusal: Some(sentence.into()),
            change: None,
            said: None,
            kind,
        }
    }
}

impl Database {
    /// Runs the workspace's function for an action by its name, in a read-only transaction
    /// as role org, with the statement timeout reads have. Gives back the JSON text it
    /// returned, or `None` when it returned SQL NULL.
    pub fn run_action(
        &self,
        name: String,
        key: Option<String>,
        input: Json,
    ) -> impl Future<Output = anyhow::Result<Option<String>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| {
                let built: Option<String> =
                    sqlx::query_scalar("SELECT blank.act($1, $2, $3::jsonb)::text")
                        .bind(&name)
                        .bind(key.as_deref())
                        .bind(input.to_string())
                        .fetch_one(&mut *conn)
                        .await
                        .context("run the action's function")?;
                Ok(built)
            })
            .await
            .context("run the action")
        })
    }

    /// Reads the sheet or page where the action is offered again, and gives back what it
    /// asks for first. `None` when the origin is a list or nothing there offers the action.
    pub fn act_offer(
        &self,
        from: Origin,
        act: String,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<AskField>>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| offer_in(&mut *conn, &from, &act).await)
                .await
                .context("read what offers the action")
        })
    }

    /// Runs an action that a sheet or a page offers, and applies what it returns as one
    /// hand change.
    pub fn act(
        &self,
        from: Origin,
        act: String,
        input: Json,
    ) -> impl Future<Output = anyhow::Result<ActChanged>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            let _guard = db.inner.org_writes.lock().await;
            let Some(ask) = db.act_offer(from.clone(), act.clone()).await? else {
                return Ok(ActChanged::refused(
                    "That cannot be done from here.",
                    "not_offered",
                ));
            };
            let Ok(kept_input) = input_for(&ask, &input) else {
                return Ok(ActChanged::refused(
                    "A value that is needed was left empty. Nothing was changed.",
                    "missing",
                ));
            };
            let key = match &from {
                Origin::Sheet { at } => Some(at.key.clone()),
                Origin::List { .. } | Origin::Page { .. } => None,
            };
            let built = match db.run_action(act, key, kept_input).await {
                Ok(built) => built,
                Err(error) => {
                    if let Some(database) = action_database_error(&error) {
                        let refusal = crate::dry_run::refusal(database);
                        if refusal.kind == crate::dry_run::RefusalKind::Rule {
                            let words = refusal
                                .for_person
                                .strip_prefix(crate::dry_run::RULE_REFUSAL_PREFIX)
                                .unwrap_or(&refusal.for_person)
                                .to_string();
                            return Ok(ActChanged::refused(words, "rule"));
                        }
                        return Ok(ActChanged::refused(
                            "This could not be done, and nothing was changed.",
                            "other",
                        ));
                    }
                    return Err(error);
                }
            };
            match read_action_result(built) {
                ActionResult::Invalid => Ok(ActChanged::refused(
                    "This could not be done, and nothing was changed.",
                    "other",
                )),
                ActionResult::Refused(words) => Ok(ActChanged::refused(words, "refused")),
                ActionResult::SaidOnly(said) => Ok(ActChanged::kept(None, Some(said))),
                ActionResult::Changes { changes, said } => {
                    let applied = crate::edits::apply_hand_changes_locked(&db, changes).await?;
                    if applied.done {
                        Ok(ActChanged::kept(applied.change, said))
                    } else {
                        Ok(ActChanged::refused(
                            applied.refusal.unwrap_or_else(|| {
                                "This could not be saved, and nothing was changed.".to_string()
                            }),
                            applied.kind,
                        ))
                    }
                }
            }
        })
    }
}

/// Reads what the origin offers for an action: the ask entries of the matching action.
async fn offer_in(
    conn: &mut PgConnection,
    from: &Origin,
    act: &str,
) -> anyhow::Result<Option<Vec<AskField>>> {
    match from {
        Origin::List { .. } => Ok(None),
        Origin::Sheet { at } => sheet_offer(conn, &at.kind, &at.key, act).await,
        Origin::Page { page } => page_offer(conn, page, act).await,
    }
}

/// Reads a sheet again and finds the action it offers by that name.
async fn sheet_offer(
    conn: &mut PgConnection,
    kind: &str,
    key: &str,
    act: &str,
) -> anyhow::Result<Option<Vec<AskField>>> {
    let has: bool = match sqlx::query_scalar("SELECT blank.has_sheet($1)")
        .bind(kind)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(has) => has,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("check for the sheet"),
    };
    if !has {
        return Ok(None);
    }
    let built: Option<String> = match sqlx::query_scalar("SELECT blank.sheet($1, $2)::text")
        .bind(kind)
        .bind(key)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(built) => built,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("read the sheet"),
    };
    let Some(sheet) = built.as_deref().and_then(Sheet::from_json) else {
        return Ok(None);
    };
    Ok(sheet
        .actions
        .into_iter()
        .find(|button| button.act == act)
        .map(|button| button.ask))
}

/// Reads a page again and finds an action block that offers it by that name.
async fn page_offer(
    conn: &mut PgConnection,
    page_id: &str,
    act: &str,
) -> anyhow::Result<Option<Vec<AskField>>> {
    let has: bool = match sqlx::query_scalar("SELECT blank.has_page($1)")
        .bind(page_id)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(has) => has,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("check for the page"),
    };
    if !has {
        return Ok(None);
    }
    let built: Option<String> = match sqlx::query_scalar("SELECT blank.page($1)::text")
        .bind(page_id)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(built) => built,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("read the page"),
    };
    let Some(page) = built.as_deref().and_then(Page::from_json) else {
        return Ok(None);
    };
    for block in page.rows.into_iter().flatten() {
        if let Block::Action {
            act: offered, ask, ..
        } = block
            && offered == act
        {
            return Ok(Some(ask));
        }
    }
    Ok(None)
}

/// Whether a list of changes from a page is exactly one card's move on a board of that
/// page, read again: one update of one row, setting only the board's move column to one of
/// its columns' values, on the row of one of its cards.
pub(crate) async fn page_change_allowed(
    conn: &mut PgConnection,
    page_id: &str,
    changes: &[Json],
) -> anyhow::Result<bool> {
    if changes.len() != 1 {
        return Ok(false);
    }
    let Some(Json::Object(change)) = changes.first() else {
        return Ok(false);
    };
    if change.get("op").and_then(Json::as_str) != Some("update") {
        return Ok(false);
    }
    let Some(table) = change.get("table").and_then(Json::as_str) else {
        return Ok(false);
    };
    let Some(Json::Object(set)) = change.get("set") else {
        return Ok(false);
    };
    if set.len() != 1 {
        return Ok(false);
    }
    let Some((set_column, set_value)) = set.iter().next() else {
        return Ok(false);
    };
    let Json::String(new_value) = set_value else {
        return Ok(false);
    };
    let key = match change.get("key") {
        Some(Json::Object(key)) => Json::Object(key.clone()),
        _ => return Ok(false),
    };

    let has: bool = match sqlx::query_scalar("SELECT blank.has_page($1)")
        .bind(page_id)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(has) => has,
        Err(sqlx::Error::Database(_)) => return Ok(false),
        Err(error) => return Err(error).context("check for the page"),
    };
    if !has {
        return Ok(false);
    }
    let built: Option<String> = match sqlx::query_scalar("SELECT blank.page($1)::text")
        .bind(page_id)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(built) => built,
        Err(sqlx::Error::Database(_)) => return Ok(false),
        Err(error) => return Err(error).context("read the page"),
    };
    let Some(page) = built.as_deref().and_then(Page::from_json) else {
        return Ok(false);
    };
    for block in page.rows.into_iter().flatten() {
        let Block::Board {
            columns,
            move_to: Some(mv),
            ..
        } = block
        else {
            continue;
        };
        if mv.table != table || mv.column != *set_column {
            continue;
        }
        let value_is_a_column = columns.iter().any(|column| column.value == *new_value);
        if !value_is_a_column {
            continue;
        }
        let key_is_a_card = columns
            .iter()
            .flat_map(|column| column.cards.iter())
            .any(|card| card.row.as_ref() == Some(&key));
        if key_is_a_card {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Keeps only the input names the offer declares, and refuses when a needed one is empty.
fn input_for(ask: &[AskField], input: &Json) -> Result<Json, ()> {
    let source = input.as_object();
    let mut kept = JsonMap::new();
    for field in ask {
        let value = source.and_then(|object| object.get(&field.name));
        let empty = match value {
            None | Some(Json::Null) => true,
            Some(Json::String(words)) => words.is_empty(),
            _ => false,
        };
        if field.required && empty {
            return Err(());
        }
        if let Some(value) = value {
            kept.insert(field.name.clone(), value.clone());
        }
    }
    Ok(Json::Object(kept))
}

/// What an action's function returned.
enum ActionResult {
    /// It refused with its own words.
    Refused(String),
    /// It asked for changes, with an optional line to show.
    Changes {
        changes: Vec<Json>,
        said: Option<String>,
    },
    /// It asked for nothing and had a line to show.
    SaidOnly(String),
    /// It returned something else, or too many changes.
    Invalid,
}

/// Reads what an action's function returned, leniently.
fn read_action_result(built: Option<String>) -> ActionResult {
    let Some(text) = built else {
        return ActionResult::Invalid;
    };
    let Some(Json::Object(object)) = parse_json(&text) else {
        return ActionResult::Invalid;
    };
    if let Some(value) = object.get("refused") {
        return match value {
            Json::String(words) => ActionResult::Refused(cut(words, 300)),
            _ => ActionResult::Invalid,
        };
    }
    let said = match object.get("said") {
        Some(Json::String(words)) => Some(cut(words, 300)),
        _ => None,
    };
    let changes = match object.get("changes") {
        Some(Json::Array(items)) => items.clone(),
        None => Vec::new(),
        Some(_) => return ActionResult::Invalid,
    };
    if changes.len() > 200 {
        return ActionResult::Invalid;
    }
    if changes.is_empty() {
        return match said {
            Some(said) => ActionResult::SaidOnly(said),
            None => ActionResult::Invalid,
        };
    }
    ActionResult::Changes { changes, said }
}

/// The database's own error behind an action call's error, if it has one.
fn action_database_error(
    error: &anyhow::Error,
) -> Option<&(dyn sqlx::error::DatabaseError + 'static)> {
    error.chain().find_map(|cause| {
        let sqlx_error = cause.downcast_ref::<sqlx::Error>()?;
        match sqlx_error {
            sqlx::Error::Database(database) => {
                Some(database.as_ref() as &(dyn sqlx::error::DatabaseError + 'static))
            }
            _ => None,
        }
    })
}

/// Cuts a text at `limit` characters.
fn cut(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}
