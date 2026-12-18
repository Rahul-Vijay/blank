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

    /// Uses the primary accent button style.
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
                colors.accent,
                colors.accent_hover,
                colors.accent_active,
                colors.accent,
                colors.accent_text,
            ),
            ButtonVariant::Secondary => (
                colors.surface_elevated,
                colors.element_hover,
                colors.element_active,
                colors.border,
                colors.text,
            ),
            ButtonVariant::Ghost => (
                gpui::transparent_black(),
                colors.element_hover,
                colors.element_active,
                gpui::transparent_black(),
                colors.text_muted,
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

#[cfg(test)]
mod tests {
    use super::*;
    use blank_theme::Theme;
    use gpui::{Context, Render, TestAppContext, VisualTestContext};

    struct ButtonHost;

    impl Render for ButtonHost {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(Button::new("primary-btn", "Continue").primary())
                .child(Button::new("ghost-btn", "Cancel").ghost())
                .child(Button::new("disabled-btn", "Disabled").disabled(true))
        }
    }

    #[gpui::test]
    async fn renders_all_button_variants(cx: &mut TestAppContext) {
        cx.update(Theme::init);
        let window = cx
            .update(|cx| cx.open_window(Default::default(), |_, cx| cx.new(|_| ButtonHost)))
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.refresh().unwrap();
    }
}
