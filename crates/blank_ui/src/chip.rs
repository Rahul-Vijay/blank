use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

use crate::TextStyles;
use crate::sizes::CORNER_MARK;

/// The colour tone of a [`Chip`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipTone {
    /// Quiet neutral words.
    Plain,
    /// A good state.
    Good,
    /// A state that needs attention.
    Warn,
    /// A failed or late state.
    Bad,
    /// Words prepared by the AI.
    Ai,
}

/// A small status mark: a square in the tone's colour and a quiet word. It is only shown,
/// never clicked.
#[derive(IntoElement)]
pub struct Chip {
    label: SharedString,
    tone: ChipTone,
}

impl Chip {
    /// Creates a chip with the given words and tone.
    pub fn new(label: impl Into<SharedString>, tone: ChipTone) -> Self {
        Self {
            label: label.into(),
            tone,
        }
    }
}

impl RenderOnce for Chip {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (square, words) = match self.tone {
            ChipTone::Plain => (colors.status_new, colors.ink),
            ChipTone::Good => (colors.status_ok, colors.ink),
            ChipTone::Warn => (colors.status_sent, colors.ink),
            ChipTone::Bad => (colors.status_late, colors.ink),
            ChipTone::Ai => (colors.wait_mark, colors.wait),
        };

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.0))
            .min_w_0()
            .text_body()
            .text_color(words)
            .child(
                div()
                    .flex_none()
                    .size(px(7.0))
                    .rounded(px(CORNER_MARK))
                    .bg(square),
            )
            .child(div().min_w_0().truncate().child(self.label))
    }
}
