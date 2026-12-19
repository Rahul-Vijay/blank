//! Where an AI reaches Blank's tools: an endpoint that speaks the Model Context Protocol
//! and answers every message with plain JSON.

use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

use crate::shared::Shared;

/// The path of the endpoint.
pub(crate) const PATH: &str = "/mcp";

/// The versions of the Model Context Protocol the endpoint speaks, newest first.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

/// JSON-RPC's own codes for a message that cannot be answered.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Answers one message from an AI's program.
pub(crate) async fn answer(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // A browser always says which page a request comes from, and an AI's program never
    // does. A request that says so is a web page reaching for the workspace.
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let shown = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if !shown.is_some_and(|shown| shared.opens_tools(shown)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let message = match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(message)) => message,
        Ok(_) => {
            let why = "Blank takes one message at a time.";
            return say(
                StatusCode::BAD_REQUEST,
                refusal(Value::Null, INVALID_REQUEST, why),
            );
        }
        Err(_) => {
            return say(
                StatusCode::BAD_REQUEST,
                refusal(Value::Null, PARSE_ERROR, "That is not JSON."),
            );
        }
    };
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str);
    let (Some(id), Some(method)) = (id, method) else {
        // A notice, or an answer to something Blank never asked. There is nothing to say.
        return StatusCode::ACCEPTED.into_response();
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => Ok(hello(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": [] })),
        "tools/call" => Err((
            INVALID_PARAMS,
            format!("Blank has no tool named {}.", tool_name(&params)),
        )),
        _ => Err((
            METHOD_NOT_FOUND,
            format!("Blank has no method named {method}."),
        )),
    };
    let reply = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, why)) => refusal(id, code, &why),
    };
    say(StatusCode::OK, reply)
}

/// What an AI's program is told when it says hello: the version to speak, and that there
/// are tools.
fn hello(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|asked| VERSIONS.contains(asked))
        .unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "blank", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// The tool a call names.
fn tool_name(params: &Value) -> &str {
    params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// A message that says why another one could not be answered.
fn refusal(id: Value, code: i64, why: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
}

/// Sends a message back as JSON.
fn say(status: StatusCode, message: Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        message.to_string(),
    )
        .into_response()
}
