use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

use crate::TextStyles;

/// The header at the top of a view: its title in large type.
#[derive(IntoElement)]
pub struct ViewHeader {
    title: SharedString,
}

impl ViewHeader {
    /// Creates a new view header with the given title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
        }
    }
}

impl RenderOnce for ViewHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;

        div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(20.0))
            .pt(px(20.0))
            .pl(px(24.0))
            .pr(px(24.0))
            .pb(px(12.0))
            .child(
                div()
                    .text_title()
                    .text_color(colors.ink)
                    .whitespace_nowrap()
                    .child(self.title),
            )
    }
}
