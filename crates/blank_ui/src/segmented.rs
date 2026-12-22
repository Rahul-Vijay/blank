use blank_theme::ActiveTheme;
use gpui::{
    ClickEvent, Context, ElementId, EventEmitter, IntoElement, Render, SharedString, Window, div,
    prelude::*, px,
};

use crate::sizes::{CONTROL_HEIGHT, CORNER_CONTROL};
use crate::{PickChoice, TextStyles};

/// Events emitted by a [`Segmented`].
#[derive(Clone, PartialEq, Eq)]
pub enum SegmentedEvent {
    /// A person clicked a word. Carries its key.
    Picked(SharedString),
}

/// A row of words in one box, one of them chosen. A GPUI entity: create it with
/// `cx.new(|cx| Segmented::new(cx).with_choices(choices).with_chosen("month"))`.
pub struct Segmented {
    choices: Vec<PickChoice>,
    selected: Option<SharedString>,
    full: bool,
}

impl Segmented {
    /// Creates an empty segmented control with nothing chosen.
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            choices: Vec::new(),
            selected: None,
            full: false,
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

    /// The key of the chosen word, if one is chosen.
    pub fn chosen(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Gives the control new words.
    pub fn set_choices(&mut self, choices: Vec<PickChoice>, cx: &mut Context<Self>) {
        self.choices = choices;
        cx.notify();
    }

    /// Shows a new chosen word without telling anyone it was picked.
    pub fn set_chosen(&mut self, chosen: Option<SharedString>, cx: &mut Context<Self>) {
        self.selected = chosen;
        cx.notify();
    }

    /// Chooses the word and tells the caller it was clicked.
    fn pick(&mut self, key: SharedString, cx: &mut Context<Self>) {
        self.selected = Some(key.clone());
        cx.emit(SegmentedEvent::Picked(key));
        cx.notify();
    }
}

impl Render for Segmented {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let entity = cx.entity_id();

        div()
            .flex()
            .items_center()
            .h(px(CONTROL_HEIGHT))
            .when(self.full, |this| this.w_full())
            .when(!self.full, |this| this.w_auto().self_start())
            .border_1()
            .border_color(colors.edge)
            .rounded(px(CORNER_CONTROL))
            .overflow_hidden()
            .children(self.choices.iter().enumerate().map(|(index, choice)| {
                let chosen = self.selected.as_deref() == Some(choice.key.as_ref());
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
                    .when(index > 0, |this| {
                        this.border_l_1().border_color(colors.edge)
                    })
                    .text_button()
                    .text_color(if chosen { colors.ink } else { colors.soft })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.pick(key.clone(), cx);
                    }));
                if chosen {
                    word = word.bg(colors.pick);
                } else {
                    word = word.hover(move |style| style.bg(colors.btn_over));
                }
                word.child(choice.label.clone())
            }))
    }
}

impl EventEmitter<SegmentedEvent> for Segmented {}
