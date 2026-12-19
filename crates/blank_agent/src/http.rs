//! The little of HTTP the stand-in needs to ask Blank's tools: one message out, one answer
//! back.

use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

/// How long the tools may take to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(60);

/// Posts one JSON message to `url`, showing `secret`, and gives the status and the body of
/// the answer. It blocks until the answer is there, so it is not for a runtime's own
/// threads.
pub(crate) fn post(url: &str, secret: &str, body: &str) -> std::io::Result<(u16, String)> {
    let address = url
        .strip_prefix("http://")
        .ok_or_else(|| unreadable("the address is not plain HTTP"))?;
    let (host, path) = match address.find('/') {
        Some(at) => (&address[..at], &address[at..]),
        None => (address, "/"),
    };
    let mut stream = TcpStream::connect(host)?;
    stream.set_read_timeout(Some(ANSWER_WAIT))?;
    stream.set_write_timeout(Some(ANSWER_WAIT))?;
    // The connection is closed after one answer, so the answer ends where the stream does.
    let request = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host}\r\n\
         Authorization: Bearer {secret}\r\n\
         Content-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n\
         {body}",
        body.len()
    );
    stream.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer
        .split_once("\r\n\r\n")
        .ok_or_else(|| unreadable("the answer has no body"))?;
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .ok_or_else(|| unreadable("the answer has no status"))?;
    Ok((status, body.to_string()))
}

/// The error for an address or an answer that cannot be read.
fn unreadable(why: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, why)
}
