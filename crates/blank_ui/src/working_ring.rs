use std::time::Duration;

use gpui::{
    App, IntoElement, RenderOnce, Styled, TimedTransformation, Transformation, Window, div,
    prelude::*, px, svg,
};

/// The ring: a 12 px circle 2 px thick with a quarter missing, in the text colour around it.
const RING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M6 1a5 5 0 1 1-5 5" fill="none" stroke="#000" stroke-width="2"/></svg>"##;

/// How long the ring takes to turn once.
const TURN: Duration = Duration::from_millis(900);

/// The size of a [`WorkingRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkingRingSize {
    /// The larger ring, for the bar.
    Large,
    /// The smaller ring, beside a line of text.
    Small,
    /// The smallest ring, 6 px across, for the strip of a placeholder pane.
    Tiny,
}

impl WorkingRingSize {
    /// The ring's width and height in pixels.
    fn px(self) -> f32 {
        match self {
            WorkingRingSize::Large | WorkingRingSize::Small => 12.0,
            WorkingRingSize::Tiny => 6.0,
        }
    }
}

/// A small ring that turns while Blank is busy, in the colour of the text around it.
#[derive(IntoElement)]
pub struct WorkingRing {
    size: WorkingRingSize,
}

impl WorkingRing {
    /// Creates a ring of `size`.
    pub fn new(size: WorkingRingSize) -> Self {
        Self { size }
    }
}

impl RenderOnce for WorkingRing {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let size = self.size.px();
        let color = window.text_style().color;
        div().relative().flex_none().size(px(size)).child(
            svg()
                .data(RING)
                .absolute()
                .top_0()
                .left_0()
                .size(px(size))
                .text_color(color)
                .with_timed_transformation(TimedTransformation::rotation(
                    TURN,
                    Transformation::default(),
                )),
        )
    }
}
