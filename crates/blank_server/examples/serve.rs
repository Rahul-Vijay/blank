//! Starts the Blank server on a throwaway workspace and checks what it answers.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use blank_client::{Connection, LocalServer};
use blank_protocol::{
    Failure, Method, Nothing, Notice, Status, WS_PATH, WorkspacePhase, call, code,
    ws_path_and_query,
};
use tokio::sync::mpsc::UnboundedReceiver;

/// How long the workspace may take to open. The first run on a computer downloads Postgres.
const OPEN_WAIT: Duration = Duration::from_secs(180);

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

/// A call no server knows.
struct Later;

impl Method for Later {
    const NAME: &'static str = "later";
    type Params = Nothing;
    type Answer = Nothing;
}

fn main() -> ExitCode {
    // The check starts this same program again as the server.
    if let Some(ended) = blank_server::run_if_asked() {
        return ended;
    }

    let state_dir = throwaway_state_dir();
    let mut checks = Checks::default();
    if let Err(error) = run(&state_dir, &mut checks) {
        println!("FAIL serve: {error:#}");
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
    let mut server = LocalServer::start(&program, Some(state_dir.to_path_buf()), None)?;
    checks.record(
        "the server starts and says where it listens",
        server.port() != 0,
    );

    let port = server.port();
    let bearer = format!("Bearer {}", server.secret());
    let door = ws_path_and_query();
    checks.result(
        "a request without the secret is turned away",
        knock(port, &door, &[]).map(|status| status == 401),
    );
    checks.result(
        "a wrong secret is turned away",
        knock(port, &door, &[("Authorization", "Bearer wrong")]).map(|status| status == 401),
    );
    checks.result(
        "a web page is turned away",
        knock(
            port,
            &door,
            &[
                ("Authorization", bearer.as_str()),
                ("Origin", "https://example.com"),
            ],
        )
        .map(|status| status == 403),
    );
    checks.result(
        "another version of the protocol is turned away",
        knock(
            port,
            &format!("{WS_PATH}?protocol=0"),
            &[("Authorization", bearer.as_str())],
        )
        .map(|status| status == 426),
    );
    checks.result(
        "the app is let in",
        knock(port, &door, &[("Authorization", bearer.as_str())]).map(|status| status == 101),
    );

    let (link, mut notices) = server.connect()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .context("start a runtime to wait on")?;
    let asked = runtime.block_on(ask(&link, &mut notices, checks));
    drop(link);

    checks.record("the server stops when the app leaves", server.stop());
    checks.record(
        "the database stopped with it",
        !state_dir.join("data").join("postmaster.pid").exists(),
    );
    asked
}

/// Everything that is asked over the connection.
async fn ask(
    link: &Connection,
    notices: &mut UnboundedReceiver<Notice>,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let status = tokio::time::timeout(OPEN_WAIT, opened(link, notices))
        .await
        .context("the workspace did not open in time")??;
    checks.record(
        "the workspace opens",
        status.workspace == WorkspacePhase::Open,
    );

    let unknown = link.call::<Later>(Nothing {}).await;
    checks.record(
        "a call the server does not know is refused",
        unknown.is_err_and(|error| {
            error
                .downcast_ref::<Failure>()
                .is_some_and(|failure| failure.code == code::UNKNOWN_METHOD)
        }),
    );
    Ok(())
}

/// Asks where the server stands, and waits while it says the workspace is still opening.
async fn opened(
    link: &Connection,
    notices: &mut UnboundedReceiver<Notice>,
) -> anyhow::Result<Status> {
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

/// Asks for a WebSocket connection by hand, and gives the status the server answers with.
fn knock(port: u16, path: &str, headers: &[(&str, &str)]) -> anyhow::Result<u16> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).context("reach the server")?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes())?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .context("read the server's answer")?;
    line.split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .with_context(|| format!("understand the server's answer: {line}"))
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "blank_server_serve_{}_{}",
        std::process::id(),
        nanos
    ))
}
