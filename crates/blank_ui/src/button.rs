use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, IntoElement, RenderOnce, SharedString, Window, div,
    prelude::*, px,
};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Visual style variant for [`Button`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    #[default]
    Secondary,
    Ghost,
}

/// A themed clickable button component.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    /// Creates a new button with an element ID and text label.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::default(),
            disabled: false,
            on_click: None,
        }
    }

    /// Sets the visual variant.
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Uses the primary ink button style.
    pub fn primary(self) -> Self {
        self.variant(ButtonVariant::Primary)
    }

    /// Uses the subtle ghost button style.
    pub fn ghost(self) -> Self {
        self.variant(ButtonVariant::Ghost)
    }

    /// Disables pointer interaction and dims the button.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Registers a click handler for the button.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;

        let (bg, hover_bg, active_bg, border_color, text_color) = match self.variant {
            ButtonVariant::Primary => (
                colors.ink,
                colors.ink_hover,
                colors.ink_2,
                colors.ink,
                colors.window,
            ),
            ButtonVariant::Secondary => (
                colors.raised,
                colors.raised,
                colors.pressed,
                colors.hairline_strong,
                colors.ink,
            ),
            ButtonVariant::Ghost => (
                gpui::transparent_black(),
                colors.raised,
                colors.pressed,
                gpui::transparent_black(),
                colors.ink_3,
            ),
        };

        div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .h(px(30.0))
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(border_color)
            .bg(bg)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_color)
            .when(self.disabled, |this| this.opacity(0.5))
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .active(move |style| style.bg(active_bg))
                    .when_some(self.on_click, |this, handler| {
                        this.on_click(move |event, window, cx| handler(event, window, cx))
                    })
            })
            .child(self.label)
    }
}
