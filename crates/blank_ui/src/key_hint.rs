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
            .p(px(2.0))
            .rounded(px(4.0))
            .bg(colors.tag)
            .text_meta()
            .text_color(colors.on_main)
            .child(
                div()
                    .px(px(5.0))
                    .rounded(px(2.0))
                    .bg(colors.key)
                    .child(self.label),
            )
    }
}
