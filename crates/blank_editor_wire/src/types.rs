//! Small shared values: positions, modifier keys, mouse buttons and pointer shapes.

use serde::{Deserialize, Serialize};

/// A point in the editor's area, in points from its top left corner.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Distance from the left edge, in points.
    pub x: f32,
    /// Distance from the top edge, in points.
    pub y: f32,
}

/// The modifier keys held while a mouse or key message was made.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    /// The control key.
    pub control: bool,
    /// The alt key (Option on a Mac).
    pub alt: bool,
    /// The shift key.
    pub shift: bool,
    /// The main shortcut key: Command on a Mac, Control on other systems.
    pub platform: bool,
    /// A function key.
    pub function: bool,
}

/// A mouse button.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    /// The left button.
    Left,
    /// The right button.
    Right,
    /// The middle button.
    Middle,
}

/// The pointer shape the program wants shown over the editor's area.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorShape {
    /// The default arrow.
    Arrow,
    /// A text insertion beam.
    Text,
    /// A pointing hand for links and buttons.
    PointingHand,
    /// An open hand, ready to grab.
    Grab,
    /// A closed hand, while dragging.
    Grabbing,
    /// A crosshair.
    Crosshair,
    /// A circle with a slash: not allowed.
    NotAllowed,
    /// A busy or wait indicator.
    Wait,
    /// A left-right resize arrow.
    ResizeHorizontal,
    /// An up-down resize arrow.
    ResizeVertical,
    /// A diagonal resize arrow from top left to bottom right.
    ResizeNwSe,
    /// A diagonal resize arrow from top right to bottom left.
    ResizeNeSw,
}
