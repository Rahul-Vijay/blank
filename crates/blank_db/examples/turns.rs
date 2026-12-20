//! Checks that turns are kept: stored once per request, taken in order and ended once.

use blank_core::{Turn, TurnFailure, TurnState};
use blank_db::{Database, DbConfig, MigrationProposal, NewTurn, Outcome, ReadOutcome, TurnEnd};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const FIRST: &str = "Add a column for the due date";

#[derive(Default)]
struct Checks {
    failed: bool,
}

impl Checks {
    fn record(&mut self, name: &str, ok: bool) {
        if ok {
            println!("PASS {name}");
        } else {
            println!("FAIL {name}");
            self.failed = true;
        }
    }

    fn result(&mut self, name: &str, result: anyhow::Result<bool>) {
        match result {
            Ok(ok) => self.record(name, ok),
            Err(error) => {
                println!("  error: {error:#}");
                self.record(name, false);
            }
        }
    }
}

fn main() {
    let normal = match DbConfig::for_app("dev.blank.app") {
        Ok(config) => config,
        Err(error) => {
            println!("FAIL read the app data directory: {error:#}");
            std::process::exit(1);
        }
    };
    let state_dir = throwaway_state_dir();
    let mut checks = Checks::default();

    if let Err(error) = run(normal.install_dir, state_dir.clone(), &mut checks) {
        println!("FAIL turns: {error:#}");
        checks.failed = true;
    }

    if state_dir.exists() {
        match std::fs::remove_dir_all(&state_dir) {
            Ok(()) => checks.record("remove throwaway state directory", true),
            Err(error) => {
                println!("  error: {error:#}");
                checks.record("remove throwaway state directory", false);
            }
        }
    }

    if checks.failed {
        std::process::exit(1);
    }
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_db_turns_{}_{}", std::process::id(), nanos))
}

/// A request as the app would send it.
fn ask(request: &str, thread: Option<i64>, said: &str) -> NewTurn {
    NewTurn {
        request: request.to_string(),
        thread,
        agent: "scripted".to_string(),
        said: said.to_string(),
        context: r#"[{"kind": "today"}]"#.to_string(),
    }
}

/// An ending with nothing but its state.
fn end(state: TurnState) -> TurnEnd {
    TurnEnd {
        state,
        summary: None,
        failure: None,
        error: None,
    }
}

/// How many rows a table of Blank's own holds.
async fn count(db: &Database, table: &'static str) -> anyhow::Result<i64> {
    let sql = match table {
        "threads" => "SELECT count(*) FROM blank_core.threads",
        _ => "SELECT count(*) FROM blank_core.turns",
    };
    Ok(sqlx::query_scalar(sql).fetch_one(db.core()).await?)
}

fn run(install_dir: PathBuf, state_dir: PathBuf, checks: &mut Checks) -> anyhow::Result<()> {
    let db = Database::start(DbConfig {
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: None,
    })?;

    let first: Turn = db.block_on(db.add_turn(ask("request-0001", None, FIRST)))?;
    checks.record(
        "a request is stored as a turn that waits",
        first.state == TurnState::Queued && first.activity.is_none() && first.failure.is_none(),
    );

    let again = db.block_on(async {
        let again = db
            .add_turn(ask("request-0001", None, "Something else entirely"))
            .await?;
        let said: String = sqlx::query_scalar("SELECT said FROM blank_core.turns WHERE id = $1")
            .bind(again.id)
            .fetch_one(db.core())
            .await?;
        Ok::<_, anyhow::Error>(
            again == first
                && said == FIRST
                && count(&db, "threads").await? == 1
                && count(&db, "turns").await? == 1,
        )
    });
    checks.result(
        "the same request again gives the same turn and adds nothing",
        again,
    );

    let second = db.block_on(db.add_turn(ask(
        "request-0002",
        Some(first.thread),
        "And one for the owner",
    )))?;
    checks.record(
        "a later request goes on in the same thread",
        second.thread == first.thread && second.id > first.id,
    );

    let refused = db.block_on(async {
        let no_thread = db
            .add_turn(ask("request-0003", Some(first.thread + 1000), "Hello"))
            .await
            .is_err();
        let bad_id = db.add_turn(ask("no", None, "Hello")).await.is_err();
        let no_words = db.add_turn(ask("request-0004", None, "")).await.is_err();
        Ok::<_, anyhow::Error>(
            no_thread
                && bad_id
                && no_words
                && count(&db, "threads").await? == 1
                && count(&db, "turns").await? == 2,
        )
    });
    checks.result(
        "a request that cannot be stored is refused and leaves nothing behind",
        refused,
    );

    let work = db.block_on(db.claim_turn())?;
    checks.record(
        "the turn that waited longest is taken first",
        work.is_some_and(|work| {
            work.turn.id == first.id
                && work.turn.state == TurnState::Running
                && work.agent == "scripted"
                && work.session.is_none()
                && work.said == FIRST
                && work.context.contains("today")
        }),
    );

    let doing = db.block_on(async {
        let running = db
            .set_turn_activity(first.id, Some("read".to_string()))
            .await?;
        let waiting = db
            .set_turn_activity(second.id, Some("read".to_string()))
            .await?;
        Ok::<_, anyhow::Error>(
            running.is_some_and(|turn| turn.activity.as_deref() == Some("read"))
                && waiting.is_none(),
        )
    });
    checks.result(
        "a running turn says what it is doing, and a waiting one does not",
        doing,
    );

    let ended = db.block_on(async {
        let done = db
            .end_turn(
                first.id,
                TurnEnd {
                    summary: Some("Added the column.".to_string()),
                    ..end(TurnState::Completed)
                },
            )
            .await?;
        let twice = db.end_turn(first.id, end(TurnState::Stopped)).await?;
        let waiting = db.end_turn(second.id, end(TurnState::Stopped)).await?;
        let not_an_end = db
            .end_turn(second.id, end(TurnState::Running))
            .await
            .is_err();
        Ok::<_, anyhow::Error>(
            done.is_some_and(|turn| {
                turn.state == TurnState::Completed
                    && turn.activity.is_none()
                    && turn.summary.as_deref() == Some("Added the column.")
            }) && twice.is_none()
                && waiting.is_none()
                && not_an_end,
        )
    });
    checks.result(
        "a running turn ends once, and what it was doing is cleared",
        ended,
    );

    let named = db.block_on(async {
        db.name_thread(first.thread, "session-1".to_string())
            .await?;
        let work = db.claim_turn().await?;
        let none = db.claim_turn().await?;
        Ok::<_, anyhow::Error>(
            work.is_some_and(|work| {
                work.turn.id == second.id && work.session.as_deref() == Some("session-1")
            }) && none.is_none(),
        )
    });
    checks.result(
        "the next turn of a thread is told the AI's name for it",
        named,
    );

    let failed = db.block_on(db.end_turn(
        second.id,
        TurnEnd {
            failure: Some(TurnFailure::NotSignedIn),
            error: Some("Not logged in".to_string()),
            ..end(TurnState::Failed)
        },
    ))?;
    checks.record(
        "a turn that fails says why",
        failed.is_some_and(|turn| {
            turn.state == TurnState::Failed
                && turn.failure == Some(TurnFailure::NotSignedIn)
                && turn.error.as_deref() == Some("Not logged in")
        }),
    );

    let dropped = db.block_on(async {
        let third = db
            .add_turn(ask("request-0005", None, "Never mind this one"))
            .await?;
        let dropped = db.drop_turn(third.id).await?;
        let twice = db.drop_turn(third.id).await?;
        let over = db.drop_turn(first.id).await?;
        let none = db.claim_turn().await?;
        Ok::<_, anyhow::Error>(
            dropped.is_some_and(|turn| turn.state == TurnState::Stopped && turn.failure.is_none())
                && twice.is_none()
                && over.is_none()
                && none.is_none(),
        )
    });
    checks.result(
        "a turn that still waits can be taken out of the queue",
        dropped,
    );

    let left = db.block_on(async {
        let running = db
            .add_turn(ask("request-0006", None, "This one was running"))
            .await?;
        let waiting = db
            .add_turn(ask("request-0007", None, "This one was waiting"))
            .await?;
        db.claim_turn().await?;
        let ended = db.end_unfinished_turns().await?;
        let none = db.claim_turn().await?;
        let turns = db.turns(10).await?;
        let stopped = |id: i64| {
            turns.iter().any(|turn| {
                turn.id == id
                    && turn.state == TurnState::Stopped
                    && turn.failure == Some(TurnFailure::Restarted)
            })
        };
        Ok::<_, anyhow::Error>(
            ended == 2 && none.is_none() && stopped(running.id) && stopped(waiting.id),
        )
    });
    checks.result(
        "what a server that stopped left unfinished is ended and never run",
        left,
    );

    let listed = db.block_on(async {
        let waits = db
            .add_turn(ask("request-0008", None, "The newest one"))
            .await?;
        let turns = db.turns(2).await?;
        let ids: Vec<i64> = turns.iter().map(|turn| turn.id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        Ok::<_, anyhow::Error>(
            turns.len() == 3
                && ids == sorted
                && turns.last().is_some_and(|turn| turn.id == waits.id)
                && turns.iter().filter(|turn| turn.state.is_over()).count() == 2,
        )
    });
    checks.result(
        "the turns that are not over are listed with the last that are",
        listed,
    );

    let mut admin_turns = Vec::new();
    let made_kim = db.block_on(async {
        admin_turns = db
            .turns(100)
            .await?
            .into_iter()
            .map(|turn| turn.id)
            .collect();
        let migration = match db
            .propose_migration("admin", "Add kim", "CREATE ROLE kim LOGIN", "DROP ROLE kim")
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(_) => return Ok(false),
        };
        let proposal = db
            .add_rule(
                "admin",
                migration.id,
                r#"{"name":"Add kim","plan":"Make a person called kim."}"#,
            )
            .await?;
        let outcome = db.approve_proposal(proposal.id, "admin").await?;
        Ok::<_, anyhow::Error>(outcome == Outcome::Done)
    });
    checks.result(
        "a structure change approved as admin makes a person kim",
        made_kim,
    );

    match db.stop() {
        Ok(()) => checks.record("database stops", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops", false);
        }
    }
    drop(db);

    let db = Database::start(DbConfig {
        install_dir: install_dir.clone(),
        state_dir: state_dir.clone(),
        person: Some("kim".to_string()),
    })?;
    let kim_own = db.block_on(async {
        let turns = db.turns(100).await?;
        let other_thread = db
            .add_turn(ask(
                "kim-0001-admin-thread",
                Some(first.thread),
                "Going on in someone else's thread",
            ))
            .await
            .is_err();
        let started = db
            .add_turn(ask("kim-0002-own", None, "Her own question"))
            .await?;
        let hers = db.turns(100).await?;
        Ok::<_, anyhow::Error>(
            turns.is_empty()
                && other_thread
                && started.thread != first.thread
                && hers.len() == 1
                && hers[0].id == started.id,
        )
    });
    checks.result(
        "as kim her turns are empty, she cannot go on in admin's thread and can start her own",
        kim_own,
    );
    checks.result(
        "as kim reading every conversation is refused",
        db.block_on(async {
            Ok::<_, anyhow::Error>(matches!(
                db.read_rows("SELECT person, said FROM blank.conversations()", 100, None)
                    .await?,
                ReadOutcome::Refused(_)
            ))
        }),
    );
    match db.stop() {
        Ok(()) => checks.record("database stops as kim", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops as kim", false);
        }
    }
    drop(db);

    let db = Database::start(DbConfig {
        install_dir,
        state_dir,
        person: None,
    })?;
    let only_admin = db.block_on(async {
        let ids: Vec<i64> = db
            .turns(100)
            .await?
            .into_iter()
            .map(|turn| turn.id)
            .collect();
        Ok::<_, anyhow::Error>(ids == admin_turns)
    });
    checks.result("as admin only admin's turns are listed", only_admin);
    checks.result(
        "as admin reading every conversation gives admin's turns and kim's",
        db.block_on(async {
            let rows = match db
                .read_rows("SELECT person, said FROM blank.conversations()", 100, None)
                .await?
            {
                ReadOutcome::Rows(rows) => rows.rows,
                ReadOutcome::Refused(_) => Vec::new(),
            };
            let admin = rows
                .iter()
                .any(|row| row.contains(r#""person":"admin""#) && row.contains(FIRST));
            let kim = rows
                .iter()
                .any(|row| row.contains(r#""person":"kim""#) && row.contains("Her own question"));
            Ok::<_, anyhow::Error>(admin && kim)
        }),
    );

    match db.stop() {
        Ok(()) => checks.record("database stops after returning to admin", true),
        Err(error) => {
            println!("  error: {error:#}");
            checks.record("database stops after returning to admin", false);
        }
    }
    drop(db);
    Ok(())
}
