//! The work people ask the AI for: taking a request, keeping it as a turn, and running the
//! turns one at a time.

use std::{collections::HashMap, sync::Arc, time::Duration};

use blank_agent::{Ending, Event, How, Session, Start, TurnInput};
use blank_core::{Turn, TurnFailure, TurnState};
use blank_db::{Database, NewTurn, TurnEnd, TurnWork};
use blank_protocol::{Ask, Asked, Failure, Notice, code};
use tokio::{sync::mpsc, time::Instant};

use crate::shared::{Nudge, Shared};

/// How much a person can ask at once, in bytes.
const MOST_WORDS: usize = 64 * 1024;

/// How many things in view a request can name.
const MOST_THINGS: usize = 16;

/// How much the things in view can come to, in bytes, written as JSON.
const MOST_CONTEXT: usize = 64 * 1024;

/// How long a session with an AI is kept after its last turn, so that the next turn of the
/// same conversation starts at once.
const IDLE_CLOSE: Duration = Duration::from_secs(120);

/// How many sessions are kept open at most.
const KEPT_SESSIONS: usize = 2;

/// How much of the AI's last words, or of what went wrong, is kept with a turn, in
/// characters.
const MOST_KEPT_WORDS: usize = 2000;

/// How long a code for what the AI is doing can be, in characters.
const MOST_ACTIVITY: usize = 64;

/// What a turn says went wrong when its AI went away without a word.
const AI_GONE: &str = "The AI stopped before it finished.";

/// A session that is kept open for the next turn of its conversation.
struct Kept {
    session: Session,
    /// When its last turn ended.
    since: Instant,
}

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
    shared.nudge(Nudge::Work);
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

/// Runs the turns that wait, one at a time, for as long as the server runs.
pub(crate) async fn work(shared: Arc<Shared>, mut nudges: mpsc::UnboundedReceiver<Nudge>) {
    // The sessions that are kept open, by thread.
    let mut sessions: HashMap<i64, Kept> = HashMap::new();
    loop {
        // Everything that waits is run before the worker rests.
        while let Some(db) = shared.database() {
            match db.claim_turn().await {
                Ok(Some(next)) => run(&shared, &db, &mut sessions, next).await,
                Ok(None) => break,
                Err(error) => {
                    tracing::error!(reason = %format!("{error:#}"), "the next turn could not be taken");
                    break;
                }
            }
        }
        // It rests until it is told something, and wakes now and then to let go of the
        // sessions nobody came back to.
        if let Ok(None) = tokio::time::timeout(IDLE_CLOSE, nudges.recv()).await {
            // Nobody is left to tell it anything.
            return;
        }
        sessions.retain(|_, kept| kept.since.elapsed() < IDLE_CLOSE);
    }
}

/// Runs one turn on its conversation's AI, and keeps how it went.
async fn run(shared: &Shared, db: &Database, sessions: &mut HashMap<i64, Kept>, next: TurnWork) {
    let TurnWork {
        turn,
        agent,
        session: named,
        said,
        context,
    } = next;
    let thread = turn.thread;
    tracing::info!(turn = turn.id, thread, %agent, "a turn begins");
    shared.keep(turn.clone());
    shared.tell_status();

    // The conversation's session if it is still open, or else a new one.
    let kept = sessions
        .remove(&thread)
        .map(|kept| kept.session)
        .filter(Session::is_open);
    let opened = kept.or_else(|| blank_agent::open(&agent, Start { session: named }));
    let Some(mut session) = opened else {
        let error = format!("This copy of Blank cannot run the AI named {agent}.");
        end(shared, db, turn, failed(TurnFailure::Agent, Some(error))).await;
        return;
    };
    let ending = if session.turn(TurnInput { said, context }) {
        follow(shared, db, &mut session, turn.id, thread).await
    } else {
        // The session went away before it could be handed the request.
        None
    };
    let reusable = ending.as_ref().is_some_and(|ending| ending.reusable);
    end(shared, db, turn, turn_end(ending)).await;
    if reusable {
        keep_session(sessions, thread, session);
    }
}

/// Follows a turn until it is over, and keeps what the AI says it is doing. `None` when
/// the session went away before it said how the turn ended.
async fn follow(
    shared: &Shared,
    db: &Database,
    session: &mut Session,
    id: i64,
    thread: i64,
) -> Option<Ending> {
    loop {
        let event = session.next().await?;
        if let Some(ending) = heard(shared, db, id, thread, event).await {
            return Some(ending);
        }
    }
}

/// Keeps what a session tells about its turn. Gives the ending once the turn is over.
async fn heard(
    shared: &Shared,
    db: &Database,
    id: i64,
    thread: i64,
    event: Event,
) -> Option<Ending> {
    match event {
        Event::Activity(activity) => {
            let activity = clip(activity, MOST_ACTIVITY);
            match db.set_turn_activity(id, Some(activity)).await {
                Ok(Some(turn)) => {
                    shared.keep(turn);
                    shared.tell_status();
                }
                // The turn does not run any more. There is nothing to tell.
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(turn = id, reason = %format!("{error:#}"), "what a turn is doing could not be kept")
                }
            }
            None
        }
        Event::Named(name) => {
            if let Err(error) = db.name_thread(thread, name).await {
                tracing::warn!(thread, reason = %format!("{error:#}"), "the AI's name for a conversation could not be kept");
            }
            None
        }
        Event::Ended(ending) => Some(ending),
    }
}

/// Ends a turn: keeps how it went, and tells the app.
async fn end(shared: &Shared, db: &Database, turn: Turn, how: TurnEnd) {
    // The AI's words are not logged, only how the turn ended.
    tracing::info!(
        turn = turn.id,
        state = how.state.code(),
        failure = how.failure.map_or("none", TurnFailure::code),
        "a turn is over"
    );
    // What the app is told if the database cannot keep the ending: the turn must not seem
    // to run on.
    let told = Turn {
        state: how.state,
        activity: None,
        summary: how.summary.clone(),
        failure: how.failure,
        error: how.error.clone(),
        ..turn
    };
    let kept = match db.end_turn(told.id, how).await {
        Ok(Some(kept)) => kept,
        Ok(None) => {
            tracing::warn!(turn = told.id, "a turn that ended was not running");
            told
        }
        Err(error) => {
            tracing::error!(turn = told.id, reason = %format!("{error:#}"), "how a turn ended could not be kept");
            told
        }
    };
    shared.keep(kept);
    shared.tell_status();
    // The AI may have changed what the workspace holds.
    shared.tell(Notice::Changed);
}

/// How a turn ended, as the database keeps it. `None` is a session that went away without
/// a word.
fn turn_end(ending: Option<Ending>) -> TurnEnd {
    match ending {
        Some(Ending {
            how: How::Completed,
            words,
            ..
        }) => TurnEnd {
            state: TurnState::Completed,
            summary: words.map(|words| clip(words, MOST_KEPT_WORDS)),
            failure: None,
            error: None,
        },
        Some(Ending {
            how: How::Stopped, ..
        }) => TurnEnd {
            state: TurnState::Stopped,
            summary: None,
            failure: None,
            error: None,
        },
        Some(Ending {
            how: How::Failed(failure),
            words,
            ..
        }) => failed(failure, words),
        None => failed(TurnFailure::Agent, Some(AI_GONE.to_string())),
    }
}

/// The ending of a turn that could not be done.
fn failed(failure: TurnFailure, error: Option<String>) -> TurnEnd {
    TurnEnd {
        state: TurnState::Failed,
        summary: None,
        failure: Some(failure),
        error: error.map(|error| clip(error, MOST_KEPT_WORDS)),
    }
}

/// The first `most` characters of a text.
fn clip(mut text: String, most: usize) -> String {
    if let Some((at, _)) = text.char_indices().nth(most) {
        text.truncate(at);
    }
    text
}

/// Keeps a session for the next turn of its conversation. With too many, the one kept
/// longest is let go of.
fn keep_session(sessions: &mut HashMap<i64, Kept>, thread: i64, session: Session) {
    sessions.insert(
        thread,
        Kept {
            session,
            since: Instant::now(),
        },
    );
    while sessions.len() > KEPT_SESSIONS {
        let oldest = sessions
            .iter()
            .min_by_key(|(_, kept)| kept.since)
            .map(|(thread, _)| *thread);
        let Some(oldest) = oldest else {
            break;
        };
        sessions.remove(&oldest);
    }
}
