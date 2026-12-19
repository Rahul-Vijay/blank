//! A stand-in for an AI. It reaches no real AI and takes almost no time, and Blank's own
//! checks run on it. The request itself says what it does:
//!
//! - `stand-in: wait` works until it is interrupted;
//! - `stand-in: fail` fails;
//! - `stand-in: gone` goes away without a word, as an AI that broke down does;
//! - anything else is read, written about and completed.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use blank_core::TurnFailure;
use tokio::sync::mpsc;

use crate::session::{Command, Ending, Event, How, Session, Start, Wires};

/// What the stand-in spends on each step of a request.
const STEP: Duration = Duration::from_millis(40);

/// How many conversations the stand-in has named so far.
static NAMED: AtomicU64 = AtomicU64::new(0);

/// How a pause ended.
enum Paused {
    /// The time passed.
    Done,
    /// The request was interrupted first.
    Interrupted,
    /// Whoever held the session let go of it.
    Gone,
}

/// Opens a session with the stand-in.
pub(crate) fn open(start: Start) -> Session {
    let (session, wires) = Session::pair();
    tokio::spawn(run(start, wires));
    session
}

/// Takes one request after another until the session is let go of.
async fn run(start: Start, wires: Wires) {
    let Wires {
        mut commands,
        events,
    } = wires;
    // A conversation that is picked up again keeps its name, and a new one gets the next.
    let picked_up = start.session.is_some();
    let name = start
        .session
        .unwrap_or_else(|| format!("stand-in-{}", NAMED.fetch_add(1, Ordering::Relaxed) + 1));
    let closing = if picked_up { ", picked up again" } else { "" };
    let mut turn = 0u32;
    while let Some(command) = commands.recv().await {
        let Command::Turn(input) = command else {
            // Nothing is under way, so there is nothing to interrupt.
            continue;
        };
        turn += 1;
        if turn == 1 && !picked_up {
            events.send(Event::Named(name.clone())).ok();
        }
        let done = format!(
            "The stand-in heard {} characters. Things in view: {}. Turn {turn} of {name}{closing}.",
            input.said.chars().count(),
            things(&input.context),
        );
        let Some(ending) = work(&input.said, done, &mut commands, &events).await else {
            return;
        };
        if events.send(Event::Ended(ending)).is_err() {
            return;
        }
    }
}

/// Works on one request as its words say. `done` is what it says when it completes. `None`
/// when the session ends without a word.
async fn work(
    said: &str,
    done: String,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<Event>,
) -> Option<Ending> {
    if said.contains("stand-in: gone") {
        return None;
    }
    if said.contains("stand-in: fail") {
        return Some(Ending {
            how: How::Failed(TurnFailure::Agent),
            words: Some("The stand-in was told to fail.".to_string()),
            reusable: true,
        });
    }
    if said.contains("stand-in: wait") {
        events.send(Event::Activity("think".to_string())).ok();
        loop {
            match commands.recv().await {
                Some(Command::Interrupt) => return Some(stopped()),
                // One request at a time: another that arrives early is passed over.
                Some(Command::Turn(_)) => {}
                None => return None,
            }
        }
    }
    for activity in ["read", "write"] {
        events.send(Event::Activity(activity.to_string())).ok();
        match pause(commands).await {
            Paused::Done => {}
            Paused::Interrupted => return Some(stopped()),
            Paused::Gone => return None,
        }
    }
    Some(Ending {
        how: How::Completed,
        words: Some(done),
        reusable: true,
    })
}

/// Takes one step's time, unless the request is interrupted first.
async fn pause(commands: &mut mpsc::UnboundedReceiver<Command>) -> Paused {
    let step = tokio::time::sleep(STEP);
    tokio::pin!(step);
    loop {
        tokio::select! {
            _ = &mut step => return Paused::Done,
            command = commands.recv() => match command {
                Some(Command::Interrupt) => return Paused::Interrupted,
                // One request at a time: another that arrives early is passed over.
                Some(Command::Turn(_)) => {}
                None => return Paused::Gone,
            },
        }
    }
}

/// The ending of a request that was interrupted. The stand-in can take another.
fn stopped() -> Ending {
    Ending {
        how: How::Stopped,
        words: None,
        reusable: true,
    }
}

/// How many things the request says the person was looking at.
fn things(context: &str) -> usize {
    serde_json::from_str::<Vec<serde_json::Value>>(context).map_or(0, |things| things.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::TurnInput;

    fn ask(said: &str) -> TurnInput {
        TurnInput {
            said: said.to_string(),
            context: r#"[{"kind": "today"}, {"kind": "list", "list": "jobs"}]"#.to_string(),
        }
    }

    /// Everything a session tells up to the end of the request under way.
    async fn told(session: &mut Session) -> Vec<Event> {
        let mut events = Vec::new();
        while let Some(event) = session.next().await {
            let over = matches!(event, Event::Ended(_));
            events.push(event);
            if over {
                break;
            }
        }
        events
    }

    fn completed(words: &str) -> Event {
        Event::Ended(Ending {
            how: How::Completed,
            words: Some(words.to_string()),
            reusable: true,
        })
    }

    #[tokio::test]
    async fn the_stand_in_follows_its_script() {
        let mut first = open(Start::default());
        assert!(first.turn(ask("Add a due date")));
        assert_eq!(
            told(&mut first).await,
            vec![
                Event::Named("stand-in-1".to_string()),
                Event::Activity("read".to_string()),
                Event::Activity("write".to_string()),
                completed(
                    "The stand-in heard 14 characters. Things in view: 2. Turn 1 of stand-in-1."
                ),
            ]
        );

        // A request that waits is over once it is interrupted.
        assert!(first.turn(ask("stand-in: wait")));
        assert_eq!(
            first.next().await,
            Some(Event::Activity("think".to_string()))
        );
        assert!(first.interrupt());
        assert_eq!(told(&mut first).await, vec![Event::Ended(stopped())]);

        assert!(first.turn(ask("stand-in: fail")));
        assert_eq!(
            told(&mut first).await,
            vec![Event::Ended(Ending {
                how: How::Failed(TurnFailure::Agent),
                words: Some("The stand-in was told to fail.".to_string()),
                reusable: true,
            })]
        );

        // An AI that goes away tells nothing more and takes no further request.
        assert!(first.turn(ask("stand-in: gone")));
        assert!(told(&mut first).await.is_empty());
        assert!(!first.is_open());

        // A conversation that is picked up again keeps its name, and is not named anew.
        let mut again = open(Start {
            session: Some("stand-in-1".to_string()),
            tools: None,
        });
        assert!(again.turn(ask("Hello")));
        assert_eq!(
            told(&mut again).await,
            vec![
                Event::Activity("read".to_string()),
                Event::Activity("write".to_string()),
                completed(
                    "The stand-in heard 5 characters. Things in view: 2. Turn 1 of stand-in-1, picked up again."
                ),
            ]
        );
    }
}
