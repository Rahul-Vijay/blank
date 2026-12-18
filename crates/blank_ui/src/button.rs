use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px,
};

use crate::TextStyles;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Visual style variant for [`Button`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Filled,
    Text,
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

    /// Uses the plain-text action style.
    pub fn text(self) -> Self {
        self.variant(ButtonVariant::Text)
    }

    /// Disables pointer interaction and applies the disabled style.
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
        let Button {
            id,
            label,
            variant,
            disabled,
            on_click,
        } = self;

        match variant {
            ButtonVariant::Filled => {
                let bg = if disabled { colors.pressed } else { colors.ink };
                let label_color = if disabled {
                    colors.ink_4
                } else {
                    colors.window
                };

                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(32.0))
                    .px(px(12.0))
                    .rounded(px(6.0))
                    .bg(bg)
                    .text_button()
                    .text_color(label_color)
                    .when(!disabled, |this| {
                        this.cursor_pointer()
                            .hover(move |style| style.bg(colors.ink_hover))
                            .active(move |style| style.bg(colors.ink_2))
                            .when_some(on_click, |this, handler| {
                                this.on_click(move |event, window, cx| handler(event, window, cx))
                            })
                    })
                    .child(label)
                    .into_any_element()
            }
            ButtonVariant::Text => {
                let label_color = if disabled { colors.ink_4 } else { colors.ink_3 };

                div()
                    .id(id)
                    .text_body()
                    .text_color(label_color)
                    .when(!disabled, |this| {
                        this.cursor_pointer()
                            .underline()
                            .text_decoration_1()
                            .text_decoration_color(colors.hairline_strong)
                            .hover(move |style| {
                                style
                                    .text_color(colors.ink)
                                    .underline()
                                    .text_decoration_color(colors.ink_3)
                            })
                            .when_some(on_click, |this, handler| {
                                this.on_click(move |event, window, cx| handler(event, window, cx))
                            })
                    })
                    .child(label)
                    .into_any_element()
            }
        }
    }
}
