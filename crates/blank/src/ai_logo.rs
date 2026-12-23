//! The official marks of the AIs Blank can set up.

use blank_theme::ThemeColors;
use gpui::{AnyElement, Hsla, Pixels, div, prelude::*, rgb, svg};

/// Claude's mark, as Anthropic draws it.
const CLAUDE: &[u8] = include_bytes!("../assets/ai/claude.svg");

/// OpenAI's mark, as OpenAI draws it.
const OPENAI: &[u8] = include_bytes!("../assets/ai/openai.svg");

/// Claude's own orange, the same on both themes.
const CLAUDE_ORANGE: u32 = 0xD97757;

/// The mark of the AI with the given adapter name, as a square of `size` pixels that never
/// shrinks in a row.
///
/// Claude's mark keeps its own orange on both themes. OpenAI's mark takes the theme's ink,
/// so it is dark on the light theme and light on the dark one. An adapter with no mark
/// gets an empty square of the same size so rows still line up.
pub fn ai_logo(adapter: &str, size: Pixels, colors: ThemeColors) -> AnyElement {
    let (drawing, colour): (&[u8], Hsla) = match adapter {
        "claude" => (CLAUDE, rgb(CLAUDE_ORANGE).into()),
        "codex" => (OPENAI, colors.ink),
        _ => return div().flex_none().w(size).h(size).into_any_element(),
    };
    svg()
        .data(drawing)
        .flex_none()
        .w(size)
        .h(size)
        .text_color(colour)
        .into_any_element()
}

/// The name a person knows the AI with the given adapter name by, if it has one:
/// `Claude` for Claude Code and `ChatGPT` for Codex.
pub fn ai_name(adapter: &str) -> Option<&'static str> {
    match adapter {
        "claude" => Some("Claude"),
        "codex" => Some("ChatGPT"),
        _ => None,
    }
}
