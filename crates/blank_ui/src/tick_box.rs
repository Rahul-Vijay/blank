use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyBinding,
    Render, SharedString, Window, actions, div, prelude::*, px, svg,
};

use crate::TextStyles;

const CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M2 6.4l2.6 2.6L10 3.4" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

actions!(tick_box, [TickBoxToggle]);

/// Events emitted by a [`TickBox`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickBoxEvent {
    /// A person flipped the box. Carries the new state.
    Changed(bool),
}

/// A yes/no value with an optional label to its right. A GPUI entity: create it with
/// `cx.new(|cx| TickBox::new(cx))`.
pub struct TickBox {
    focus_handle: FocusHandle,
    ticked: bool,
    label: Option<SharedString>,
    disabled: bool,
}

impl TickBox {
    /// Creates an unticked, enabled box with no label.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            ticked: false,
            label: None,
            disabled: false,
        }
    }

    /// Builder: the words shown to the right of the box.
    pub fn with_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Builder: whether the box starts ticked.
    pub fn with_ticked(mut self, ticked: bool) -> Self {
        self.ticked = ticked;
        self
    }

    /// Builder: whether the box is disabled.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.update_tab_stop();
        self
    }

    /// Whether the box is ticked right now.
    pub fn is_ticked(&self) -> bool {
        self.ticked
    }

    /// Shows a new state without telling anyone it was flipped.
    pub fn set_ticked(&mut self, ticked: bool, cx: &mut Context<Self>) {
        self.ticked = ticked;
        cx.notify();
    }

    /// Enables or disables the box. A disabled box is not a tab stop.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.update_tab_stop();
        cx.notify();
    }

    /// Keeps the focus handle out of the tab order while the box is disabled.
    fn update_tab_stop(&mut self) {
        self.focus_handle = self.focus_handle.clone().tab_stop(!self.disabled);
    }

    /// Flips the state and tells the caller.
    fn flip(&mut self, cx: &mut Context<Self>) {
        self.ticked = !self.ticked;
        cx.emit(TickBoxEvent::Changed(self.ticked));
        cx.notify();
    }

    /// Takes a click on the box or its label.
    fn clicked(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.focus_handle.focus(window, cx);
        self.flip(cx);
    }

    /// Flips the box from Space or Enter while it holds the keyboard.
    fn toggle(&mut self, _: &TickBoxToggle, _window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            cx.propagate();
            return;
        }
        self.flip(cx);
    }
}

impl Render for TickBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let enabled = !self.disabled;
        let focused = enabled && self.focus_handle.is_focused(window);
        let group: SharedString = format!("tick-box-{:?}", cx.entity_id()).into();

        let border = if self.disabled {
            colors.hairline
        } else if focused {
            colors.ink
        } else {
            colors.hairline_strong
        };
        let fill = if self.disabled {
            if self.ticked {
                colors.pressed
            } else {
                colors.window
            }
        } else if self.ticked {
            colors.ink
        } else {
            colors.window
        };
        let check_color = if self.disabled {
            colors.ink_4
        } else {
            colors.window
        };

        let mut mark = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(border)
            .bg(fill);
        if enabled && !focused {
            mark = mark.group_hover(group.clone(), move |style| style.border_color(colors.ink_3));
        }
        if self.ticked {
            mark = mark.child(
                svg()
                    .data(CHECK)
                    .flex_none()
                    .size(px(12.0))
                    .text_color(check_color),
            );
        }

        let label_color = if self.disabled {
            colors.ink_4
        } else {
            colors.ink
        };
        let mut root = div()
            .id(("tick-box", cx.entity_id()))
            .group(group)
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_h(px(24.0))
            .key_context("TickBox")
            .when(enabled, |this| this.track_focus(&self.focus_handle))
            .on_action(cx.listener(Self::toggle))
            .child(mark);
        if let Some(label) = &self.label {
            root = root.child(
                div()
                    .text_body()
                    .text_color(label_color)
                    .child(label.clone()),
            );
        }
        if enabled {
            root = root.cursor_pointer().on_click(cx.listener(Self::clicked));
        }
        root
    }
}

impl Focusable for TickBox {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<TickBoxEvent> for TickBox {}

/// Registers the key bindings of the choice controls, in their key contexts. Call once at
/// start-up.
pub fn bind_control_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("space", TickBoxToggle, Some("TickBox")),
        KeyBinding::new("enter", TickBoxToggle, Some("TickBox")),
        KeyBinding::new("up", crate::pick_list::PickListMoveUp, Some("PickList")),
        KeyBinding::new("down", crate::pick_list::PickListMoveDown, Some("PickList")),
        KeyBinding::new(
            "home",
            crate::pick_list::PickListMoveToFirst,
            Some("PickList"),
        ),
        KeyBinding::new(
            "end",
            crate::pick_list::PickListMoveToLast,
            Some("PickList"),
        ),
        KeyBinding::new("enter", crate::pick_list::PickListEnter, Some("PickList")),
        KeyBinding::new(
            "space",
            crate::pick_list::PickListSpace,
            Some("PickList && closed"),
        ),
        KeyBinding::new("escape", crate::pick_list::PickListEscape, Some("PickList")),
    ]);
}
