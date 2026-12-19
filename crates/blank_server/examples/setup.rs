//! Starts the Blank server on throwaway workspaces with stand-ins for an AI that is not set
//! up yet, asks it to set the AI up and checks what the app is told.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use blank_client::{Connection, LocalServer, Notices, Setup};
use blank_core::{AiState, FailedSetup, SetupFailure, SetupStep, Turn, TurnState};
use blank_protocol::{Ask, Nothing, Notice, Status, WorkspacePhase, call};
use tokio::runtime::Runtime;

/// How long the workspace may take to open. The first run on a computer downloads Postgres.
const OPEN_WAIT: Duration = Duration::from_secs(180);

/// How long a look at how the AI stands may take.
const LOOK_WAIT: Duration = Duration::from_secs(5);

/// How long a set-up may take to get where a check waits for it.
const SETUP_WAIT: Duration = Duration::from_secs(10);

/// How long a turn may take to get where a check waits for it.
const TURN_WAIT: Duration = Duration::from_secs(20);

/// How long a call that changes nothing is waited on to say so.
const QUIET_WAIT: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Checks {
    failed: bool,
    leftover: bool,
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

    /// Records that a server stopped cleanly and its database stopped with it.
    fn stopped(&mut self, what: &str, stopped: bool, state_dir: &Path) {
        let database_stopped = !state_dir.join("data").join("postmaster.pid").exists();
        self.record(
            &format!("the {what} server stops when the app leaves"),
            stopped,
        );
        self.record(
            &format!("the {what} database stopped with it"),
            database_stopped,
        );
        if !stopped || !database_stopped {
            self.leftover = true;
        }
    }
}

fn main() -> ExitCode {
    // The check starts this same program again as the server.
    if let Some(ended) = blank_server::run_if_asked() {
        return ended;
    }

    let root = throwaway_state_dir();
    let mut checks = Checks::default();
    if let Err(error) = run(&root, &mut checks) {
        println!("FAIL setup: {error:#}");
        checks.failed = true;
    }
    checks.record(
        "nothing the example started is still running",
        !checks.leftover,
    );
    if root.exists() {
        match std::fs::remove_dir_all(&root) {
            Ok(()) => checks.record("remove throwaway state directory", true),
            Err(error) => {
                println!("  error: {error:#}");
                checks.record("remove throwaway state directory", false);
            }
        }
    }
    if checks.failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run(root: &Path, checks: &mut Checks) -> anyhow::Result<()> {
    let program = std::env::current_exe().context("find this program")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .context("start a runtime to wait on")?;
    fresh(&program, root, &runtime, checks)?;
    install_fails(&program, root, &runtime, checks)?;
    sign_in_fails(&program, root, &runtime, checks)?;
    install_waits(&program, root, &runtime, checks)?;
    sign_in_waits(&program, root, &runtime, checks)?;
    scripted(&program, root, &runtime, checks)?;
    Ok(())
}

/// One server with the fresh stand-in that installs and signs in.
fn fresh(
    program: &Path,
    root: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let state_dir = root.join("fresh");
    let mut server = LocalServer::start(program, setup(&state_dir, blank_agent::SCRIPTED_FRESH))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(fresh_checks(&link, &mut notices, checks));
    drop(link);
    let stopped = server.stop();
    checks.stopped("fresh", stopped, &state_dir);
    checked
}

async fn fresh_checks(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let status = open_and_wait(link, notices).await?;
    checks.record(
        "after the first look the AI stands as not installed and Blank can install it and start its sign-in",
        status
            .ai
            .as_ref()
            .is_some_and(|standing| standing.state == AiState::NotInstalled)
            && status.setup.can_install
            && status.setup.can_sign_in
            && status.setup.step.is_none()
            && status.setup.failed.is_none(),
    );

    drain(notices);
    let started = link.call::<call::SetUp>(Nothing {}).await?;
    checks.record(
        "set_up is answered at once with installing under way",
        started.setup.step == Some(SetupStep::Installing)
            && started.setup.failed.is_none()
            && started
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::NotInstalled),
    );
    let seen = follow_setup(notices, |status| {
        status.setup.step.is_none()
            && status.setup.failed.is_none()
            && status
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::Ready)
    })
    .await?;
    let steps = setup_steps(&seen);
    let last = seen.last().context("the end of the set-up was not told")?;
    checks.record(
        "the status notices say installing, then signing in, then nothing under way with the AI ready and nothing failed",
        steps == [Some(SetupStep::Installing), Some(SetupStep::SigningIn), None]
            && seen.iter().all(|status| status.setup.failed.is_none())
            && last.setup.step.is_none()
            && last.setup.failed.is_none()
            && last
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::Ready),
    );

    drain(notices);
    let again = link.call::<call::SetUp>(Nothing {}).await?;
    let quiet = no_setup_notice(notices).await;
    checks.record(
        "set_up for the AI that is ready starts nothing",
        again.setup.step.is_none()
            && again.setup.failed.is_none()
            && again
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::Ready)
            && quiet,
    );

    drain(notices);
    let asked = link
        .call::<call::Say>(Ask {
            request: "setup-0001-work".to_string(),
            text: "Say hello".to_string(),
            context: Vec::new(),
            thread: None,
        })
        .await;
    let completed = match asked {
        Ok(asked) => wait_turn_over(link, notices, asked.turn)
            .await
            .is_ok_and(|turn| turn.state == TurnState::Completed),
        Err(_) => false,
    };
    checks.record(
        "after it is set up the fresh stand-in takes a request and ends it completed",
        completed,
    );

    drain(notices);
    let before = link.call::<call::Status>(Nothing {}).await?;
    let unchanged = link.call::<call::StopSetUp>(Nothing {}).await?;
    let quiet = no_setup_notice(notices).await;
    checks.record(
        "stop_set_up with nothing under way answers and changes nothing",
        unchanged == before && quiet,
    );
    Ok(())
}

/// One server with the stand-in whose installer fails.
fn install_fails(
    program: &Path,
    root: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let state_dir = root.join("install-fails");
    let mut server =
        LocalServer::start(program, setup(&state_dir, "scripted_fresh:install-fails"))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(install_fails_checks(&link, &mut notices, checks));
    drop(link);
    let stopped = server.stop();
    checks.stopped("install-fails", stopped, &state_dir);
    checked
}

async fn install_fails_checks(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    open_and_wait(link, notices).await?;
    let failed = FailedSetup {
        step: SetupStep::Installing,
        why: SetupFailure::Failed,
    };

    drain(notices);
    let started = link.call::<call::SetUp>(Nothing {}).await?;
    checks.record(
        "set_up with the install-fails stand-in is answered with installing under way",
        started.setup.step == Some(SetupStep::Installing) && started.setup.failed.is_none(),
    );
    let seen = follow_setup(notices, |status| {
        status.setup.step.is_none() && status.setup.failed == Some(failed)
    })
    .await?;
    let last = seen.last().context("the end of the set-up was not told")?;
    checks.record(
        "the set-up ends with installing failed and the AI still stands as not installed",
        last.setup.step.is_none()
            && last.setup.failed == Some(failed)
            && last
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::NotInstalled),
    );

    drain(notices);
    let again = link.call::<call::SetUp>(Nothing {}).await?;
    let answered = again.setup.step == Some(SetupStep::Installing) && again.setup.failed.is_none();
    let seen = follow_setup(notices, |status| {
        status.setup.step.is_none() && status.setup.failed == Some(failed)
    })
    .await?;
    let last = seen
        .last()
        .context("the end of the second set-up was not told")?;
    checks.record(
        "a second set_up is answered with installing under way and nothing failed, and ends the same way again",
        answered
            && last.setup.step.is_none()
            && last.setup.failed == Some(failed)
            && last
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::NotInstalled),
    );
    Ok(())
}

/// One server with the stand-in whose installer works and whose sign-in fails.
fn sign_in_fails(
    program: &Path,
    root: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let state_dir = root.join("sign-in-fails");
    let mut server =
        LocalServer::start(program, setup(&state_dir, "scripted_fresh:sign-in-fails"))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(sign_in_fails_checks(&link, &mut notices, checks));
    drop(link);
    let stopped = server.stop();
    checks.stopped("sign-in-fails", stopped, &state_dir);
    checked
}

async fn sign_in_fails_checks(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    open_and_wait(link, notices).await?;
    let failed = FailedSetup {
        step: SetupStep::SigningIn,
        why: SetupFailure::Failed,
    };

    drain(notices);
    let started = link.call::<call::SetUp>(Nothing {}).await?;
    checks.record(
        "set_up with the sign-in-fails stand-in is answered with installing under way",
        started.setup.step == Some(SetupStep::Installing) && started.setup.failed.is_none(),
    );
    let seen = follow_setup(notices, |status| {
        status.setup.step.is_none() && status.setup.failed == Some(failed)
    })
    .await?;
    let steps = setup_steps(&seen);
    let last = seen.last().context("the end of the set-up was not told")?;
    checks.record(
        "the set-up goes from installing to signing in and ends with signing in failed, and the AI stands as not signed in",
        steps == [Some(SetupStep::Installing), Some(SetupStep::SigningIn), None]
            && last.setup.step.is_none()
            && last.setup.failed == Some(failed)
            && last
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::NotSignedIn),
    );

    drain(notices);
    let again = link.call::<call::SetUp>(Nothing {}).await?;
    checks.record(
        "a second set_up on the same server is answered with signing in under way, not installing",
        again.setup.step == Some(SetupStep::SigningIn) && again.setup.failed.is_none(),
    );
    let seen = follow_setup(notices, |status| {
        status.setup.step.is_none() && status.setup.failed == Some(failed)
    })
    .await?;
    let steps = setup_steps(&seen);
    let last = seen
        .last()
        .context("the end of the second set-up was not told")?;
    checks.record(
        "the second set-up does not install again and ends with signing in failed",
        !steps.contains(&Some(SetupStep::Installing))
            && last.setup.step.is_none()
            && last.setup.failed == Some(failed)
            && last
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::NotSignedIn),
    );
    Ok(())
}

/// One server with the stand-in whose installer waits until it is told to give up.
fn install_waits(
    program: &Path,
    root: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let state_dir = root.join("install-waits");
    let mut server =
        LocalServer::start(program, setup(&state_dir, "scripted_fresh:install-waits"))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(install_waits_checks(&link, &mut notices, checks));
    drop(link);
    let stopped = server.stop();
    checks.stopped("install-waits", stopped, &state_dir);
    checked
}

async fn install_waits_checks(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    open_and_wait(link, notices).await?;
    drain(notices);
    let started = link.call::<call::SetUp>(Nothing {}).await?;
    checks.record(
        "set_up with the install-waits stand-in is answered with installing under way",
        started.setup.step == Some(SetupStep::Installing) && started.setup.failed.is_none(),
    );
    let again = link.call::<call::SetUp>(Nothing {}).await?;
    let still = link.call::<call::Status>(Nothing {}).await?;
    checks.record(
        "while installing waits a second set_up starts nothing and the step stays",
        again.setup.step == Some(SetupStep::Installing)
            && again.setup.failed.is_none()
            && still.setup.step == Some(SetupStep::Installing)
            && still.setup.failed.is_none(),
    );
    drain(notices);
    let began = Instant::now();
    let stopped = tokio::time::timeout(
        Duration::from_secs(5),
        link.call::<call::StopSetUp>(Nothing {}),
    )
    .await
    .context("stop_set_up did not answer in time")??;
    let took = began.elapsed();
    let quiet = no_setup_notice(notices).await;
    checks.record(
        "stop_set_up answers within two seconds with nothing under way and nothing failed",
        took < Duration::from_secs(2)
            && stopped.setup.step.is_none()
            && stopped.setup.failed.is_none()
            && quiet,
    );
    checks.record(
        "after stop_set_up the install-waits AI still stands as not installed",
        stopped
            .ai
            .as_ref()
            .is_some_and(|standing| standing.state == AiState::NotInstalled),
    );
    Ok(())
}

/// One server with the stand-in whose sign-in waits until the server stops.
fn sign_in_waits(
    program: &Path,
    root: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let state_dir = root.join("sign-in-waits");
    let mut server =
        LocalServer::start(program, setup(&state_dir, "scripted_fresh:sign-in-waits"))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(sign_in_waits_checks(&link, &mut notices, checks));
    drop(link);
    let began = Instant::now();
    let stopped = server.stop();
    let took = began.elapsed();
    checks.record(
        "the server ends within ten seconds while signing in waits",
        stopped && took < Duration::from_secs(10),
    );
    checks.stopped("sign-in-waits", stopped, &state_dir);
    checked
}

async fn sign_in_waits_checks(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    open_and_wait(link, notices).await?;
    drain(notices);
    let started = link.call::<call::SetUp>(Nothing {}).await?;
    checks.record(
        "set_up with the sign-in-waits stand-in is answered with installing under way",
        started.setup.step == Some(SetupStep::Installing) && started.setup.failed.is_none(),
    );
    follow_setup(notices, |status| {
        status.setup.step == Some(SetupStep::SigningIn)
    })
    .await?;
    let looked = tokio::time::timeout(Duration::from_secs(5), link.call::<call::Look>(Nothing {}))
        .await
        .context("look did not answer while signing in waits")??;
    let afterwards = link.call::<call::Status>(Nothing {}).await?;
    checks.record(
        "while signing in waits the look call answers and signing in is still under way",
        looked.setup.step == Some(SetupStep::SigningIn)
            && afterwards.setup.step == Some(SetupStep::SigningIn)
            && afterwards.setup.failed.is_none(),
    );
    Ok(())
}

/// One server with the stand-in that is already ready and offers no set-up.
fn scripted(
    program: &Path,
    root: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let state_dir = root.join("scripted");
    let mut server = LocalServer::start(program, setup(&state_dir, blank_agent::SCRIPTED))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(scripted_checks(&link, &mut notices, checks));
    drop(link);
    let stopped = server.stop();
    checks.stopped("scripted", stopped, &state_dir);
    checked
}

async fn scripted_checks(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let status = open_and_wait(link, notices).await?;
    checks.record(
        "with the scripted AI Blank can neither install it nor start its sign-in",
        !status.setup.can_install
            && !status.setup.can_sign_in
            && status
                .ai
                .as_ref()
                .is_some_and(|standing| standing.state == AiState::Ready),
    );

    drain(notices);
    let started = link.call::<call::SetUp>(Nothing {}).await?;
    let quiet = no_setup_notice(notices).await;
    checks.record(
        "set_up with the scripted AI starts nothing",
        started.setup.step.is_none() && started.setup.failed.is_none() && quiet,
    );
    Ok(())
}

/// Asks where the server stands once the workspace is open and the AI was looked at.
async fn open_and_wait(link: &Connection, notices: &mut Notices) -> anyhow::Result<Status> {
    let mut status = tokio::time::timeout(OPEN_WAIT, opened(link, notices))
        .await
        .context("the workspace did not open in time")??;
    if status.ai.is_none() {
        status = standing_status(link, notices).await?;
    }
    Ok(status)
}

/// Asks where the server stands, and waits while it says the workspace is still opening.
async fn opened(link: &Connection, notices: &mut Notices) -> anyhow::Result<Status> {
    let mut status = link.call::<call::Status>(Nothing {}).await?;
    while status.workspace == WorkspacePhase::Opening {
        match notices.recv().await {
            Some(Notice::Status(next)) => status = next,
            Some(Notice::Changed) => {}
            None => anyhow::bail!("the connection closed while the workspace was opening"),
        }
    }
    Ok(status)
}

/// Waits until the server says how the AI stands.
async fn standing_status(link: &Connection, notices: &mut Notices) -> anyhow::Result<Status> {
    let status = link.call::<call::Status>(Nothing {}).await?;
    if status.ai.is_some() {
        return Ok(status);
    }
    tokio::time::timeout(LOOK_WAIT, async {
        loop {
            match notices.recv().await {
                Some(Notice::Status(next)) if next.ai.is_some() => return Ok(next),
                Some(_) => {}
                None => anyhow::bail!("the connection closed while the AI was looked at"),
            }
        }
    })
    .await
    .context("the AI was not looked at in time")?
}

/// Reads status notices until `there` is true of one, giving every status notice read.
async fn follow_setup(
    notices: &mut Notices,
    there: impl Fn(&Status) -> bool,
) -> anyhow::Result<Vec<Status>> {
    let mut seen = Vec::new();
    let reached = tokio::time::timeout(SETUP_WAIT, async {
        loop {
            match notices.recv().await {
                Some(Notice::Status(status)) => {
                    let arrived = there(&status);
                    seen.push(status);
                    if arrived {
                        return true;
                    }
                }
                Some(Notice::Changed) => {}
                None => return false,
            }
        }
    })
    .await
    .context("a set-up did not get where it was waited for")?;
    anyhow::ensure!(reached, "the connection closed while a set-up was followed");
    Ok(seen)
}

/// Waits until the server says the turn is over, and gives it as it was told then.
async fn wait_turn_over(
    link: &Connection,
    notices: &mut Notices,
    turn: i64,
) -> anyhow::Result<Turn> {
    let known = link
        .call::<call::Status>(Nothing {})
        .await?
        .turns
        .into_iter()
        .find(|known| known.id == turn && known.state.is_over());
    if let Some(known) = known {
        return Ok(known);
    }
    let reached = tokio::time::timeout(TURN_WAIT, async {
        loop {
            match notices.recv().await {
                Some(Notice::Status(status)) => {
                    if let Some(known) = status
                        .turns
                        .into_iter()
                        .find(|known| known.id == turn && known.state.is_over())
                    {
                        return Some(known);
                    }
                }
                Some(Notice::Changed) => {}
                None => return None,
            }
        }
    })
    .await
    .context("a turn did not end in time")?;
    reached.context("the connection closed while a turn was followed")
}

/// The parts of a set-up as status notices told them, with repeats of one part left out.
fn setup_steps(seen: &[Status]) -> Vec<Option<SetupStep>> {
    let mut steps = Vec::new();
    for status in seen {
        let ready = status
            .ai
            .as_ref()
            .is_some_and(|standing| standing.state == AiState::Ready);
        // A status that says nothing about the set-up and is not about a ready AI is from
        // before the set-up started.
        if status.setup.step.is_none() && status.setup.failed.is_none() && !ready {
            continue;
        }
        if steps.last() != Some(&status.setup.step) {
            steps.push(status.setup.step);
        }
    }
    steps
}

/// Waits a moment and says whether no status notice told of a part or a failure.
async fn no_setup_notice(notices: &mut Notices) -> bool {
    tokio::time::timeout(QUIET_WAIT, async {
        loop {
            match notices.recv().await {
                Some(Notice::Status(status))
                    if status.setup.step.is_some() || status.setup.failed.is_some() =>
                {
                    return;
                }
                Some(_) => {}
                None => return,
            }
        }
    })
    .await
    .is_err()
}

/// Throws away whatever the server said so far.
fn drain(notices: &mut Notices) {
    while notices.try_recv().is_ok() {}
}

/// What a server is started with: the workspace in `state_dir`, and the named AI.
fn setup(state_dir: &Path, agent: &str) -> Setup {
    Setup {
        state_dir: Some(state_dir.to_path_buf()),
        agent: Some(agent.to_string()),
        ..Setup::default()
    }
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "blank_server_setup_{}_{}",
        std::process::id(),
        nanos
    ))
}
