use blank_theme::ActiveTheme;
use gpui::{
    AnyElement, App, FontWeight, IntoElement, RenderOnce, SharedString, Window, WindowControlArea,
    div, prelude::*, px,
};

/// Default custom title bar height.
pub const TITLE_BAR_HEIGHT: f32 = 38.0;

/// Horizontal inset reserved for macOS traffic lights.
const MACOS_TRAFFIC_LIGHT_INSET: f32 = 76.0;

/// A cross-platform window title bar with a draggable region and trailing slot.
#[derive(IntoElement)]
pub struct TitleBar {
    title: SharedString,
    trailing: Vec<AnyElement>,
}

impl TitleBar {
    /// Creates a new title bar with the given window title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            trailing: Vec::new(),
        }
    }

    /// Appends a trailing interactive element (e.g., action buttons) on the right side.
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing.push(element.into_any_element());
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let leading_inset = if cfg!(target_os = "macos") {
            px(MACOS_TRAFFIC_LIGHT_INSET)
        } else {
            px(14.0)
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(TITLE_BAR_HEIGHT))
            .bg(colors.surface)
            .border_b_1()
            .border_color(colors.border_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .h_full()
                    .pl(leading_inset)
                    .pr_3()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text)
                            .child(self.title),
                    ),
            )
            .when(!self.trailing.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .pr_3()
                        .children(self.trailing),
                )
            })
    }
}
