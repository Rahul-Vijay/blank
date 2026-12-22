use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, Styled, Window, px, svg};

const RING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><circle cx="6" cy="6" r="4.25" fill="none" stroke="#000" stroke-width="1.5"/></svg>"##;
const CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M2 6.4l2.6 2.6L10 3.4" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const PAUSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M4 2.5v7M8 2.5v7" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round"/></svg>"##;
const LOOK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M6 1.2l4.8 4.8L6 10.8 1.2 6z" fill="#000"/></svg>"##;
const FAIL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round"/></svg>"##;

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
            MarkKind::Ring => (RING, colors.wait),
            MarkKind::Check => (CHECK, colors.status_ok),
            MarkKind::Pause => (PAUSE, colors.soft),
            MarkKind::Look => (LOOK, colors.status_sent),
            MarkKind::Fail => (FAIL, colors.bad),
        };

        svg()
            .data(bytes)
            .flex_none()
            .size(px(self.size))
            .text_color(colour)
    }
}
