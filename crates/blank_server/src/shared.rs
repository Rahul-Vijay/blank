//! What every connection to the server shares.

use std::sync::{Mutex, RwLock};

use blank_core::{Turn, TurnState};
use blank_db::Database;
use blank_protocol::{Notice, Status, WorkspacePhase};
use rand::{RngExt, distr::Alphanumeric};
use tokio::sync::{broadcast, mpsc};

/// How many notices a connection may fall behind before it is told to read everything
/// again.
const NOTICE_ROOM: usize = 64;

/// How many turns that are over the app is told of. Turns that are not over are all told.
pub(crate) const KEPT_TURNS: u32 = 8;

/// What the worker that runs the turns is told.
pub(crate) enum Nudge {
    /// A turn waits to be run.
    Work,
    /// The turn with this id is to be stopped, if it is the one that runs.
    Stop(i64),
}

/// Where the workspace stands.
enum Workspace {
    Opening,
    Open(Database),
    /// It could not be opened. The text says why.
    Failed(String),
    Closed,
}

/// What every connection shares: the secret, the workspace and the notices.
pub(crate) struct Shared {
    /// What the app shows to be let in.
    secret: String,
    /// The AI that what people ask for runs on, by the name of its adapter.
    agent: String,
    workspace: RwLock<Workspace>,
    /// The day the app was last told, as Today's title says it. `None` until it asked.
    day: Mutex<Option<String>>,
    /// The work asked of the AI, as the app is told it: what is not over and the last of
    /// what is, oldest first.
    turns: Mutex<Vec<Turn>>,
    notices: broadcast::Sender<Notice>,
    /// Where the worker that runs the turns is told of work.
    nudges: mpsc::UnboundedSender<Nudge>,
    /// What the sessions with an AI show to reach Blank's tools: one secret for each.
    tool_passes: Mutex<Vec<String>>,
}

impl Shared {
    pub(crate) fn new(
        secret: String,
        agent: String,
        nudges: mpsc::UnboundedSender<Nudge>,
    ) -> Shared {
        let (notices, _) = broadcast::channel(NOTICE_ROOM);
        Shared {
            secret,
            agent,
            workspace: RwLock::new(Workspace::Opening),
            day: Mutex::new(None),
            turns: Mutex::new(Vec::new()),
            notices,
            nudges,
            tool_passes: Mutex::new(Vec::new()),
        }
    }

    /// Whether `shown` is the secret the app was given.
    pub(crate) fn lets_in(&self, shown: &str) -> bool {
        same(shown.as_bytes(), self.secret.as_bytes())
    }

    /// The AI that what people ask for runs on, by the name of its adapter.
    pub(crate) fn agent(&self) -> &str {
        &self.agent
    }

    /// Takes the database that was started and the turns it holds, or the reason the
    /// workspace could not be opened, and tells the app.
    pub(crate) fn opened(&self, started: anyhow::Result<(Database, Vec<Turn>)>) {
        let workspace = match started {
            Ok((db, turns)) => {
                tracing::info!("the workspace is open");
                *self.turns.lock().unwrap() = turns;
                Workspace::Open(db)
            }
            Err(error) => {
                let reason = format!("{error:#}");
                tracing::error!(%reason, "the workspace could not be opened");
                Workspace::Failed(reason)
            }
        };
        *self.workspace.write().unwrap() = workspace;
        self.tell_status();
    }

    /// Where the server stands.
    pub(crate) fn status(&self) -> Status {
        let workspace = match &*self.workspace.read().unwrap() {
            Workspace::Opening => WorkspacePhase::Opening,
            Workspace::Open(_) => WorkspacePhase::Open,
            Workspace::Failed(reason) => WorkspacePhase::Failed {
                reason: reason.clone(),
            },
            Workspace::Closed => WorkspacePhase::Failed {
                reason: "The workspace is closed.".to_string(),
            },
        };
        Status {
            workspace,
            turns: self.turns.lock().unwrap().clone(),
        }
    }

    /// The database, once the workspace is open.
    pub(crate) fn database(&self) -> Option<Database> {
        match &*self.workspace.read().unwrap() {
            Workspace::Open(db) => Some(db.clone()),
            _ => None,
        }
    }

    /// Keeps a turn as it stands now, for the app to be told. A turn never goes back: news
    /// that is older than what is known is passed over. Of the turns that are over only the
    /// last few are kept.
    pub(crate) fn keep(&self, turn: Turn) {
        let mut turns = self.turns.lock().unwrap();
        match turns.iter().position(|known| known.id >= turn.id) {
            Some(at) if turns[at].id == turn.id => {
                if rank(turn.state) >= rank(turns[at].state) {
                    turns[at] = turn;
                }
            }
            Some(at) => turns.insert(at, turn),
            None => turns.push(turn),
        }
        let mut over = turns.iter().filter(|turn| turn.state.is_over()).count();
        turns.retain(|turn| {
            let goes = turn.state.is_over() && over > KEPT_TURNS as usize;
            if goes {
                over -= 1;
            }
            !goes
        });
    }

    /// Tells the app where the server stands now.
    pub(crate) fn tell_status(&self) {
        self.tell(Notice::Status(self.status()));
    }

    /// Tells the worker that runs the turns something. Once it is gone, nobody hears it.
    pub(crate) fn nudge(&self, nudge: Nudge) {
        let _ = self.nudges.send(nudge);
    }

    /// Makes a pass to Blank's tools for one session with an AI, and gives the secret the
    /// session shows.
    pub(crate) fn open_tools(&self) -> String {
        let secret: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(32)
            .map(char::from)
            .collect();
        self.tool_passes.lock().unwrap().push(secret.clone());
        secret
    }

    /// Takes a session's pass away.
    pub(crate) fn close_tools(&self, secret: &str) {
        self.tool_passes
            .lock()
            .unwrap()
            .retain(|pass| pass != secret);
    }

    /// Whether `shown` is a pass to Blank's tools that a session holds.
    pub(crate) fn opens_tools(&self, shown: &str) -> bool {
        self.tool_passes
            .lock()
            .unwrap()
            .iter()
            .any(|pass| same(shown.as_bytes(), pass.as_bytes()))
    }

    /// Remembers the day the app is told, so that a later one can be noticed.
    pub(crate) fn told_day(&self, day: &str) {
        *self.day.lock().unwrap() = Some(day.to_string());
    }

    /// Whether `day` is another day than the one the app was last told. False while it was
    /// told none: only a day that is shown can be out of date.
    pub(crate) fn is_new_day(&self, day: &str) -> bool {
        self.day
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|told| told != day)
    }

    /// Says something to every connection. With none, nobody hears it.
    pub(crate) fn tell(&self, notice: Notice) {
        let _ = self.notices.send(notice);
    }

    /// What the server says from now on.
    pub(crate) fn notices(&self) -> broadcast::Receiver<Notice> {
        self.notices.subscribe()
    }

    /// Stops the database. Blocks for about a second, and is not for the runtime's threads.
    pub(crate) fn close(&self) {
        let workspace = std::mem::replace(&mut *self.workspace.write().unwrap(), Workspace::Closed);
        if let Workspace::Open(db) = workspace {
            match db.stop() {
                Ok(()) => tracing::info!("the workspace is closed"),
                Err(error) => {
                    tracing::error!(reason = %format!("{error:#}"), "the workspace did not close cleanly")
                }
            }
        }
    }
}

/// How far along a turn is: it waits, it runs, it is over.
fn rank(state: TurnState) -> u8 {
    match state {
        TurnState::Queued => 0,
        TurnState::Running => 1,
        TurnState::Completed | TurnState::Stopped | TurnState::Failed => 2,
    }
}

/// Compares two secrets without stopping at the first byte that differs.
fn same(shown: &[u8], secret: &[u8]) -> bool {
    shown.len() == secret.len()
        && shown
            .iter()
            .zip(secret)
            .fold(0u8, |differs, (a, b)| differs | (a ^ b))
            == 0
}
