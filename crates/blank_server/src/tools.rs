//! Blank's tools for an AI: what each is called, what it takes and what it does.

use blank_db::{ChangeKind, Database, DryRun, MOST_READ_ROWS, ReadOutcome};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::manual;

/// How much a tool says at most, in characters. What is longer is cut, and the AI is told.
const MOST_SAID: usize = 80_000;

/// How many rows a read gives when the AI does not say.
const USUAL_ROWS: u32 = 100;

/// The longest SQL text or list of row changes a tool takes, in bytes.
const MOST_WRITTEN: usize = 64 * 1024;

/// How many things a trial names one by one. The rest are counted.
const MOST_NAMED: usize = 40;

/// What a tool says back to the AI.
pub(crate) struct Said {
    pub(crate) text: String,
    /// Whether the tool refused or failed. The AI is told so.
    pub(crate) refused: bool,
}

impl Said {
    /// What a tool says when it did what was asked.
    fn yes(text: impl Into<String>) -> Said {
        Said {
            text: clip(text.into()),
            refused: false,
        }
    }

    /// What a tool says when it did not, and why.
    pub(crate) fn no(why: impl Into<String>) -> Said {
        Said {
            text: clip(why.into()),
            refused: true,
        }
    }
}

/// One tool, as an AI is told of it.
struct Tool {
    name: &'static str,
    /// What the tool is for, and when to use it.
    description: &'static str,
    /// What it takes, as a JSON schema.
    takes: fn() -> Value,
}

/// The tools, in the order an AI is told of them.
const TOOLS: &[Tool] = &[
    Tool {
        name: "guide",
        description: "The manual for working in this workspace. Call it first, without \
                      arguments: it says what a workspace is, what a person sees, and how \
                      to work here. With about it gives one topic in full: lists, sheets, \
                      facts, changes, rows or cards. Read a topic before you write what it \
                      covers.",
        takes: guide_takes,
    },
    Tool {
        name: "workspace",
        description: "Reads what the workspace has. Without arguments it gives the map: every \
                      table with its columns and rules, the lists in the order of the top bar, \
                      the sheets, the facts the workspace handles, and its other views and \
                      functions. With show it gives one thing in full, as the SQL statements \
                      that make it. Call it before you read rows or prepare a change.",
        takes: workspace_takes,
    },
    Tool {
        name: "read",
        description: "Runs one SQL query that reads the workspace and gives its rows, each as \
                      one JSON object on a line of its own. The query runs inside a read-only \
                      transaction as the workspace's own role: it sees everything in the \
                      schema org and can change nothing. Write every name with its schema, as \
                      in org.customers. It gives 100 rows unless limit says otherwise, and \
                      never more than 500.",
        takes: read_takes,
    },
    Tool {
        name: "try_change",
        description: "Tries a change to the workspace's structure and keeps nothing. up is the \
                      SQL script that makes the change and down the script that undoes it. \
                      Blank runs up and then down inside a transaction that is rolled back, \
                      and says what the change would add, remove or alter, or why it cannot \
                      be used. Read the guide on changes first. Call this until the change \
                      passes, then call propose_change.",
        takes: try_change_takes,
    },
];

/// The tools, as an AI's program is told of them.
pub(crate) fn list() -> Value {
    TOOLS
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": (tool.takes)(),
            })
        })
        .collect()
}

/// Whether there is a tool with this name.
pub(crate) fn has(name: &str) -> bool {
    TOOLS.iter().any(|tool| tool.name == name)
}

/// Runs the tool named `name` with what it was called with.
pub(crate) async fn call(db: &Database, name: &str, given: Value) -> Said {
    match name {
        "guide" => guide(given),
        "workspace" => workspace(db, given).await,
        "read" => read(db, given).await,
        "try_change" => try_change(db, given).await,
        _ => Said::no(format!("Blank has no tool named {name}.")),
    }
}

/// Reads what a tool was called with. When that is not what the tool takes, gives what
/// the tool says instead.
fn arguments<T: DeserializeOwned>(given: Value) -> Result<T, Said> {
    serde_json::from_value(given)
        .map_err(|error| Said::no(format!("The arguments are not right: {error}")))
}

/// What a tool says when Blank itself could not do its part.
fn broke(error: anyhow::Error) -> Said {
    // Only what Blank was doing is logged. The rest may hold what the AI wrote.
    tracing::warn!(doing = %error, "a tool could not do its part");
    Said::no(format!("Blank could not do that: {error:#}"))
}

/// Cuts what a tool says to what an AI can take in, and says so when it does.
fn clip(mut text: String) -> String {
    if let Some((at, _)) = text.char_indices().nth(MOST_SAID) {
        text.truncate(at);
        text.push_str("\n(The rest was cut: it is too long to give whole.)");
    }
    text
}

/// Checks a text an AI wrote before Blank takes it: it must say something, be no longer
/// than `most` bytes, and hold no character the database cannot keep.
fn written(what: &str, text: &str, most: usize) -> Result<(), Said> {
    if text.trim().is_empty() {
        return Err(Said::no(format!("{what} is empty.")));
    }
    if text.len() > most {
        return Err(Said::no(format!(
            "{what} is too long. Blank takes up to {most} bytes."
        )));
    }
    if text.contains('\0') {
        return Err(Said::no(format!(
            "{what} holds a character that cannot be kept."
        )));
    }
    Ok(())
}

/// What the `workspace` tool takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceAsked {
    #[serde(default)]
    show: Option<String>,
}

fn workspace_takes() -> Value {
    json!({
        "type": "object",
        "properties": {
            "show": {
                "type": "string",
                "description": "The name of one thing to see in full, as the map writes it: \
                                a table, a view, a function or a type. Leave it out for the map.",
            },
        },
        "additionalProperties": false,
    })
}

/// Gives the workspace's map, or one of its things in full.
async fn workspace(db: &Database, given: Value) -> Said {
    let asked: WorkspaceAsked = match arguments(given) {
        Ok(asked) => asked,
        Err(said) => return said,
    };
    let show = asked.show.as_deref().map(str::trim).unwrap_or_default();
    if show.is_empty() {
        return match db.workspace_map().await {
            Ok(map) => Said::yes(map),
            Err(error) => broke(error),
        };
    }
    // The map writes a name with its schema, and a function with what it takes.
    let name = show.strip_prefix("org.").unwrap_or(show);
    let name = name.split('(').next().unwrap_or(name);
    let name = name.trim().trim_matches('"');
    match db.workspace_item(name).await {
        Ok(Some(item)) => Said::yes(item),
        Ok(None) => Said::yes(format!("The workspace has nothing named {name}.")),
        Err(error) => broke(error),
    }
}

/// What the `guide` tool takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideAsked {
    #[serde(default)]
    about: Option<String>,
}

fn guide_takes() -> Value {
    json!({
        "type": "object",
        "properties": {
            "about": {
                "type": "string",
                "description": "One topic: lists, sheets, facts, changes, rows or cards. \
                                Leave it out for where the manual begins.",
            },
        },
        "additionalProperties": false,
    })
}

/// Gives the manual: where it begins, or one of its topics.
fn guide(given: Value) -> Said {
    let asked: GuideAsked = match arguments(given) {
        Ok(asked) => asked,
        Err(said) => return said,
    };
    let about = asked.about.as_deref().map(str::trim).unwrap_or_default();
    if about.is_empty() {
        return Said::yes(manual::start());
    }
    match manual::topic(about) {
        Some(text) => Said::yes(text),
        None => Said::no(format!(
            "The guide has no topic named {about}. Its topics are {}.",
            manual::topics()
        )),
    }
}

/// What the `read` tool takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadAsked {
    sql: String,
    #[serde(default)]
    limit: Option<u32>,
}

fn read_takes() -> Value {
    json!({
        "type": "object",
        "properties": {
            "sql": {
                "type": "string",
                "description": "One query that gives rows: a SELECT, or a WITH that ends in one.",
            },
            "limit": {
                "type": "integer",
                "minimum": 1,
                "maximum": MOST_READ_ROWS,
                "description": "The most rows to give. 100 when left out.",
            },
        },
        "required": ["sql"],
        "additionalProperties": false,
    })
}

/// Runs one query that reads the workspace, and gives its rows.
async fn read(db: &Database, given: Value) -> Said {
    let asked: ReadAsked = match arguments(given) {
        Ok(asked) => asked,
        Err(said) => return said,
    };
    if let Err(said) = written("The query", &asked.sql, MOST_WRITTEN) {
        return said;
    }
    let limit = asked.limit.unwrap_or(USUAL_ROWS).clamp(1, MOST_READ_ROWS);
    match db.read_rows(asked.sql, limit).await {
        Ok(ReadOutcome::Rows(read)) => {
            if read.rows.is_empty() {
                return Said::yes("(no rows)");
            }
            let mut text = read.rows.join("\n");
            if read.more {
                text.push_str(&format!(
                    "\n(There are more rows. These are the first {}.)",
                    read.rows.len()
                ));
            }
            if read.cut {
                text.push_str("\n(A row was too long and was cut, so it is not whole JSON.)");
            }
            Said::yes(text)
        }
        Ok(ReadOutcome::Refused(why)) => Said::no(format!("The query was refused: {why}")),
        Err(error) => broke(error),
    }
}

/// The two scripts of a change to the structure.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeAsked {
    up: String,
    down: String,
}

fn try_change_takes() -> Value {
    json!({
        "type": "object",
        "properties": {
            "up": {
                "type": "string",
                "description": "The SQL script that makes the change.",
            },
            "down": {
                "type": "string",
                "description": "The SQL script that undoes it and leaves the workspace \
                                exactly as it was.",
            },
        },
        "required": ["up", "down"],
        "additionalProperties": false,
    })
}

/// Tries a change to the structure and its undo, and says what the change would do.
async fn try_change(db: &Database, given: Value) -> Said {
    let asked: ChangeAsked = match arguments(given) {
        Ok(asked) => asked,
        Err(said) => return said,
    };
    if let Err(said) = scripts(&asked.up, &asked.down) {
        return said;
    }
    match db.dry_run(asked.up, asked.down).await {
        Ok(trial) => match trial.problem() {
            Some(problem) => Said::no(refused_change(&problem, &trial)),
            None => Said::yes(format!(
                "The change works, and its undo puts everything back.\n{}",
                would(&trial)
            )),
        },
        Err(error) => broke(error),
    }
}

/// Checks the two scripts of a change before Blank tries them.
fn scripts(up: &str, down: &str) -> Result<(), Said> {
    written("The up script", up, MOST_WRITTEN)?;
    written("The down script", down, MOST_WRITTEN)
}

/// What a change would do to the structure, one thing on a line.
fn would(trial: &DryRun) -> String {
    if trial.changes.is_empty() {
        return "It would change nothing in the workspace's structure.".to_string();
    }
    let mut lines = vec!["It would:".to_string()];
    for change in trial.changes.iter().take(MOST_NAMED) {
        let verb = match change.change {
            ChangeKind::Added => "add",
            ChangeKind::Removed => "remove",
            ChangeKind::Altered => "alter",
        };
        lines.push(format!("- {verb} {} {}", change.kind, change.name));
    }
    if trial.changes.len() > MOST_NAMED {
        lines.push(format!("- and {} more", trial.changes.len() - MOST_NAMED));
    }
    lines.join("\n")
}

/// Why a change cannot be used, with what it would have done when the trial got that far.
fn refused_change(problem: &str, trial: &DryRun) -> String {
    if trial.changes.is_empty() {
        problem.to_string()
    } else {
        format!("{problem}\n{}", would(trial))
    }
}
