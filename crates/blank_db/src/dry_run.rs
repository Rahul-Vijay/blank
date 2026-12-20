use crate::Database;
use crate::org_schema::{self, SchemaItem};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use sqlx::postgres::PgDatabaseError;

/// What a change did to one thing in the org schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
    Added,
    Removed,
    Altered,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaChange {
    pub change: ChangeKind,
    /// The same words as `SchemaItem::kind`: "table", "column", "index" and so on.
    pub kind: String,
    pub name: String,
    /// The definition before the change. `None` when the thing was added.
    pub before: Option<String>,
    /// The definition after the change. `None` when the thing was removed.
    pub after: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DryRunStep {
    Up,
    Down,
}

/// What a trial says when one of its scripts altered the workspace role's settings.
pub(crate) const ROLE_SETTINGS_PROBLEM: &str =
    "A change cannot alter the settings of the workspace's role.";

/// A script the database refused to run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRunFailure {
    pub step: DryRunStep,
    pub message: String,
}

/// What happened when a change was tried inside a transaction that is always rolled back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRun {
    /// Set when the up or the down script failed.
    pub failure: Option<DryRunFailure>,
    /// What the up script adds, removes or alters.
    pub changes: Vec<SchemaChange>,
    /// What is still different after the down script. Empty when the structure is back.
    pub left_after_undo: Vec<SchemaChange>,
    /// Tables whose rows are not the same after the down script as before the up script.
    pub rows_not_restored: Vec<String>,
    /// Why the row changes that go with this change failed their trial, if they did.
    #[serde(default)]
    pub rows_failure: Option<String>,
    /// True when the up or the down script altered the workspace role's settings.
    #[serde(default)]
    pub role_settings_altered: bool,
}

impl DryRun {
    /// True when both scripts ran and undoing puts back both the structure and the rows.
    pub fn undo_restores(&self) -> bool {
        self.failure.is_none()
            && self.left_after_undo.is_empty()
            && self.rows_not_restored.is_empty()
    }

    /// Why this change must not be applied, or `None` when undoing it puts everything back.
    pub fn problem(&self) -> Option<String> {
        if let Some(failure) = &self.failure {
            return Some(match failure.step {
                DryRunStep::Up => format!("The change could not run: {}", failure.message),
                DryRunStep::Down => format!("The undo could not run: {}", failure.message),
            });
        }
        if self.role_settings_altered {
            return Some(ROLE_SETTINGS_PROBLEM.to_string());
        }
        if !self.left_after_undo.is_empty() || !self.rows_not_restored.is_empty() {
            let mut parts: Vec<String> = self
                .left_after_undo
                .iter()
                .map(|change| format!("{} {}", change.kind, change.name))
                .collect();
            parts.extend(
                self.rows_not_restored
                    .iter()
                    .map(|table| format!("rows of {table}")),
            );
            return Some(format!(
                "Undoing this change would not put everything back: {}",
                parts.join(", ")
            ));
        }
        self.rows_failure
            .as_ref()
            .map(|why| format!("The row changes would not work: {why}"))
    }
}

/// Compares two org schema listings by `(kind, name)`.
pub(crate) fn compare(before: &[SchemaItem], after: &[SchemaItem]) -> Vec<SchemaChange> {
    use std::collections::{BTreeMap, BTreeSet};

    let before_map: BTreeMap<(&str, &str), &str> = before
        .iter()
        .map(|item| {
            (
                (item.kind.as_str(), item.name.as_str()),
                item.definition.as_str(),
            )
        })
        .collect();
    let after_map: BTreeMap<(&str, &str), &str> = after
        .iter()
        .map(|item| {
            (
                (item.kind.as_str(), item.name.as_str()),
                item.definition.as_str(),
            )
        })
        .collect();
    let keys: BTreeSet<(&str, &str)> = before_map.keys().chain(after_map.keys()).copied().collect();

    let mut changes = Vec::new();
    for (kind, name) in keys {
        match (before_map.get(&(kind, name)), after_map.get(&(kind, name))) {
            (None, Some(after_definition)) => changes.push(SchemaChange {
                change: ChangeKind::Added,
                kind: kind.to_string(),
                name: name.to_string(),
                before: None,
                after: Some((*after_definition).to_string()),
            }),
            (Some(before_definition), None) => changes.push(SchemaChange {
                change: ChangeKind::Removed,
                kind: kind.to_string(),
                name: name.to_string(),
                before: Some((*before_definition).to_string()),
                after: None,
            }),
            (Some(before_definition), Some(after_definition))
                if before_definition != after_definition =>
            {
                changes.push(SchemaChange {
                    change: ChangeKind::Altered,
                    kind: kind.to_string(),
                    name: name.to_string(),
                    before: Some((*before_definition).to_string()),
                    after: Some((*after_definition).to_string()),
                });
            }
            _ => {}
        }
    }
    changes
}

pub(crate) enum ScriptOutcome {
    Ran,
    Refused(String),
}

/// Builds the message for a database error, adding its detail and hint when present.
pub(crate) fn refusal_message(database: &(dyn sqlx::error::DatabaseError + 'static)) -> String {
    let mut message = database.message().to_string();
    if let Some(pg) = database.try_downcast_ref::<PgDatabaseError>() {
        if let Some(detail) = pg.detail() {
            message.push_str(&format!("\nDetail: {detail}"));
        }
        if let Some(hint) = pg.hint() {
            message.push_str(&format!("\nHint: {hint}"));
        }
    }
    message
}

/// The opening words stored before a reason that one of the workspace's own rules raised.
/// `blank_core` strips it when it builds the words Today shows.
pub(crate) const RULE_REFUSAL_PREFIX: &str = "A rule of the workspace refused it: ";

/// How a refusal of row changes is told apart for a log line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusalKind {
    OutOfDate,
    Rule,
    Other,
}

impl RefusalKind {
    /// The short name a log line gives this kind.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::OutOfDate => "out_of_date",
            Self::Rule => "rule",
            Self::Other => "other",
        }
    }
}

/// A database refusal of row changes: its exact technical message and what a row keeps
/// for Today.
pub(crate) struct Refusal {
    /// The exact technical message, for the AI and the audit log.
    pub(crate) technical: String,
    /// The reason kept on the proposal row for Today.
    pub(crate) for_person: String,
    /// How the refusal is told apart for a log line.
    pub(crate) kind: RefusalKind,
}

/// Reads a database refusal of row changes. A message raised by one of the workspace's
/// own functions or triggers in schema `org` is marked with [`RULE_REFUSAL_PREFIX`];
/// every other refusal keeps its technical message.
pub(crate) fn refusal(database: &(dyn sqlx::error::DatabaseError + 'static)) -> Refusal {
    let technical = refusal_message(database);
    if let Some(message) = workspace_rule_message(database) {
        return Refusal {
            technical,
            for_person: format!("{RULE_REFUSAL_PREFIX}{message}"),
            kind: RefusalKind::Rule,
        };
    }
    let kind = if is_out_of_date(database, &technical) {
        RefusalKind::OutOfDate
    } else {
        RefusalKind::Other
    };
    Refusal {
        for_person: technical.clone(),
        technical,
        kind,
    }
}

/// The message a rule of the workspace raised, when the refusal came from a raised
/// exception in one of the workspace's own functions or triggers.
fn workspace_rule_message(database: &(dyn sqlx::error::DatabaseError + 'static)) -> Option<String> {
    let pg = database.try_downcast_ref::<PgDatabaseError>()?;
    if pg.routine() != Some("exec_stmt_raise") {
        return None;
    }
    let first = pg.r#where()?.lines().next()?.trim();
    let called = first.strip_prefix("PL/pgSQL function ")?;
    let name = called.split('(').next()?.trim();
    // On the workspace connection the search path is schema org, so a workspace
    // function is written without its schema, while Blank's own are `blank.<name>`.
    if name.is_empty() || name.starts_with("blank.") {
        return None;
    }
    Some(pg.message().to_string())
}

/// Whether a refusal says the row is out of date: what it would change has changed since
/// it was prepared, or what it refers to is gone.
fn is_out_of_date(database: &(dyn sqlx::error::DatabaseError + 'static), technical: &str) -> bool {
    if database.is_foreign_key_violation() {
        return true;
    }
    let line = technical
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    line.contains("has changed since")
        || line.starts_with("no row in ")
        || line.starts_with("there is no table ")
}

pub(crate) async fn run_script(
    conn: &mut PgConnection,
    script: &str,
) -> Result<ScriptOutcome, sqlx::Error> {
    match sqlx::query("SELECT blank.run($1)")
        .bind(script)
        .execute(&mut *conn)
        .await
    {
        Ok(_) => Ok(ScriptOutcome::Ran),
        Err(sqlx::Error::Database(database)) => {
            Ok(ScriptOutcome::Refused(refusal_message(database.as_ref())))
        }
        Err(error) => Err(error),
    }
}

/// The settings kept for role `org`, in every database and everywhere, as plain lines.
pub(crate) async fn role_settings(conn: &mut PgConnection) -> anyhow::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT s.setdatabase::text || ':' || coalesce( \
             (SELECT string_agg(setting, ',' ORDER BY setting) \
                FROM unnest(s.setconfig) setting), '') \
         FROM pg_catalog.pg_db_role_setting s \
         WHERE s.setrole = 'org'::regrole \
         ORDER BY s.setdatabase",
    )
    .fetch_all(&mut *conn)
    .await
    .context("read the settings of the org role")
}

async fn row_fingerprints(conn: &mut PgConnection) -> anyhow::Result<Vec<(String, String)>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.relname::text, blank.row_fingerprint(c.relname::text) \
         FROM pg_catalog.pg_class c \
         WHERE c.relnamespace = 'org'::regnamespace AND c.relkind IN ('r', 'p')",
    )
    .fetch_all(&mut *conn)
    .await
    .context("read row fingerprints")?;
    Ok(rows)
}

fn tables_with_changed_rows(
    before: &[(String, String)],
    after: &[(String, String)],
) -> Vec<String> {
    use std::collections::BTreeMap;

    let after_map: BTreeMap<&str, &str> = after
        .iter()
        .map(|(table, fingerprint)| (table.as_str(), fingerprint.as_str()))
        .collect();
    let mut changed: Vec<String> = before
        .iter()
        .filter(|(table, fingerprint)| {
            after_map
                .get(table.as_str())
                .is_some_and(|after_fingerprint| *after_fingerprint != fingerprint.as_str())
        })
        .map(|(table, _)| table.clone())
        .collect();
    changed.sort();
    changed
}

/// Tries row changes on top of a structure change and keeps none of them. `None` when
/// they can be applied as the workspace stands, otherwise why they cannot.
async fn trial_rows(conn: &mut PgConnection, rows: &str) -> anyhow::Result<Option<String>> {
    sqlx::query("SAVEPOINT row_trial")
        .execute(&mut *conn)
        .await
        .context("start the row trial")?;
    let tried: Result<Option<String>, sqlx::Error> =
        sqlx::query_scalar("SELECT blank.try_changes($1::jsonb)")
            .bind(rows)
            .fetch_one(&mut *conn)
            .await;
    match tried {
        Ok(why) => {
            sqlx::query("RELEASE SAVEPOINT row_trial")
                .execute(&mut *conn)
                .await
                .context("end the row trial")?;
            Ok(why)
        }
        Err(sqlx::Error::Database(database)) => {
            sqlx::query("ROLLBACK TO SAVEPOINT row_trial")
                .execute(&mut *conn)
                .await
                .context("end the refused row trial")?;
            sqlx::query("RELEASE SAVEPOINT row_trial")
                .execute(&mut *conn)
                .await
                .context("end the refused row trial")?;
            Ok(Some(refusal_message(database.as_ref())))
        }
        Err(error) => Err(error).context("try the row changes"),
    }
}

pub(crate) async fn attempt(
    conn: &mut PgConnection,
    up: &str,
    down: &str,
    rows: Option<&str>,
) -> anyhow::Result<DryRun> {
    sqlx::query("SET LOCAL statement_timeout = '30s'")
        .execute(&mut *conn)
        .await
        .context("set the dry run statement timeout")?;

    let settings_before = role_settings(conn).await?;
    let before = org_schema::read(conn).await?;
    let rows_before = row_fingerprints(conn).await?;

    if let ScriptOutcome::Refused(message) =
        run_script(conn, up).await.context("try the up script")?
    {
        return Ok(DryRun {
            failure: Some(DryRunFailure {
                step: DryRunStep::Up,
                message,
            }),
            changes: Vec::new(),
            left_after_undo: Vec::new(),
            rows_not_restored: Vec::new(),
            rows_failure: None,
            role_settings_altered: false,
        });
    }
    let changed_by_up = role_settings(conn).await? != settings_before;
    let after_up = org_schema::read(conn).await?;
    let changes = compare(&before, &after_up);
    let rows_failure = match rows {
        Some(rows) => trial_rows(conn, rows).await?,
        None => None,
    };

    if let ScriptOutcome::Refused(message) = run_script(conn, down)
        .await
        .context("try the down script")?
    {
        return Ok(DryRun {
            failure: Some(DryRunFailure {
                step: DryRunStep::Down,
                message,
            }),
            changes,
            left_after_undo: Vec::new(),
            rows_not_restored: Vec::new(),
            rows_failure,
            role_settings_altered: changed_by_up,
        });
    }
    let changed_by_down = role_settings(conn).await? != settings_before;
    let after_down = org_schema::read(conn).await?;
    let left_after_undo = compare(&before, &after_down);
    let rows_after = row_fingerprints(conn).await?;
    let rows_not_restored = tables_with_changed_rows(&rows_before, &rows_after);

    Ok(DryRun {
        failure: None,
        changes,
        left_after_undo,
        rows_not_restored,
        rows_failure,
        role_settings_altered: changed_by_up || changed_by_down,
    })
}

/// Why undoing a change now would lose something, or `None` when it would not.
///
/// Runs the down script and then the up script inside a savepoint that is always
/// rolled back. When that leaves the structure and every row as they are now, nothing
/// was put into what the change added, so undoing is safe. Call it inside a transaction.
pub(crate) async fn undo_loses(
    conn: &mut PgConnection,
    up: &str,
    down: &str,
) -> anyhow::Result<Option<String>> {
    let settings_before = role_settings(conn).await?;
    let before = org_schema::read(conn).await?;
    let rows_before = row_fingerprints(conn).await?;

    sqlx::query("SAVEPOINT undo_check")
        .execute(&mut *conn)
        .await
        .context("start the undo check")?;

    let outcome: anyhow::Result<Option<String>> = async {
        if let ScriptOutcome::Refused(message) =
            run_script(conn, down).await.context("try the down script")?
        {
            return Ok(Some(format!("The undo could not run: {message}")));
        }
        if role_settings(conn).await? != settings_before {
            return Ok(Some(ROLE_SETTINGS_PROBLEM.to_string()));
        }
        if let ScriptOutcome::Refused(message) =
            run_script(conn, up).await.context("try the up script again")?
        {
            return Ok(Some(format!(
                "Blank could not check that undoing this is safe: {message}"
            )));
        }
        let after = org_schema::read(conn).await?;
        if !compare(&before, &after).is_empty() {
            return Ok(Some(
                "Blank could not check that undoing this is safe: the structure did not come back the same"
                    .to_string(),
            ));
        }
        let rows_after = row_fingerprints(conn).await?;
        let lost = tables_with_changed_rows(&rows_before, &rows_after);
        if !lost.is_empty() {
            return Ok(Some(format!(
                "Undoing this change would lose rows added or changed since it was applied: {}",
                lost.join(", ")
            )));
        }
        Ok(None)
    }
    .await;

    let rollback = sqlx::query("ROLLBACK TO SAVEPOINT undo_check")
        .execute(&mut *conn)
        .await
        .context("end the undo check");
    match (outcome, rollback) {
        (Ok(verdict), Ok(_)) => Ok(verdict),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error),
    }
}

/// Tries a change inside a transaction that is always rolled back.
pub(crate) async fn check(
    db: &Database,
    up: &str,
    down: &str,
    rows: Option<&str>,
) -> anyhow::Result<DryRun> {
    let up = up.trim().to_string();
    let down = down.trim().to_string();
    if up.is_empty() {
        anyhow::bail!("the up script is empty");
    }
    if down.is_empty() {
        anyhow::bail!("the down script is empty");
    }

    let mut conn = db.org().acquire().await.context("take an org connection")?;
    let result: anyhow::Result<DryRun> = async {
        let mut tx = sqlx::Connection::begin(&mut *conn)
            .await
            .context("begin the dry run transaction")?;
        let outcome = attempt(&mut tx, &up, &down, rows).await;
        let rollback = tx
            .rollback()
            .await
            .context("roll back the dry run transaction");
        match (outcome, rollback) {
            (Ok(dry_run), Ok(())) => Ok(dry_run),
            (Err(error), _) => Err(error),
            (Ok(_), Err(error)) => Err(error),
        }
    }
    .await;
    crate::close_quietly(conn).await;
    result
}

impl Database {
    /// Tries a change inside a transaction that is always rolled back.
    pub fn dry_run(
        &self,
        up: impl Into<String>,
        down: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<DryRun>> + Send + 'static {
        let up = up.into();
        let down = down.into();
        let db = self.clone();
        self.run(async move { check(&db, &up, &down, None).await })
    }

    /// Tries a change and the row changes that go with it inside a transaction that is
    /// always rolled back.
    pub fn dry_run_with_rows(
        &self,
        up: impl Into<String>,
        down: impl Into<String>,
        rows: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<DryRun>> + Send + 'static {
        let up = up.into();
        let down = down.into();
        let rows = rows.into();
        let db = self.clone();
        self.run(async move { check(&db, &up, &down, Some(&rows)).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, name: &str, definition: &str) -> SchemaItem {
        SchemaItem {
            kind: kind.to_string(),
            name: name.to_string(),
            definition: definition.to_string(),
        }
    }

    #[test]
    fn compare_reports_added_removed_and_altered() {
        let before = vec![
            item("table", "customers", ""),
            item("column", "customers.email", "text"),
            item("column", "customers.old", "text"),
        ];
        let after = vec![
            item("table", "customers", ""),
            item("column", "customers.email", "text not null"),
            item("column", "customers.new", "integer"),
        ];

        let changes = compare(&before, &after);
        assert_eq!(
            changes,
            vec![
                SchemaChange {
                    change: ChangeKind::Altered,
                    kind: "column".to_string(),
                    name: "customers.email".to_string(),
                    before: Some("text".to_string()),
                    after: Some("text not null".to_string()),
                },
                SchemaChange {
                    change: ChangeKind::Added,
                    kind: "column".to_string(),
                    name: "customers.new".to_string(),
                    before: None,
                    after: Some("integer".to_string()),
                },
                SchemaChange {
                    change: ChangeKind::Removed,
                    kind: "column".to_string(),
                    name: "customers.old".to_string(),
                    before: Some("text".to_string()),
                    after: None,
                },
            ]
        );
    }
}
