//! Starts the Blank server with a stand-in for an AI that is not set up yet on a throwaway
//! workspace and checks what the app is told about setting it up.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use blank_client::{Connection, LocalServer, Notices, Setup};
use blank_core::AiState;
use blank_protocol::{Nothing, Notice, Status, WorkspacePhase, call};

/// How long the workspace may take to open. The first run on a computer downloads Postgres.
const OPEN_WAIT: Duration = Duration::from_secs(180);

/// How long a look at how the AI stands may take.
const LOOK_WAIT: Duration = Duration::from_secs(5);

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
}

fn main() -> ExitCode {
    // The check starts this same program again as the server.
    if let Some(ended) = blank_server::run_if_asked() {
        return ended;
    }

    let state_dir = throwaway_state_dir();
    let mut checks = Checks::default();
    if let Err(error) = run(&state_dir, &mut checks) {
        println!("FAIL setup: {error:#}");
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
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run(state_dir: &Path, checks: &mut Checks) -> anyhow::Result<()> {
    let program = std::env::current_exe().context("find this program")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .context("start a runtime to wait on")?;

    let mut server = LocalServer::start(&program, setup(state_dir, blank_agent::SCRIPTED_FRESH))?;
    let (link, mut notices) = server.connect()?;
    let checked = runtime.block_on(fresh(&link, &mut notices, checks));
    drop(link);
    checks.record("the server stops when the app leaves", server.stop());
    checks.record(
        "the database stopped with it",
        !state_dir.join("data").join("postmaster.pid").exists(),
    );
    checked
}

/// What is asked of the server with the fresh stand-in.
async fn fresh(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let mut status = tokio::time::timeout(OPEN_WAIT, opened(link, notices))
        .await
        .context("the workspace did not open in time")??;
    if status.ai.is_none() {
        status = standing_status(link, notices).await?;
    }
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
    Ok(())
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
