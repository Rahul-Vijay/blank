//! Starting an editor program, talking to it and keeping the file safe.

use std::path::PathBuf;

use blank_editor_wire::{FileKind, ToBlank};

/// What the window tells a session to open and how the editor's area looks.
#[derive(Clone, Debug)]
pub struct OpenOptions {
    /// The editor program to start.
    pub program: PathBuf,
    /// The file to open in it.
    pub file: PathBuf,
    /// The area's width in points.
    pub width: f32,
    /// The area's height in points.
    pub height: f32,
    /// The screen's scale.
    pub scale: f32,
    /// Whether the screen is dark.
    pub dark: bool,
}

/// Why an editor program was turned away after it connected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The program speaks a different version of the wire than Blank.
    WireVersion {
        /// The version the program said it speaks.
        program: u32,
        /// The version Blank speaks.
        expected: u32,
    },
    /// The program edits another kind of file than the one to open.
    Kind {
        /// The kind the program said it edits.
        program: FileKind,
        /// The kind of the file to open.
        expected: FileKind,
    },
}

/// How opening a file or a running session ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The program said it closed after Blank asked it to, and ended.
    Closed,
    /// The program went away by itself. `output` is the last lines it wrote to error
    /// output, shortened.
    WentAway {
        /// The program's exit code, when there was one.
        code: Option<i32>,
        /// The shortened last lines of its error output.
        output: String,
    },
    /// The program did not connect before the time limit. `output` is the last lines it
    /// wrote to error output, shortened.
    NeverConnected {
        /// The program's exit code, when there was one.
        code: Option<i32>,
        /// The shortened last lines of its error output.
        output: String,
    },
    /// The program connected but speaks another wire version or edits another kind.
    Refused(Refusal),
    /// The program could not be started.
    NotStarted(String),
    /// The file's ending names no kind of file Blank has an editor for.
    UnsupportedFile,
}

/// What a session tells the window, in order. It ends with [`Event::Ended`].
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A message from the editor program other than its first hello and its closed notice.
    Message(ToBlank),
    /// The session ended, and nothing more will come.
    Ended(Ending),
}
