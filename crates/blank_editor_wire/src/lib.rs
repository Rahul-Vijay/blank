//! The messages and shared names between Blank and its editor programs.
//!
//! Blank listens on `127.0.0.1` on a free port, starts an editor program in [`EDIT_MODE`]
//! with the port in [`PORT_ENV`] and a fresh secret in [`SECRET_ENV`], and accepts one
//! connection. The program's first message is [`ToBlank::Hello`] carrying the secret, the
//! [`WIRE_VERSION`] it was built for and its [`FileKind`]; Blank drops a connection whose
//! first message does not match.
//!
//! Every message is a four byte big-endian length, then that many bytes of UTF-8 JSON with
//! a `type` field. A [`ToBlank::Picture`] is followed at once by its raw `width * height * 4`
//! pixel bytes, never put into JSON: eight bits each of blue, green, red and alpha, opaque,
//! rows from the top, no padding. No message body may be over [`MAX_MESSAGE_BYTES`], and a
//! picture's sides may be at most [`MAX_PICTURE_SIDE`] pixels and its pixels at most
//! [`MAX_PICTURE_BYTES`] bytes. A message whose `type` this version does not know is skipped,
//! so a newer peer does not break the reader. Reading reports a clean end as
//! [`ReadError::Closed`], distinct from a broken message.

mod codec;
mod error;
mod kind;
mod protocol;
mod to_blank;
mod to_editor;
mod types;

pub use codec::{
    MAX_MESSAGE_BYTES, MAX_PICTURE_BYTES, MAX_PICTURE_SIDE, read_from_blank, read_from_editor,
    write_to_blank, write_to_editor,
};
pub use error::{ReadError, WriteError};
pub use kind::FileKind;
pub use protocol::{EDIT_MODE, MCP_MODE, PORT_ENV, SECRET_ENV, WIRE_VERSION};
pub use to_blank::ToBlank;
pub use to_editor::ToEditor;
pub use types::{CursorShape, Modifiers, MouseButton, Position};
