use blank_theme::ActiveTheme;
use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px,
};

use crate::TextStyles;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The tone of a [`NumberTile`]'s quiet note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TileTone {
    /// Neutral quiet text.
    #[default]
    Plain,
    /// A note about something good.
    Good,
    /// A note about something that needs a look.
    Bad,
    /// A note about something waiting for a yes.
    Wait,
}

/// One figure with a label, and optionally a quiet note under it.
#[derive(IntoElement)]
pub struct NumberTile {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
    tone: TileTone,
    on_click: Option<ClickHandler>,
}

impl NumberTile {
    /// Creates a tile with a label and a figure written ready to read.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            note: None,
            tone: TileTone::Plain,
            on_click: None,
        }
    }

    /// Adds a quiet note under the figure.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Sets the tone that colours the note.
    pub fn tone(mut self, tone: TileTone) -> Self {
        self.tone = tone;
        self
    }

    /// Makes the tile a tab stop that can be clicked with the pointer, Enter or Space.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for NumberTile {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let NumberTile {
            id,
            label,
            value,
            note,
            tone,
            on_click,
        } = self;
        let note_color = match tone {
            TileTone::Plain | TileTone::Good => colors.soft,
            TileTone::Bad => colors.bad,
            TileTone::Wait => colors.wait,
        };

        let tile = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_meta()
                    .line_height(px(17.0))
                    .text_color(colors.soft)
                    .child(label),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_figure()
                    .text_color(colors.ink)
                    .child(value),
            )
            .when_some(note, |this, note| {
                this.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_meta()
                        .line_height(px(17.0))
                        .text_color(note_color)
                        .child(note),
                )
            });

        if let Some(handler) = on_click {
            tile.id(id)
                .focusable()
                .tab_stop(true)
                .cursor_pointer()
                .rounded(px(6.0))
                .hover(move |style| style.bg(colors.hover))
                .focus(move |style| style.bg(colors.pick))
                .on_click(move |event, window, cx| handler(event, window, cx))
                .into_any_element()
        } else {
            tile.into_any_element()
        }
    }
}
