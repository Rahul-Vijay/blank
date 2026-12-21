//! Signing in to Blank through the browser: the catcher and the browser opener.

use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Context;
use blank_protocol::SignInService;

/// Blank's own sign-in service: the Clerk app that Blank's accounts are kept in.
pub fn blank_sign_in() -> SignInService {
    SignInService {
        issuer: "https://precise-amoeba-9249.clerk.accounts.dev".to_string(),
        client: "aHIFq16uQUsxdyNY".to_string(),
    }
}

/// Opens `address` in the person's own browser. Accepts only `https://` addresses, or
/// `http://127.0.0.1` for a stand-in on this computer.
pub fn open_in_browser(address: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        may_open(address),
        "The sign-in address is not one Blank opens."
    );
    let program = opener();
    let mut child = std::process::Command::new(program)
        .arg(address)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("start {program} to open the browser"))?;
    std::thread::spawn(move || {
        child.wait().ok();
    });
    Ok(())
}

/// Whether an address may be handed to the browser: `https://`, or `http://127.0.0.1` for a
/// stand-in on this computer.
fn may_open(address: &str) -> bool {
    if address.starts_with("https://") {
        return true;
    }
    address
        .strip_prefix("http://127.0.0.1")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(':') || rest.starts_with('/'))
}

/// The system program that opens an address in the person's browser.
fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    }
}

/// How long a catcher waits for the browser before it gives up by itself.
const WAIT_LIMIT: Duration = Duration::from_secs(10 * 60);

/// How often the catcher looks again whether the wait should end.
const WAIT_STEP: Duration = Duration::from_millis(10);

/// How long reading one request from the browser may take.
const READ_WAIT: Duration = Duration::from_secs(2);

/// The most of a request from the browser the catcher reads.
const MOST_REQUEST: usize = 16 * 1024;

/// What the browser shows when signing in worked.
const SUCCESS_PAGE: &str = r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Signed in</title></head>
<body style="font-family: system-ui, sans-serif; margin: 4rem auto; max-width: 36rem; line-height: 1.5;">
<p>You are signed in. You can close this tab and go back to Blank.</p>
</body>
</html>
"#;

/// What the browser shows when signing in did not finish.
const FAILED_PAGE: &str = r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Signing in did not finish</title></head>
<body style="font-family: system-ui, sans-serif; margin: 4rem auto; max-width: 36rem; line-height: 1.5;">
<p>Signing in did not finish. Go back to Blank and try again.</p>
</body>
</html>
"#;

/// The code and state the browser came back with. It has no `Debug`, so that they are never
/// printed by accident.
pub struct Callback {
    /// The code the sign-in service gave the browser.
    pub code: String,
    /// The state that matches this attempt.
    pub state: String,
}

/// A listener on this computer only that waits for the browser to come back after a person
/// signs in.
pub struct Catcher {
    listener: TcpListener,
    address: String,
    stop: Arc<AtomicBool>,
}

/// Ends a catcher's wait early from another thread. Cheap to clone.
#[derive(Clone)]
pub struct GiveUp(Arc<AtomicBool>);

impl GiveUp {
    /// Ends the catcher's wait early. Does nothing when it has already ended.
    pub fn give_up(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Catcher {
    /// Starts listening on `127.0.0.1`, on a port the system picks.
    pub fn start() -> anyhow::Result<Catcher> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).context("listen for the sign-in")?;
        let port = listener
            .local_addr()
            .context("find the sign-in listener's port")?
            .port();
        listener
            .set_nonblocking(true)
            .context("watch for the sign-in")?;
        let address = format!("http://127.0.0.1:{port}/callback");
        tracing::info!(port, "the sign-in catcher listens");
        Ok(Catcher {
            listener,
            address,
            stop: Arc::new(AtomicBool::new(false)),
        })
    }

    /// The address the browser comes back to: `http://127.0.0.1:<port>/callback`.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Gives a way to end the wait early from another thread.
    pub fn give_up(&self) -> GiveUp {
        GiveUp(self.stop.clone())
    }

    /// Waits for the browser to come back once. Returns the code and state it brought, or
    /// `None` when signing in did not finish, was given up, or took longer than ten minutes.
    pub fn wait(self) -> Option<Callback> {
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            if self.stop.load(Ordering::SeqCst) || Instant::now() >= deadline {
                return None;
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    if let Some(result) = answer(&mut stream) {
                        return result;
                    }
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(WAIT_STEP);
                }
                Err(_) => std::thread::sleep(WAIT_STEP),
            }
        }
    }
}

/// Answers one request from the browser. `None` keeps waiting; `Some` ends the wait.
fn answer(stream: &mut TcpStream) -> Option<Option<Callback>> {
    let Some((method, target)) = read_request(stream) else {
        respond(stream, "400 Bad Request", "text/plain", "Bad request.");
        return None;
    };
    if method != "GET" {
        respond(stream, "400 Bad Request", "text/plain", "Bad request.");
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    if path != "/callback" {
        respond(stream, "404 Not Found", "text/plain", "Not found.");
        return None;
    }
    if let (Some(code), Some(state)) = (query_value(query, "code"), query_value(query, "state")) {
        respond(stream, "200 OK", "text/html", SUCCESS_PAGE);
        return Some(Some(Callback { code, state }));
    }
    if query_value(query, "error").is_some() {
        respond(stream, "200 OK", "text/html", FAILED_PAGE);
        return Some(None);
    }
    respond(stream, "400 Bad Request", "text/plain", "Bad request.");
    None
}

/// Reads one request from the browser and gives its method and target.
fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(READ_WAIT)).ok()?;
    let mut seen = Vec::new();
    let mut chunk = [0; 1024];
    while seen.len() < MOST_REQUEST {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        seen.extend_from_slice(&chunk[..read]);
        if seen.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&seen);
    let mut parts = text.lines().next()?.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    Some((method, target))
}

/// The percent-decoded value of one query parameter. `None` when it is not there.
fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (percent_decode(key) == name).then(|| percent_decode(value))
    })
}

/// Percent-decodes one part of a query string.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(byte) = hex {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Sends one whole answer to the browser and closes the connection.
fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) {
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catcher_gives_back_a_code_and_state() {
        let catcher = Catcher::start().unwrap();
        let port = catcher.listener.local_addr().unwrap().port();
        let waiting = std::thread::spawn(move || catcher.wait());
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /callback?code=a%2Fb&state=xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.contains("You are signed in. You can close this tab and go back to Blank."));
        let callback = waiting.join().unwrap().unwrap();
        assert_eq!(callback.code, "a/b");
        assert_eq!(callback.state, "xyz");
    }

    #[test]
    fn a_request_to_another_path_does_not_end_the_wait() {
        let catcher = Catcher::start().unwrap();
        let port = catcher.listener.local_addr().unwrap().port();
        let waiting = std::thread::spawn(move || catcher.wait());
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /other HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.contains("Not found."));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waiting.is_finished());

        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /callback?code=c&state=s HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let callback = waiting.join().unwrap().unwrap();
        assert_eq!(callback.code, "c");
        assert_eq!(callback.state, "s");
    }

    #[test]
    fn giving_up_ends_the_wait_and_frees_the_port() {
        let catcher = Catcher::start().unwrap();
        let port = catcher.listener.local_addr().unwrap().port();
        let give_up = catcher.give_up();
        let waiting = std::thread::spawn(move || catcher.wait());
        give_up.give_up();
        assert!(waiting.join().unwrap().is_none());
        TcpListener::bind(("127.0.0.1", port)).unwrap();
    }
}
