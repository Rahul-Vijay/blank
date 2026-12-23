//! The messages Blank sends to an editor program.

use crate::types::{Modifiers, MouseButton, Position};
use serde::{Deserialize, Serialize};

/// A message Blank sends to an editor program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToEditor {
    /// Open the file at `path`, with the area's first `width` and `height` in points,
    /// the screen's `scale` and whether the screen is `dark`.
    Open {
        path: String,
        width: f32,
        height: f32,
        scale: f32,
        dark: bool,
    },
    /// The area's size in points changed; `scale` is the screen's scale.
    Resize { width: f32, height: f32, scale: f32 },
    /// The pointer moved to `position` inside the area.
    PointerMoved { position: Position },
    /// The pointer left the area.
    PointerLeft,
    /// A mouse button went down at `position` with `modifiers` held.
    MouseDown {
        position: Position,
        button: MouseButton,
        modifiers: Modifiers,
    },
    /// A mouse button went up at `position` with `modifiers` held.
    MouseUp {
        position: Position,
        button: MouseButton,
        modifiers: Modifiers,
    },
    /// The wheel scrolled at `position` by `delta_x` points right and `delta_y` points up,
    /// with `modifiers` held.
    Scroll {
        position: Position,
        delta_x: f32,
        delta_y: f32,
        modifiers: Modifiers,
    },
    /// A pinch zoomed by `factor` at `position`.
    Pinch { position: Position, factor: f32 },
    /// A key went down. `key` is the name exactly as GPUI's `Keystroke::key` gives it.
    KeyDown {
        key: String,
        modifiers: Modifiers,
        repeat: bool,
    },
    /// A key went up, named as in [`ToEditor::KeyDown`].
    KeyUp { key: String, modifiers: Modifiers },
    /// The person typed `text`.
    TextInput { text: String },
    /// Copy the selection.
    Copy,
    /// Cut the selection.
    Cut,
    /// Paste `text` into the editor.
    Paste { text: String },
    /// The area gained (`focused` true) or lost the keyboard.
    Focus { focused: bool },
    /// The screen changed to dark (`dark` true) or light.
    Theme { dark: bool },
    /// Blank took picture number `number`; the program may send the next one.
    PictureTaken { number: u64 },
    /// Save the file now.
    Save,
    /// Read the file from disk again because someone else changed it.
    Reload,
    /// Save if needed, say the program closed and end.
    Close,
}
