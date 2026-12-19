//! The work people ask the AI for: taking a request and keeping it as a turn.

use blank_db::{Database, NewTurn};
use blank_protocol::{Ask, Asked, Failure, code};

use crate::shared::Shared;

/// How much a person can ask at once, in bytes.
const MOST_WORDS: usize = 64 * 1024;

/// How many things in view a request can name.
const MOST_THINGS: usize = 16;

/// How much the things in view can come to, in bytes, written as JSON.
const MOST_CONTEXT: usize = 64 * 1024;

/// Takes a request for the AI and keeps it as a turn that waits. A request that was kept
/// before gives its turn back, and nothing is added.
pub(crate) async fn say(shared: &Shared, db: &Database, ask: Ask) -> Result<Asked, Failure> {
    if !is_request_id(&ask.request) {
        return Err(refused(
            "A request needs an id of 8 to 64 letters, digits, - or _.",
        ));
    }
    if ask.text.trim().is_empty() {
        return Err(refused("A request needs some words."));
    }
    if ask.text.len() > MOST_WORDS {
        return Err(refused("That is too much to ask at once."));
    }
    if ask.text.contains('\0') {
        return Err(refused("That text holds a character Blank cannot keep."));
    }
    if ask.context.len() > MOST_THINGS {
        return Err(refused("A request can name at most 16 things in view."));
    }
    let context = serde_json::to_string(&ask.context)
        .map_err(|error| Failure::new(code::FAILED, error.to_string()))?;
    if context.len() > MOST_CONTEXT {
        return Err(refused("What is in view is too much to send along."));
    }

    // Only how much was asked is logged, never the words.
    let length = ask.text.chars().count();
    let things = ask.context.len();
    let new = NewTurn {
        request: ask.request,
        thread: ask.thread,
        agent: shared.agent().to_string(),
        said: ask.text,
        context,
    };
    let turn = db.add_turn(new).await.map_err(|error| {
        let reason = format!("{error:#}");
        tracing::error!(%reason, "a request could not be kept");
        Failure::new(code::FAILED, reason)
    })?;
    tracing::info!(
        turn = turn.id,
        thread = turn.thread,
        length,
        things,
        "a request is kept as a turn"
    );
    let asked = Asked {
        turn: turn.id,
        thread: turn.thread,
    };
    shared.keep(turn);
    shared.tell_status();
    Ok(asked)
}

/// Whether `id` can be a request's id: 8 to 64 letters, digits, `-` or `_`.
fn is_request_id(id: &str) -> bool {
    (8..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The failure that says a request cannot be taken as it is.
fn refused(why: &str) -> Failure {
    Failure::new(code::INVALID_PARAMS, why)
}
