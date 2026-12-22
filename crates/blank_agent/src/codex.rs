//! The adapter for Codex, OpenAI's program: the models it offers, read from Codex itself.
//! The adapter itself, which runs a conversation with Codex, finds its home here in wave 2.

#![expect(dead_code, reason = "the model list uses these in the next commits")]

use std::{path::PathBuf, time::Duration};

use blank_core::Named;
use serde_json::{Value, json};

use crate::{Choices, codex_wire::CodexWire};

/// How long Codex may take to answer one page of its model list.
const LIST_WAIT: Duration = Duration::from_secs(15);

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
