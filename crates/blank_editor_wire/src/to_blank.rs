//! The messages an editor program sends to Blank.

use crate::kind::FileKind;
use crate::types::CursorShape;
use serde::{Deserialize, Serialize};

/// A message an editor program sends to Blank.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToBlank {
    /// The first message: the shared `secret`, the `wire_version`, the `kind` of file and
    /// the program's own `version` text.
    Hello {
        secret: String,
        wire_version: u32,
        kind: FileKind,
        version: String,
    },
    /// The file is open.
    Opened,
    /// The file could not be opened; `message` is one sentence a person can read.
    OpenFailed { message: String },
    /// A picture of the editor, numbered `number`, `width` by `height` pixels. The pixels
    /// follow the JSON as raw bytes in the order given in the crate docs and are never in JSON.
    Picture {
        number: u64,
        width: u32,
        height: u32,
        #[serde(skip)]
        pixels: Vec<u8>,
    },
    /// Use pointer shape `shape` over the area.
    Cursor { shape: CursorShape },
    /// Put `text` on the clipboard.
    Clipboard { text: String },
    /// The program wants to paste; Blank answers with [`crate::ToEditor::Paste`].
    RequestPaste,
    /// Open the web address `url` in the person's browser.
    OpenUrl { url: String },
    /// The file has unsaved changes (`dirty` true) or none.
    Dirty { dirty: bool },
    /// The file was saved.
    Saved,
    /// The file could not be saved; `message` is one sentence a person can read.
    SaveFailed { message: String },
    /// The program closed; this is its last message.
    Closed,
}
