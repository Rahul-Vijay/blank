use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

use crate::TextStyles;

/// A small keycap label shown beside text, such as `Enter` or `Esc`.
#[derive(IntoElement)]
pub struct KeyHint {
    label: SharedString,
}

impl KeyHint {
    /// Creates a new key hint with the given label.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl RenderOnce for KeyHint {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;

        div()
            .flex()
            .flex_none()
            .items_center()
            .whitespace_nowrap()
            .py(px(1.0))
            .px(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(colors.hairline_strong)
            .text_meta()
            .text_color(colors.ink_3)
            .child(self.label)
    }
}
