use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, WindowControlArea,
    div, prelude::*, px,
};

use crate::TextStyles;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Height of the top bar.
const TOP_BAR_HEIGHT: f32 = 44.0;

/// Horizontal inset reserved for macOS traffic lights.
const MACOS_INSET: f32 = 88.0;

/// The top bar: a draggable strip holding the workspace's view marks.
#[derive(IntoElement, Default)]
pub struct TopBar {
    marks: Vec<TopBarMark>,
}

impl TopBar {
    /// Creates an empty top bar.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a clickable mark to the bar.
    pub fn mark(mut self, mark: TopBarMark) -> Self {
        self.marks.push(mark);
        self
    }
}

impl RenderOnce for TopBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let leading_inset = if cfg!(target_os = "macos") {
            px(MACOS_INSET)
        } else {
            px(16.0)
        };

        div()
            .flex()
            .flex_row()
            .items_stretch()
            .w_full()
            .h(px(TOP_BAR_HEIGHT))
            .bg(colors.window)
            .border_b_1()
            .border_color(colors.hairline)
            .pl(leading_inset)
            .pr(px(24.0))
            .window_control_area(WindowControlArea::Drag)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .gap(px(4.0))
                    .h_full()
                    .children(self.marks),
            )
    }
}

/// One clickable view mark in the [`TopBar`].
#[derive(IntoElement)]
pub struct TopBarMark {
    id: ElementId,
    label: SharedString,
    count: Option<SharedString>,
    pencil_count: bool,
    active: bool,
    on_click: Option<ClickHandler>,
}

impl TopBarMark {
    /// Creates a new mark with an element ID and label.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            count: None,
            pencil_count: false,
            active: false,
            on_click: None,
        }
    }

    /// The small number after the name.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// Draws the count in the pencil colour.
    pub fn pencil_count(mut self) -> Self {
        self.pencil_count = true;
        self
    }

    /// Marks the view that is open.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Registers a click handler for the mark.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for TopBarMark {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let TopBarMark {
            id,
            label,
            count,
            pencil_count,
            active,
            on_click,
        } = self;
        let text_color = if active { colors.ink } else { colors.ink_3 };
        let count_color = if pencil_count {
            colors.pencil
        } else {
            colors.ink_3
        };

        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .h_full()
            .text_strong()
            .text_color(text_color)
            .cursor_pointer()
            .hover(move |style| style.text_color(colors.ink))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(label)
            .when_some(count, |this, count| {
                this.child(div().text_meta().text_color(count_color).child(count))
            })
            .when(active, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(10.0))
                        .right(px(10.0))
                        .bottom(px(-1.0))
                        .h(px(2.0))
                        .bg(colors.ink),
                )
            })
    }
}
