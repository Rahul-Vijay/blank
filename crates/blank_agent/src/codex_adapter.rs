//! Runs a request on Codex: starts `codex app-server`, keeps one conversation, and tells
//! the session how each turn goes.

use std::time::Duration;

use blank_core::TurnFailure;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{
    codex::find_program,
    codex_wire::{CodexWire, Listener},
    session::{Ending, Event, How, Start},
};

const WAIT: Duration = Duration::from_secs(60);
const NOT_INSTALLED: &str = "Codex is not installed on this computer.";
const NOT_STARTED: &str = "Codex could not be started.";
const DID_NOT_START: &str = "Codex did not start.";

struct Relay(mpsc::UnboundedSender<(String, Value)>);

impl Listener for Relay {
    fn notified(&mut self, method: &str, params: Value) {
        let _ = self.0.send((method.to_string(), params));
    }

    fn asked(&mut self, _method: &str, _params: Value) -> Option<Value> {
        None
    }
}

struct Program {
    wire: CodexWire,
    seen: mpsc::UnboundedReceiver<(String, Value)>,
    thread: String,
}

async fn start_program(
    start: &Start,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Program, Ending> {
    let Some(path) = find_program(start.program.as_deref()) else {
        return Err(failed_closed(TurnFailure::NotInstalled, NOT_INSTALLED));
    };
    if let Some(folder) = &start.folder
        && std::fs::create_dir_all(folder).is_err()
    {
        return Err(failed_closed(TurnFailure::Agent, NOT_STARTED));
    }
    let (seen_tx, seen) = mpsc::unbounded_channel();
    let wire = CodexWire::start(&path, start.folder.as_deref(), Box::new(Relay(seen_tx)))
        .map_err(|_| failed_closed(TurnFailure::Agent, NOT_STARTED))?;
    wire.handshake_async(WAIT)
        .await
        .map_err(|_| failed_closed(TurnFailure::Agent, DID_NOT_START))?;
    let mut params = json!({
        "approvalPolicy": "on-request",
        "approvalsReviewer": "user",
        "sandbox": "read-only",
    });
    if let Some(folder) = &start.folder {
        params["cwd"] = json!(folder);
    }
    if let Some(model) = &start.model {
        params["model"] = json!(model);
    }
    let answer = wire
        .request_async("thread/start", params, WAIT)
        .await
        .map_err(|_| failed_closed(TurnFailure::Agent, DID_NOT_START))?;
    let Some(thread) = answer
        .pointer("/thread/id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
    else {
        return Err(failed_closed(TurnFailure::Agent, DID_NOT_START));
    };
    let _ = events.send(Event::Named(thread.clone()));
    Ok(Program { wire, seen, thread })
}

async fn stop(program: Option<Program>) {
    if let Some(program) = program {
        let _ = tokio::task::spawn_blocking(move || drop(program)).await;
    }
}

fn failed_closed(failure: TurnFailure, words: &str) -> Ending {
    Ending {
        how: How::Failed(failure),
        words: Some(words.to_string()),
        reusable: false,
    }
}
