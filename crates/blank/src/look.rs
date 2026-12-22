//! Drawing a picture of a screen for the AI's `look` tool.
//!
//! The server asks a window to draw one screen and a window hands the request to [`draw`].
//! The drawing itself is the picture code's: this module keeps the one function the store
//! calls, with exactly what a picture needs: which screen, its content as the views take
//! it, the size in points and whether the look is light or dark.

use blank_protocol::{LookAt, LookContent, LookSize};
use blank_theme::ThemeMode;

/// Draws `screen` with `content` at `size` in `mode` and gives PNG bytes, or one plain
/// sentence saying why there is no picture.
pub fn draw(
    _screen: LookAt,
    _content: LookContent,
    _size: LookSize,
    _mode: ThemeMode,
) -> Result<Vec<u8>, String> {
    Err("Pictures are not available yet.".to_string())
}
