//! Empty states: what a list or a page shows when it holds nothing.

use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, IntoElement, RenderOnce, SharedString, Window, div,
    prelude::*, px,
};

use crate::{Button, TextStyles};

/// A handler called when the empty state's button is clicked.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// What a list or a page shows when it holds nothing: one line that says what is there,
/// one quiet line that says what to do, and optionally one button.
#[derive(IntoElement)]
pub struct EmptyState {
    id: ElementId,
    title: SharedString,
    hint: Option<SharedString>,
    action: Option<(SharedString, ClickHandler)>,
    centered: bool,
}

impl EmptyState {
    /// Creates an empty state with the line that says what is there.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            hint: None,
            action: None,
            centered: false,
        }
    }

    /// Centres the state in its view, for a whole view that is empty. A pane keeps it at the
    /// start of its top line.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    /// Sets the quiet line that says what to do.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Adds the filled button that offers the thing to do.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Box::new(handler)));
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let EmptyState {
            id,
            title,
            hint,
            action,
            centered,
        } = self;
        let align = if centered {
            div().items_center().justify_center()
        } else {
            div()
                .items_start()
                .justify_start()
                .pt(px(20.0))
                .px(px(26.0))
                .pb(px(22.0))
        };
        let text_align = || {
            if centered {
                div().text_center()
            } else {
                div().text_left()
            }
        };

        align
            .size_full()
            .flex()
            .flex_col()
            .child(
                text_align()
                    .max_w(px(360.0))
                    .text_plan()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.ink)
                    .child(title),
            )
            .when_some(hint, |this, hint| {
                this.child(
                    text_align()
                        .mt(px(2.0))
                        .max_w(px(360.0))
                        .text_body()
                        .text_color(colors.soft)
                        .child(hint),
                )
            })
            .when_some(action, |this, (label, handler)| {
                this.child(
                    div().mt(px(12.0)).child(
                        Button::new((id, "action"), label)
                            .plain()
                            .on_click(move |event, window, cx| handler(event, window, cx)),
                    ),
                )
            })
    }
}
