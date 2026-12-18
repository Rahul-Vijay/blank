use blank_theme::ActiveTheme;
use blank_ui::{KeyHint, TextInput, TextInputEvent, field_box};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Subscription,
    Window, div, prelude::*, px,
};

const BAR_HEIGHT: f32 = 56.0;

const PLACEHOLDER: &str = "Type what you want changed, or paste an email, a note or a CSV";

/// What the bar tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarEvent {
    /// Enter was pressed. Carries the text exactly as typed or pasted.
    Sent(String),
}

/// The one text line at the bottom of every window.
pub struct Bar {
    field: Entity<TextInput>,
    focus_handle: FocusHandle,
    _subscription: Subscription,
}

impl Bar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| TextInput::new(cx).with_placeholder(PLACEHOLDER));
        let subscription = cx.subscribe(&field, |_this, _, event, cx| match event {
            TextInputEvent::Changed => cx.notify(),
            TextInputEvent::Submitted(text) => cx.emit(BarEvent::Sent(text.clone())),
        });

        Self {
            field,
            focus_handle: cx.focus_handle(),
            _subscription: subscription,
        }
    }

    /// Replaces the text in the field.
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.set_text(text, cx));
    }

    /// Puts the caret in the field.
    pub fn focus_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.focus_handle(cx).focus(window, cx);
    }
}

impl EventEmitter<BarEvent> for Bar {}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let typing =
            self.field.focus_handle(cx).is_focused(window) && !self.field.read(cx).is_empty();

        let mut box_element = field_box(cx).flex_1().min_w_0();
        if typing {
            box_element = box_element.border_color(colors.ink_3);
        }
        box_element = box_element.child(self.field.clone());
        if typing {
            box_element = box_element.child(KeyHint::new("Enter"));
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .track_focus(&self.focus_handle)
            .w_full()
            .h(px(BAR_HEIGHT))
            .bg(colors.window)
            .border_t_1()
            .border_color(colors.hairline)
            .px(px(24.0))
            .child(box_element)
    }
}
