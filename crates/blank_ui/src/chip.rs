use blank_theme::ActiveTheme;
use gpui::{App, FontWeight, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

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

/// A small pill for a status word. It is only shown, never clicked.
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
        let (words, background) = match self.tone {
            ChipTone::Plain => (colors.ink_2, colors.pressed),
            ChipTone::Good => (colors.emerald, colors.emerald.opacity(0.12)),
            ChipTone::Warn => (colors.amber, colors.amber.opacity(0.12)),
            ChipTone::Bad => (colors.red, colors.red.opacity(0.12)),
            ChipTone::Ai => (colors.pencil, colors.pencil_wash),
        };

        div()
            .flex()
            .items_center()
            .min_w_0()
            .h(px(20.0))
            .px(px(8.0))
            .rounded(px(10.0))
            .overflow_hidden()
            .bg(background)
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(words)
            .child(div().min_w_0().truncate().child(self.label))
    }
}
