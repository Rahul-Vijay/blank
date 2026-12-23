//! The messages and shared names between Blank and its editor programs.
//!
//! Blank starts an editor program and connects to it over one local socket. Both sides
//! use this crate for the handshake, the message types and the length-prefixed codec.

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
