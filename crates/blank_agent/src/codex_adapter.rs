//! Runs a request on Codex: starts `codex app-server`, keeps one conversation, and tells
//! the session how each turn goes.

use std::time::Duration;

use blank_core::TurnFailure;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{
    claude::prompt_text,
    codex::find_program,
    codex_wire::{CodexWire, Listener},
    session::{Command as Job, Ending, Event, How, Session, Start, TurnInput, Wires},
};

const WAIT: Duration = Duration::from_secs(60);
const TURN_WAIT: Duration = Duration::from_secs(600);
const NOT_INSTALLED: &str = "Codex is not installed on this computer.";
const NOT_STARTED: &str = "Codex could not be started.";
const DID_NOT_START: &str = "Codex did not start.";
const NO_ANSWER: &str = "Codex did not answer.";
const STOPPED: &str = "Codex stopped before it finished.";
const COULD_NOT_DO: &str = "Codex could not do this.";

struct Relay(mpsc::UnboundedSender<(String, Value)>);

impl Listener for Relay {
    fn notified(&mut self, method: &str, params: Value) {
        let _ = self.0.send((method.to_string(), params));
    }

    fn asked(&mut self, method: &str, params: Value) -> Option<Value> {
        approval_answer(method, &params)
    }
}

/// How Blank answers a request from Codex that waits for a person: it never runs Codex's
/// own tools, but a tool of Blank's own server may run, and questions are cancelled.
fn approval_answer(method: &str, params: &Value) -> Option<Value> {
    match method {
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
            Some(json!({"decision": "decline"}))
        }
        "item/permissions/requestApproval" => Some(json!({"permissions": {}, "scope": "turn"})),
        "mcpServer/elicitation/request" => {
            let server = params.get("serverName").and_then(Value::as_str);
            let mode = params.get("mode").and_then(Value::as_str);
            let action = if mode == Some("url") {
                "cancel"
            } else if server == Some("blank") {
                "accept"
            } else {
                "decline"
            };
            Some(json!({"action": action}))
        }
        "item/tool/requestUserInput" => Some(json!({"answers": {}})),
        _ => None,
    }
}

struct Program {
    wire: CodexWire,
    seen: mpsc::UnboundedReceiver<(String, Value)>,
    thread: String,
}

pub(super) fn open(start: Start) -> Session {
    let (session, wires) = Session::pair();
    tokio::spawn(run(start, wires));
    session
}

async fn run(start: Start, wires: Wires) {
    let Wires {
        mut commands,
        events,
    } = wires;
    let mut program: Option<Program> = None;
    loop {
        let command = match program.as_ref() {
            Some(running) => tokio::select! {
                command = commands.recv() => command,
                _ = running.wire.until_gone() => None,
            },
            None => commands.recv().await,
        };
        let Some(command) = command else {
            break;
        };
        let Job::Turn(input) = command else { continue };
        if program.is_none() {
            match start_program(&start, &events).await {
                Ok(started) => program = Some(started),
                Err(ending) => {
                    let _ = events.send(Event::Ended(ending));
                    return;
                }
            }
        }
        let Some(running) = program.as_mut() else {
            break;
        };
        let Some(ending) = ask(&events, running, &start, &input, &mut commands).await else {
            break;
        };
        if ending.reusable {
            if events.send(Event::Ended(ending)).is_err() {
                break;
            }
        } else {
            stop(program.take()).await;
            drop(commands);
            let _ = events.send(Event::Ended(ending));
            return;
        }
    }
    stop(program.take()).await;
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

async fn ask(
    events: &mpsc::UnboundedSender<Event>,
    program: &mut Program,
    start: &Start,
    input: &TurnInput,
    commands: &mut mpsc::UnboundedReceiver<Job>,
) -> Option<Ending> {
    let _ = events.send(Event::Activity("think".to_string()));
    let mut params = json!({
        "threadId": program.thread,
        "input": [{"type": "text", "text": prompt_text(input)}],
        "approvalPolicy": "on-request",
        "sandboxPolicy": {"type": "readOnly", "networkAccess": false},
    });
    if let Some(folder) = &start.folder {
        params["cwd"] = json!(folder);
    }
    if let Some(model) = &start.model {
        params["model"] = json!(model);
    }
    let answer = match program.wire.request_async("turn/start", params, WAIT).await {
        Ok(answer) => answer,
        Err(_) => return Some(failed_closed(TurnFailure::Agent, NO_ANSWER)),
    };
    let turn = answer
        .pointer("/turn/id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let deadline = tokio::time::Instant::now() + TURN_WAIT;
    loop {
        tokio::select! {
            command = commands.recv() => { command.as_ref()?; },
            notice = program.seen.recv() => match notice {
                None => return Some(failed_closed(TurnFailure::Agent, STOPPED)),
                Some((method, params))
                    if method == "turn/completed"
                        && params.pointer("/turn/id").and_then(Value::as_str) == Some(turn) =>
                {
                    return Some(turn_ending(&params));
                }
                Some(_) => {}
            },
            _ = tokio::time::sleep_until(deadline) => {
                return Some(failed_closed(TurnFailure::Agent, NO_ANSWER));
            }
        }
    }
}

fn turn_ending(params: &Value) -> Ending {
    match params.pointer("/turn/status").and_then(Value::as_str) {
        Some("completed") => {
            let text = params
                .pointer("/turn/items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .rev()
                .find_map(|item| {
                    (item.get("type").and_then(Value::as_str) == Some("agentMessage"))
                        .then(|| item.get("text").and_then(Value::as_str))
                        .flatten()
                })
                .unwrap_or_default();
            Ending {
                how: How::Completed,
                words: Some(text.to_string()),
                reusable: true,
            }
        }
        Some("interrupted") => Ending {
            how: How::Stopped,
            words: None,
            reusable: true,
        },
        _ => {
            let words = params
                .pointer("/turn/error/message")
                .and_then(Value::as_str)
                .filter(|words| !words.is_empty())
                .unwrap_or(COULD_NOT_DO);
            Ending {
                how: How::Failed(TurnFailure::Agent),
                words: Some(words.to_string()),
                reusable: true,
            }
        }
    }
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
