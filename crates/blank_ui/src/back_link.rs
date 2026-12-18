use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px,
    svg,
};

use crate::TextStyles;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

const ARROW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M10.5 6h-9M5 2.2L1.2 6 5 9.8" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// The link at the top of a sheet: an arrow and the name of the place it returns to.
#[derive(IntoElement)]
pub struct BackLink {
    id: ElementId,
    label: SharedString,
    on_click: Option<ClickHandler>,
}

impl BackLink {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on_click: None,
        }
    }

    /// Registers a click handler for the link.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for BackLink {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let BackLink {
            id,
            label,
            on_click,
        } = self;

        div()
            .id(id)
            .group("back-link")
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_color(colors.ink_3)
            .cursor_pointer()
            .hover(move |style| style.text_color(colors.ink))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(
                svg()
                    .data(ARROW)
                    .flex_none()
                    .size(px(12.0))
                    .text_color(colors.ink_3)
                    .group_hover("back-link", move |style| style.text_color(colors.ink)),
            )
            .child(div().min_w_0().truncate().text_body().child(label))
    }
}
