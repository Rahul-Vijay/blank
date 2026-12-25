use std::time::Duration;

use gpui::{
    App, IntoElement, RenderOnce, Styled, TimedTransformation, Transformation, Window, div,
    prelude::*, px, svg,
};

use crate::icons;

/// How long the ring takes to turn once.
const TURN: Duration = Duration::from_millis(900);

/// The size of a [`WorkingRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkingRingSize {
    /// The larger ring, for the bar.
    Large,
    /// The smaller ring, beside a line of text.
    Small,
}

impl WorkingRingSize {
    /// The ring's width and height in pixels.
    fn px(self) -> f32 {
        match self {
            WorkingRingSize::Large | WorkingRingSize::Small => 12.0,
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
        // Lucide's 24 grid leaves a pixel of padding around the ring, so draw it 2 px larger
        // inside the same 12 px box to keep the old ring's size.
        div().relative().flex_none().size(px(size)).child(
            svg()
                .data(icons::LOADER_CIRCLE)
                .absolute()
                .top(px(-1.0))
                .left(px(-1.0))
                .size(px(size + 2.0))
                .text_color(color)
                .with_timed_transformation(TimedTransformation::rotation(
                    TURN,
                    Transformation::default(),
                )),
        )
    }
}
