//! Errors from reading and writing messages on the connection.

use std::fmt;

/// A message could not be read from the connection.
#[derive(Debug)]
pub enum ReadError {
    /// The other side closed the connection cleanly before a new message started.
    Closed,
    /// Reading from the connection failed.
    Io(std::io::Error),
    /// A message body was not JSON or did not have the shape of a known message.
    Json(serde_json::Error),
    /// A message body was longer than the allowed limit, in bytes.
    TooLarge {
        /// The length the sender asked for, in bytes.
        size: usize,
        /// The largest length allowed, in bytes.
        limit: usize,
    },
    /// A message was invalid for another reason, explained in words.
    Invalid(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Closed => f.write_str("the other side closed the connection"),
            ReadError::Io(error) => write!(f, "could not read the connection: {error}"),
            ReadError::Json(error) => write!(f, "a message is not valid: {error}"),
            ReadError::TooLarge { size, limit } => {
                write!(f, "a message is {size} bytes, over the {limit} byte limit")
            }
            ReadError::Invalid(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReadError::Io(error) => Some(error),
            ReadError::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ReadError {
    fn from(error: std::io::Error) -> Self {
        ReadError::Io(error)
    }
}

impl From<serde_json::Error> for ReadError {
    fn from(error: serde_json::Error) -> Self {
        ReadError::Json(error)
    }
}

/// A message could not be written to the connection.
#[derive(Debug)]
pub enum WriteError {
    /// Writing to the connection failed.
    Io(std::io::Error),
    /// A message could not be turned into JSON.
    Json(serde_json::Error),
    /// A message body was longer than the allowed limit, in bytes.
    TooLarge {
        /// The length of the message body, in bytes.
        size: usize,
        /// The largest length allowed, in bytes.
        limit: usize,
    },
    /// A message was invalid for another reason, explained in words.
    Invalid(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Io(error) => write!(f, "could not write the connection: {error}"),
            WriteError::Json(error) => write!(f, "a message could not be written: {error}"),
            WriteError::TooLarge { size, limit } => {
                write!(f, "a message is {size} bytes, over the {limit} byte limit")
            }
            WriteError::Invalid(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for WriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WriteError::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for WriteError {
    fn from(error: std::io::Error) -> Self {
        WriteError::Io(error)
    }
}

impl From<serde_json::Error> for WriteError {
    fn from(error: serde_json::Error) -> Self {
        WriteError::Json(error)
    }
}
