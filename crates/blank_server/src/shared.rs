//! What every connection to the server shares.

use std::sync::{
    Mutex, RwLock,
    atomic::{AtomicBool, Ordering},
};

use blank_agent::{LookStop, offers};
use blank_core::{AiSetup, AiStanding, AiState, Turn, TurnState};
use blank_db::Database;
use blank_protocol::{Notice, Status, WorkspacePhase};
use rand::{RngExt, distr::Alphanumeric};
use tokio::sync::{broadcast, mpsc, watch};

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

/// One session's pass to Blank's tools.
struct ToolPass {
    /// What the session shows to be let in.
    secret: String,
    /// The turn the session works on. The tools can be used only while there is one.
    turn: Option<i64>,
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
    /// How the AI stands, as the last look found it. `None` until the first look is over.
    ai: Mutex<Option<AiStanding>>,
    /// Whether a look at how the AI stands is under way.
    looking: AtomicBool,
    /// How many looks have finished, so that an ask that waits for one knows it is over.
    looks: watch::Sender<u64>,
    /// Tells a look at how the AI stands to give up when the server is told to stop.
    look_stop: LookStop,
    notices: broadcast::Sender<Notice>,
    /// Where the worker that runs the turns is told of work.
    nudges: mpsc::UnboundedSender<Nudge>,
    /// The passes to Blank's tools: one for each session with an AI.
    tool_passes: Mutex<Vec<ToolPass>>,
}

impl Shared {
    pub(crate) fn new(
        secret: String,
        agent: String,
        nudges: mpsc::UnboundedSender<Nudge>,
    ) -> Shared {
        let (notices, _) = broadcast::channel(NOTICE_ROOM);
        let (looks, _) = watch::channel(0);
        Shared {
            secret,
            agent,
            workspace: RwLock::new(Workspace::Opening),
            day: Mutex::new(None),
            turns: Mutex::new(Vec::new()),
            ai: Mutex::new(None),
            looking: AtomicBool::new(false),
            looks,
            look_stop: LookStop::new(),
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

    /// Whether the last look found the AI ready. False before a look has said so.
    pub(crate) fn ai_ready(&self) -> bool {
        self.ai
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|standing| standing.state == AiState::Ready)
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
        let offered = offers(&self.agent);
        Status {
            workspace,
            turns: self.turns.lock().unwrap().clone(),
            ai: self.ai.lock().unwrap().clone(),
            setup: AiSetup {
                can_install: offered.install,
                can_sign_in: offered.sign_in,
                ..AiSetup::default()
            },
        }
    }

    /// Looks how the AI stands and keeps what it finds. Blocks, so it is not for a runtime's
    /// own threads. While a look is under way, this starts no second one.
    pub(crate) fn look(&self) {
        if self
            .looking
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let found = probe(self.agent(), &self.look_stop);
        self.finished(found);
    }

    /// Looks again how the AI stands when the app asks. While a look is under way, waits
    /// for that one instead of starting another. Blocks on a thread of its own, not a
    /// runtime's.
    pub(crate) async fn look_again(&self) {
        if self
            .looking
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            let mut finished = self.looks.subscribe();
            while self.looking.load(Ordering::Acquire) {
                if finished.changed().await.is_err() {
                    break;
                }
            }
            return;
        }
        let agent = self.agent().to_string();
        let stop = self.look_stop.clone();
        let looked = {
            let agent = agent.clone();
            tokio::task::spawn_blocking(move || probe(&agent, &stop)).await
        };
        let found = match looked {
            Ok(found) => found,
            Err(_) if self.look_stop.stopped() => None,
            Err(_) => Some(AiStanding {
                adapter: agent.clone(),
                name: agent,
                state: AiState::Unknown,
                version: None,
                sign_in: None,
                setup_page: None,
            }),
        };
        self.finished(found);
    }

    /// Keeps what a look found, when it found something, and lets anyone waiting for it
    /// know it is over.
    fn finished(&self, found: Option<AiStanding>) {
        if let Some(found) = found {
            self.found(found);
        }
        self.looking.store(false, Ordering::Release);
        self.looks.send_modify(|count| *count += 1);
    }

    /// Tells a look at how the AI stands to give up, so that it ends the program it
    /// started and changes nothing.
    pub(crate) fn stop_looking(&self) {
        self.look_stop.stop();
    }

    /// Keeps how the AI stands, logs one line about it and tells the app when it changed.
    pub(crate) fn found(&self, standing: AiStanding) {
        tracing::info!(
            agent = %standing.adapter,
            state = standing.state.code(),
            "how the AI stands"
        );
        let mut ai = self.ai.lock().unwrap();
        let changed = ai.as_ref() != Some(&standing);
        *ai = Some(standing);
        drop(ai);
        if changed {
            self.tell_status();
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
    /// session shows. The pass stands for no turn yet.
    pub(crate) fn open_tools(&self) -> String {
        let secret: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(32)
            .map(char::from)
            .collect();
        self.tool_passes.lock().unwrap().push(ToolPass {
            secret: secret.clone(),
            turn: None,
        });
        secret
    }

    /// Takes a session's pass away.
    pub(crate) fn close_tools(&self, secret: &str) {
        self.tool_passes
            .lock()
            .unwrap()
            .retain(|pass| pass.secret != secret);
    }

    /// Says which turn the session with this pass works on now, or with `None` that it
    /// works on none.
    pub(crate) fn tools_turn(&self, secret: &str, turn: Option<i64>) {
        let mut passes = self.tool_passes.lock().unwrap();
        if let Some(pass) = passes.iter_mut().find(|pass| pass.secret == secret) {
            pass.turn = turn;
        }
    }

    /// Whether `shown` is a pass to Blank's tools that a session holds.
    pub(crate) fn opens_tools(&self, shown: &str) -> bool {
        self.tool_passes
            .lock()
            .unwrap()
            .iter()
            .any(|pass| same(shown.as_bytes(), pass.secret.as_bytes()))
    }

    /// The turn that the session showing this pass works on. `None` when it works on none,
    /// and when nobody holds such a pass.
    pub(crate) fn turn_of_tools(&self, shown: &str) -> Option<i64> {
        self.tool_passes
            .lock()
            .unwrap()
            .iter()
            .find(|pass| same(shown.as_bytes(), pass.secret.as_bytes()))
            .and_then(|pass| pass.turn)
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

/// Asks the adapter named `agent` how its AI stands. A name this copy of Blank cannot run
/// stands as unknown, with the adapter's name as the AI's name. Gives `None` when `stop`
/// tells the look to give up.
pub(crate) fn probe(agent: &str, stop: &LookStop) -> Option<AiStanding> {
    let found = blank_agent::standing_until(agent, None, stop);
    if stop.stopped() {
        return None;
    }
    Some(found.unwrap_or_else(|| AiStanding {
        adapter: agent.to_string(),
        name: agent.to_string(),
        state: AiState::Unknown,
        version: None,
        sign_in: None,
        setup_page: None,
    }))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_opens_the_tools_for_its_own_session_and_turn() {
        let (nudges, _nudged) = mpsc::unbounded_channel();
        let shared = Shared::new(
            "the-apps-own-secret".to_string(),
            "scripted".to_string(),
            nudges,
        );
        let first = shared.open_tools();
        let second = shared.open_tools();
        assert!(first != second && first.len() == 32);
        // The app's secret is no pass, and a pass does not let in as the app.
        assert!(!shared.opens_tools("the-apps-own-secret") && !shared.lets_in(&first));
        assert!(shared.opens_tools(&first) && shared.opens_tools(&second));

        // A pass stands for the turn its session works on, and for none between turns.
        assert_eq!(shared.turn_of_tools(&first), None);
        shared.tools_turn(&first, Some(7));
        assert_eq!(shared.turn_of_tools(&first), Some(7));
        assert_eq!(shared.turn_of_tools(&second), None);
        shared.tools_turn(&first, None);
        assert_eq!(shared.turn_of_tools(&first), None);

        // A pass that was taken away opens nothing.
        shared.tools_turn(&first, Some(8));
        shared.close_tools(&first);
        assert!(!shared.opens_tools(&first) && shared.opens_tools(&second));
        assert_eq!(shared.turn_of_tools(&first), None);
    }
}
