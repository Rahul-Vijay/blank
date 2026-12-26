use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, Context, ElementId, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, Render, SharedString, Window, div, prelude::*, px, svg,
};

use crate::sizes::{CONTROL_HEIGHT, CORNER_CONTROL};
use crate::{PickChoice, TextStyles, TooltipExt};

/// Events emitted by a [`Segmented`].
#[derive(Clone, PartialEq, Eq)]
pub enum SegmentedEvent {
    /// A person clicked a word. Carries its key.
    Picked(SharedString),
}

/// A row of words in one box, one of them chosen. A GPUI entity: create it with
/// `cx.new(|cx| Segmented::new(cx).with_choices(choices).with_chosen("month"))`.
pub struct Segmented {
    focus_handle: FocusHandle,
    choices: Vec<PickChoice>,
    selected: Option<SharedString>,
    full: bool,
    small: bool,
    /// The icons in front of choices' words, by choice key.
    icons: Vec<(SharedString, &'static [u8])>,
    /// Whether the choices show only their icons, with their words as tooltips.
    icon_only: bool,
}

impl Segmented {
    /// Creates an empty segmented control with nothing chosen.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            choices: Vec::new(),
            selected: None,
            full: false,
            small: false,
            icons: Vec::new(),
            icon_only: false,
        }
    }

    /// Builder: the words shown in the row.
    pub fn with_choices(mut self, choices: Vec<PickChoice>) -> Self {
        self.choices = choices;
        self
    }

    /// Builder: the key of the chosen word.
    pub fn with_chosen(mut self, key: impl Into<SharedString>) -> Self {
        self.selected = Some(key.into());
        self
    }

    /// Builder: fills the width it is given, with the words taking equal shares.
    pub fn full(mut self) -> Self {
        self.full = true;
        self
    }

    /// Builder: makes the control smaller, 24 px high with meta text.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Builder: puts an icon in front of the word of the choice with `key`.
    pub fn with_icon(mut self, key: impl Into<SharedString>, icon: &'static [u8]) -> Self {
        let key = key.into();
        self.icons.retain(|(known, _)| known != &key);
        self.icons.push((key, icon));
        self
    }

    /// Builder: shows only the icons, with each choice's word in a tooltip.
    pub fn icon_only(mut self, icon_only: bool) -> Self {
        self.icon_only = icon_only;
        self
    }

    /// Shows or hides the words, showing only the icons and their tooltips.
    pub fn set_icon_only(&mut self, icon_only: bool, cx: &mut Context<Self>) {
        if self.icon_only != icon_only {
            self.icon_only = icon_only;
            cx.notify();
        }
    }

    /// The key of the chosen word, if one is chosen.
    pub fn chosen(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Gives the control new words.
    pub fn set_choices(&mut self, choices: Vec<PickChoice>, cx: &mut Context<Self>) {
        if self.choices != choices {
            self.choices = choices;
            cx.notify();
        }
    }

    /// Shows a new chosen word without telling anyone it was picked.
    pub fn set_chosen(&mut self, chosen: Option<SharedString>, cx: &mut Context<Self>) {
        if self.selected != chosen {
            self.selected = chosen;
            cx.notify();
        }
    }

    /// Chooses the word and tells the caller it was clicked.
    fn pick(&mut self, key: SharedString, cx: &mut Context<Self>) {
        self.selected = Some(key.clone());
        cx.emit(SegmentedEvent::Picked(key));
        cx.notify();
    }

    /// Moves the choice one word left or right and tells the caller when it changes.
    fn move_choice(&mut self, left: bool, cx: &mut Context<Self>) {
        if self.choices.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|key| self.choices.iter().position(|choice| &choice.key == key));
        let next = match (current, left) {
            (Some(index), true) => index.saturating_sub(1),
            (Some(index), false) => (index + 1).min(self.choices.len() - 1),
            (None, true) => self.choices.len() - 1,
            (None, false) => 0,
        };
        if current == Some(next) {
            return;
        }
        let key = self.choices[next].key.clone();
        self.pick(key, cx);
    }

    /// Left and right move the choice while the control holds the keyboard.
    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let left = match key {
            "left" => true,
            "right" => false,
            _ => return,
        };
        let modifiers = &event.keystroke.modifiers;
        if modifiers.platform || modifiers.control || modifiers.alt {
            return;
        }
        self.move_choice(left, cx);
        cx.stop_propagation();
    }
}

impl Render for Segmented {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let entity = cx.entity_id();
        let focused = self.focus_handle.is_focused(window);
        let small = self.small;

        let track = div()
            .flex()
            .items_center()
            .h(px(if small { 24.0 } else { CONTROL_HEIGHT }))
            .when(self.full, |this| this.w_full())
            .when(!self.full, |this| this.w_auto())
            .border_1()
            .border_color(colors.edge)
            .rounded(px(CORNER_CONTROL))
            .overflow_hidden()
            .children(self.choices.iter().enumerate().map(|(index, choice)| {
                let chosen = self.selected.as_deref() == Some(choice.key.as_ref());
                let color = if chosen { colors.ink } else { colors.soft };
                let icon = self
                    .icons
                    .iter()
                    .find(|(key, _)| key == &choice.key)
                    .map(|(_, icon)| *icon);
                let show_word = !(self.icon_only && icon.is_some());
                let key = choice.key.clone();
                let mut word = div()
                    .id(ElementId::from((
                        ElementId::from(("segmented", entity)),
                        index.to_string(),
                    )))
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .when(self.full, |this| this.flex_1().px(px(0.0)))
                    .when(!self.full, |this| this.flex_none().px(px(11.0)))
                    .when(icon.is_some(), |this| this.gap(px(6.0)))
                    .when(index > 0, |this| {
                        this.border_l_1().border_color(colors.edge)
                    })
                    .when(small, |this| this.text_meta())
                    .when(!small, |this| this.text_button())
                    .text_color(color)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.focus_handle.focus(window, cx);
                        this.pick(key.clone(), cx);
                    }));
                if let Some(icon) = icon {
                    word = word.child(
                        svg()
                            .data(icon)
                            .flex_none()
                            .size(px(14.0))
                            .text_color(color),
                    );
                }
                if show_word {
                    word = word.child(choice.label.clone());
                } else if !choice.label.is_empty() {
                    word = word.with_tooltip(choice.label.clone());
                }
                if chosen {
                    word = word.bg(colors.pick);
                } else {
                    word = word.hover(move |style| style.bg(colors.btn_over));
                }
                word
            }));

        let mut root = div()
            .id(("segmented", entity))
            .relative()
            .flex()
            .items_center()
            .when(self.full, |this| this.w_full())
            .when(!self.full, |this| this.w_auto().self_start())
            .key_context("Segmented")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .child(track);
        if focused {
            root = root.child(
                div()
                    .absolute()
                    .top(px(-4.0))
                    .left(px(-4.0))
                    .right(px(-4.0))
                    .bottom(px(-4.0))
                    .rounded(px(CORNER_CONTROL + 4.0))
                    .border_2()
                    .border_color(colors.focus),
            );
        }
        root
    }
}

impl Focusable for Segmented {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<SegmentedEvent> for Segmented {}
