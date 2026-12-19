//! A Blank server of the app's own, on this computer.

use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use anyhow::Context;
use blank_protocol::{Boot, PROTOCOL_VERSION, Ready, SERVER_FLAG};
use rand::RngExt;
use rand::distr::Alphanumeric;

use crate::{Connection, Notices};

/// How long the server may take to say that it listens.
const READY_WAIT: Duration = Duration::from_secs(10);

/// How long the server may take to stop. It stops its database first, which takes about a
/// second, and waits for one that is still starting.
const STOP_WAIT: Duration = Duration::from_secs(8);

/// What a server of the app's own is started with. `None` is the normal choice for each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    /// The workspace's folder.
    pub state_dir: Option<PathBuf>,
    /// Where the database's programs are kept.
    pub install_dir: Option<PathBuf>,
    /// The AI that what people ask for runs on, by the name of its adapter.
    pub agent: Option<String>,
}

/// A Blank server that runs as a process of its own for as long as this is kept.
pub struct LocalServer {
    child: Child,
    /// Closing it is how the server is told to stop.
    stdin: Option<ChildStdin>,
    port: u16,
    secret: String,
}

impl LocalServer {
    /// Starts `program` as a Blank server and waits until it listens, which takes a moment.
    /// The workspace itself opens afterwards, and the server says how that went.
    pub fn start(program: &Path, setup: Setup) -> anyhow::Result<LocalServer> {
        let mut child = Command::new(program)
            .arg(SERVER_FLAG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| format!("start {}", program.display()))?;
        let stdin = child.stdin.take();
        // From here on dropping `server` stops the process, whatever goes wrong.
        let mut server = LocalServer {
            child,
            stdin,
            port: 0,
            secret: new_secret(),
        };
        server.port = server.boot(setup)?;
        Ok(server)
    }

    /// Hands the server its first line and waits for the port it listens on.
    fn boot(&mut self, setup: Setup) -> anyhow::Result<u16> {
        let boot = Boot {
            secret: self.secret.clone(),
            state_dir: setup.state_dir,
            install_dir: setup.install_dir,
            agent: setup.agent,
        };
        let mut line = serde_json::to_string(&boot).context("write the server's first line")?;
        line.push('\n');
        let stdin = self
            .stdin
            .as_mut()
            .context("reach the server's standard input")?;
        stdin
            .write_all(line.as_bytes())
            .context("write the server's first line")?;
        stdin.flush().context("write the server's first line")?;

        let stdout = self
            .child
            .stdout
            .take()
            .context("reach the server's standard output")?;
        let (said, heard) = mpsc::channel();
        std::thread::Builder::new()
            .name("blank-server-output".to_string())
            .spawn(move || {
                // Only the first line is waited for. The rest is read and dropped, so that
                // the server never waits on a full pipe.
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    said.send(line).ok();
                }
            })
            .context("start the thread that reads the server's output")?;
        let line = heard
            .recv_timeout(READY_WAIT)
            .context("The Blank server did not say that it listens.")?;
        let ready: Ready =
            serde_json::from_str(&line).context("understand the Blank server's first line")?;
        anyhow::ensure!(
            ready.protocol == PROTOCOL_VERSION,
            "This copy of Blank and its server speak different versions of the Blank protocol."
        );
        Ok(ready.port)
    }

    /// The port the server listens on, on this computer only.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// What the server asks to be shown before it lets anyone in.
    pub fn secret(&self) -> &str {
        &self.secret
    }

    /// Connects to the server. Blocks for a moment.
    pub fn connect(&self) -> anyhow::Result<(Connection, Notices)> {
        Connection::open(self.port, &self.secret)
    }

    /// Tells the server to stop by closing its standard input, and waits until it has. Blocks
    /// for about a second. A server that takes too long is killed. Returns whether it stopped
    /// by itself.
    pub fn stop(&mut self) -> bool {
        self.stdin = None;
        let deadline = Instant::now() + STOP_WAIT;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => break,
            }
        }
        tracing::warn!("the Blank server did not stop in time");
        self.child.kill().ok();
        self.child.wait().ok();
        false
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A secret nobody can guess, new for each server.
fn new_secret() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect()
}
