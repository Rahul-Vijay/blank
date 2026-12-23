//! Ways a file reaches Blank from outside its own screens.

use std::{
    collections::hash_map::RandomState,
    ffi::OsString,
    fs::{self, OpenOptions},
    hash::{BuildHasher, Hasher},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The file in the workspace folder holding where a running copy of Blank listens.
const ENDPOINT_FILE: &str = "blank.open";
/// The file locked while a workspace folder is open.
const LOCK_FILE: &str = "blank.lock";
/// The length of the secret a second start sends before its file path.
const SECRET_LEN: usize = 32;
/// The largest path a hand-over request may carry.
const MOST_PATH_BYTES: usize = 1 << 20;
/// How long connecting to a running copy of Blank may take.
const CONNECT_WAIT: Duration = Duration::from_millis(600);
/// How long a hand-over connection may take.
const IO_WAIT: Duration = Duration::from_secs(2);

/// Files handed to this copy of Blank from outside, waiting for a window to show them.
#[derive(Clone, Default)]
pub struct Inbox {
    files: Arc<Mutex<Vec<PathBuf>>>,
}

impl Inbox {
    /// Adds a file waiting to be shown.
    pub fn push(&self, path: PathBuf) {
        if let Ok(mut files) = self.files.lock() {
            files.push(path);
        }
    }

    /// Takes the files waiting to be shown.
    pub fn take(&self) -> Vec<PathBuf> {
        self.files
            .lock()
            .map(|mut files| std::mem::take(&mut *files))
            .unwrap_or_default()
    }
}

/// The address second starts use while this copy of Blank runs.
pub struct Listening {
    endpoint: PathBuf,
}

impl Drop for Listening {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.endpoint);
    }
}

/// Listens on this computer for a file a second start hands over, adds each to `inbox`, and
/// writes the address in `state_folder`. Gives `None` when it cannot.
pub fn listen(state_folder: &Path, inbox: Inbox) -> Option<Listening> {
    if folder_lock_held(state_folder) || endpoint_live(state_folder) {
        return None;
    }
    fs::create_dir_all(state_folder).ok()?;
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
        Ok(listener) => listener,
        Err(error) => {
            tracing::warn!(%error, "could not listen for a handed over file");
            return None;
        }
    };
    let port = listener.local_addr().ok()?.port();
    let secret = new_secret();
    let endpoint = state_folder.join(ENDPOINT_FILE);
    if let Err(error) = write_endpoint(&endpoint, port, &secret) {
        tracing::warn!(%error, "could not write the hand-over address");
        return None;
    }
    let expected = secret;
    if let Err(error) = std::thread::Builder::new()
        .name("blank-open".to_string())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(path) = read_request(stream, &expected) {
                    inbox.push(path);
                }
            }
        })
    {
        tracing::warn!(%error, "could not start the hand-over listener");
        let _ = fs::remove_file(&endpoint);
        return None;
    }
    Some(Listening { endpoint })
}

/// Whether a Blank server already holds the workspace folder's lock.
fn folder_lock_held(state_folder: &Path) -> bool {
    let Ok(file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state_folder.join(LOCK_FILE))
    else {
        return false;
    };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// Whether another copy of Blank answers at the address in `state_folder`.
fn endpoint_live(state_folder: &Path) -> bool {
    let Some((port, _)) = read_endpoint(&state_folder.join(ENDPOINT_FILE)) else {
        return false;
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&address, CONNECT_WAIT).is_ok()
}

/// Writes the address a second start reads, readable only by this person.
fn write_endpoint(path: &Path, port: u16, secret: &str) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    writeln!(file, "{port}\n{secret}")?;
    file.flush()
}

/// Hex text for this run, kept in the address file that only this person can read.
fn new_secret() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(now);
    hasher.write_u32(std::process::id());
    let first = hasher.finish();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(first);
    hasher.write_u128(now);
    format!("{first:016x}{:016x}", hasher.finish())
}

/// Reads one handed over path from `stream` after checking the secret; says it was taken.
fn read_request(mut stream: TcpStream, expected: &str) -> Option<PathBuf> {
    stream.set_read_timeout(Some(IO_WAIT)).ok()?;
    stream.set_write_timeout(Some(IO_WAIT)).ok()?;
    let mut head = [0u8; 4 + SECRET_LEN + 4];
    stream.read_exact(&mut head).ok()?;
    if &head[..4] != b"BOF1" || &head[4..4 + SECRET_LEN] != expected.as_bytes() {
        return None;
    }
    let len = u32::from_be_bytes(head[4 + SECRET_LEN..].try_into().ok()?) as usize;
    if len == 0 || len > MOST_PATH_BYTES {
        return None;
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes).ok()?;
    let path = path_from_wire(bytes)?;
    stream.write_all(&[1]).ok()?;
    Some(path)
}

/// A path from the bytes carried by a hand-over request.
#[cfg(unix)]
fn path_from_wire(bytes: Vec<u8>) -> Option<PathBuf> {
    path_from_bytes(bytes)
}

/// A path from the bytes carried by a hand-over request.
#[cfg(windows)]
fn path_from_wire(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let wide: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(PathBuf::from(std::ffi::OsString::from_wide(&wide)))
}

/// A path from the bytes carried by a hand-over request.
#[cfg(not(any(unix, windows)))]
fn path_from_wire(bytes: Vec<u8>) -> Option<PathBuf> {
    path_from_bytes(bytes)
}

/// The path a command-line argument names, read from the folder Blank started in when it is
/// not absolute already.
pub fn command_line_path(argument: OsString) -> PathBuf {
    let path = PathBuf::from(argument);
    if path.is_absolute() {
        path
    } else {
        std::path::absolute(&path).unwrap_or(path)
    }
}

/// Hands `path` to the copy of Blank running on `state_folder`. Gives `true` when that copy
/// took the file; when no copy is listening, gives `false`.
pub fn hand_over(state_folder: &Path, path: &Path) -> bool {
    let Some((port, secret)) = read_endpoint(&state_folder.join(ENDPOINT_FILE)) else {
        return false;
    };
    let bytes = path_to_wire(path);
    if bytes.is_empty() || bytes.len() > MOST_PATH_BYTES {
        return false;
    }
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, CONNECT_WAIT) else {
        return false;
    };
    send_request(&mut stream, &secret, &bytes).is_ok()
}

/// Writes the secret and path of one hand-over request and waits to be told it was taken.
fn send_request(stream: &mut TcpStream, secret: &str, bytes: &[u8]) -> std::io::Result<()> {
    stream.set_read_timeout(Some(IO_WAIT))?;
    stream.set_write_timeout(Some(IO_WAIT))?;
    let len =
        u32::try_from(bytes.len()).map_err(|_| std::io::Error::other("the path is too long"))?;
    stream.write_all(b"BOF1")?;
    stream.write_all(secret.as_bytes())?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()?;
    let mut taken = [0u8; 1];
    stream.read_exact(&mut taken)?;
    if taken[0] == 1 {
        Ok(())
    } else {
        Err(std::io::Error::other("the file was not taken"))
    }
}

/// The port and secret a running copy of Blank wrote to `path`.
fn read_endpoint(path: &Path) -> Option<(u16, String)> {
    let text = fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let port = lines.next()?.trim().parse::<u16>().ok()?;
    let secret = lines.next()?.trim();
    if port == 0
        || secret.len() != SECRET_LEN
        || !secret.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some((port, secret.to_string()))
}

/// The bytes of `path` sent over the hand-over connection.
#[cfg(unix)]
fn path_to_wire(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

/// The bytes of `path` sent over the hand-over connection.
#[cfg(windows)]
fn path_to_wire(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The bytes of `path` sent over the hand-over connection.
#[cfg(not(any(unix, windows)))]
fn path_to_wire(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

/// The path named by a file address, as macOS hands one over: `file:///Users/...`, with
/// characters percent-encoded. Gives `None` for anything that is not a local file address.
pub fn path_from_url(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let at = rest.find('/')?;
    let (host, path) = rest.split_at(at);
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    path_from_bytes(percent_decode(path)?)
}

/// The bytes of `text`, with `%XX` escapes turned into the bytes they name.
fn percent_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let high = hex_value(*bytes.get(at + 1)?)?;
            let low = hex_value(*bytes.get(at + 2)?)?;
            out.push((high << 4) | low);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    Some(out)
}

/// The value of one hexadecimal digit.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// A path from the bytes of its name.
#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

/// A path from the bytes of its name.
#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}
