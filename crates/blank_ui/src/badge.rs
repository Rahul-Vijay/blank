//! Count badges: a small number beside a name.

use blank_theme::ActiveTheme;
use gpui::{App, Empty, FontWeight, IntoElement, RenderOnce, Window, div, prelude::*};

use crate::{TextStyles, ui_font_features};

/// The tone of a [`Badge`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeTone {
    /// A plain count.
    #[default]
    Plain,
    /// Things the AI prepared that wait for a person.
    Prepared,
}

/// A bare count shown beside a name.
#[derive(IntoElement)]
pub struct Badge {
    count: u64,
    tone: BadgeTone,
}

impl Badge {
    /// Creates a plain badge showing `count`. A count of zero shows nothing.
    pub fn new(count: u64) -> Self {
        Self {
            count,
            tone: BadgeTone::Plain,
        }
    }

    /// Sets the badge's tone.
    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self
    }

    /// Uses the tone for things the AI prepared that wait for a person.
    pub fn prepared(self) -> Self {
        self.tone(BadgeTone::Prepared)
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.count == 0 {
            return Empty.into_any_element();
        }

        let colors = cx.theme().colors;
        let (figures, weight) = match self.tone {
            BadgeTone::Plain => (colors.soft, FontWeight::NORMAL),
            BadgeTone::Prepared => (colors.wait, FontWeight::SEMIBOLD),
        };
        let words = if self.count > 99 {
            "99+".to_string()
        } else {
            self.count.to_string()
        };

        div()
            .flex()
            .flex_none()
            .items_center()
            .text_meta()
            .font_weight(weight)
            .font_features(ui_font_features())
            .text_color(figures)
            .whitespace_nowrap()
            .child(words)
            .into_any_element()
    }
}
