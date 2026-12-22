//! The adapter for Codex, OpenAI's program: the models it offers, read from Codex itself.
//! The adapter itself, which runs a conversation with Codex, finds its home here in wave 2.

#![expect(dead_code, reason = "the model list uses these in the next commits")]

use std::{path::PathBuf, sync::OnceLock, time::Duration};

use blank_core::Named;
use serde_json::{Value, json};

use crate::{
    Choices,
    codex_wire::{CodexWire, Listener},
};

/// How long Codex may take to answer the handshake.
const HANDSHAKE_WAIT: Duration = Duration::from_secs(10);

/// How long Codex may take to answer one page of its model list.
const LIST_WAIT: Duration = Duration::from_secs(15);

/// The models and efforts Codex offered the first time it answered, kept for as long as
/// this process lives.
static LEARNED: OnceLock<Choices> = OnceLock::new();

/// The models and efforts Codex offers, read from Codex itself. Remembers what Codex said
/// for as long as this process lives; an empty answer is not remembered. Blocks, and may
/// take a few seconds the first time.
pub(crate) fn choices() -> Choices {
    if let Some(learned) = LEARNED.get() {
        return learned.clone();
    }
    let fresh = ask_codex();
    if fresh.models.is_empty() {
        return fresh;
    }
    LEARNED.get_or_init(|| fresh).clone()
}

/// A listener that has no use for what Codex says on its own and answers none of its
/// requests.
struct Quiet;

impl Listener for Quiet {
    fn notified(&mut self, _method: &str, _params: Value) {}

    fn asked(&mut self, _method: &str, _params: Value) -> Option<Value> {
        None
    }
}

/// Asks Codex itself which models and efforts it offers. Gives empty lists when Codex is
/// not found, cannot be started, does not answer in time, or offers nothing.
fn ask_codex() -> Choices {
    let Some(program) = find_program() else {
        return Choices::default();
    };
    let Ok(wire) = CodexWire::start(&program, None, Box::new(Quiet)) else {
        return Choices::default();
    };
    if wire.handshake(HANDSHAKE_WAIT).is_err() {
        return Choices::default();
    }
    list_all(&wire).unwrap_or_default()
}

/// Finds the program to start. For now this looks for plain `codex` on the search path;
/// wave 2 replaces this with the proper finder, as `claude::find_program` finds Claude Code.
fn find_program() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join("codex"))
        .find(|candidate| candidate.is_file())
}

/// Asks Codex for every page of its model list and turns its answer into models and
/// efforts. `None` when Codex gives no usable answer.
fn list_all(wire: &CodexWire) -> Option<Choices> {
    let mut models: Vec<Named> = Vec::new();
    let mut efforts: Vec<Named> = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let params = match &cursor {
            Some(cursor) => json!({"cursor": cursor}),
            None => json!({}),
        };
        let answer = wire.request("model/list", params, LIST_WAIT).ok()?;
        for model in answer.get("data").and_then(Value::as_array)? {
            let Some(id) = model
                .get("model")
                .and_then(Value::as_str)
                .or_else(|| model.get("id").and_then(Value::as_str))
                .filter(|id| !id.is_empty())
            else {
                continue;
            };
            if models.iter().any(|known| known.id == id) {
                continue;
            }
            let name = model
                .get("displayName")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            models.push(Named {
                id: id.to_string(),
                name: name.to_string(),
            });
            let supported = model
                .get("supportedReasoningEfforts")
                .and_then(Value::as_array);
            for option in supported.into_iter().flatten() {
                let Some(effort) = option.get("reasoningEffort").and_then(Value::as_str) else {
                    continue;
                };
                if effort.is_empty() || efforts.iter().any(|known| known.id == effort) {
                    continue;
                }
                efforts.push(Named {
                    id: effort.to_string(),
                    name: effort_name(effort),
                });
            }
        }
        let next = answer
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|next| !next.is_empty())
            .map(str::to_string);
        if next.is_none() || next == cursor {
            break;
        }
        cursor = next;
    }
    Some(Choices { models, efforts })
}

/// The name a person reads for one of Codex's efforts. Codex gives no display name for an
/// effort, only its id, so it is written plainly: `low` is `Low`, `xhigh` is `Extra high`.
fn effort_name(effort: &str) -> String {
    match effort {
        "xhigh" => "Extra high".to_string(),
        _ => {
            let mut letters = effort.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().collect::<String>() + letters.as_str(),
                None => String::new(),
            }
        }
    }
}
