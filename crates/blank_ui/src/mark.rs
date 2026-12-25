use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, Styled, Window, px, svg};

use crate::icons;

/// The small shape at the left of a row. It tells rows apart by shape as well as colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// Prepared, waiting for a person.
    Ring,
    /// Approved.
    Check,
    /// Held.
    Pause,
    /// Needs a look.
    Look,
    /// Could not be applied.
    Fail,
}

#[derive(IntoElement)]
pub struct Mark {
    kind: MarkKind,
    size: f32,
}

impl Mark {
    pub fn new(kind: MarkKind) -> Self {
        Self { kind, size: 12.0 }
    }

    /// Draws the mark at `size` pixels across instead of the usual 12.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Mark {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (bytes, colour) = match self.kind {
            MarkKind::Ring => (icons::CIRCLE_DASHED, colors.wait),
            MarkKind::Check => (icons::CHECK, colors.status_ok),
            MarkKind::Pause => (icons::PAUSE, colors.soft),
            MarkKind::Look => (icons::EYE, colors.status_sent),
            MarkKind::Fail => (icons::CIRCLE_X, colors.bad),
        };

        svg()
            .data(bytes)
            .flex_none()
            .size(px(self.size))
            .text_color(colour)
    }
}
