use std::time::Duration;

use blank_theme::ActiveTheme;
use gpui::{
    App, IntoElement, RenderOnce, Styled, TimedTransformation, Transformation, Window, div,
    prelude::*, px, svg,
};

/// The track of the 14 px ring: a full circle.
const TRACK_LARGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14"><circle cx="7" cy="7" r="5.25" fill="none" stroke="#000" stroke-width="1.5"/></svg>"##;
/// The arc of the 14 px ring: a quarter circle from 12 o'clock to 3 o'clock.
const ARC_LARGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14"><path d="M7 1.75a5.25 5.25 0 0 1 5.25 5.25" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round"/></svg>"##;
/// The track of the 12 px ring: a full circle.
const TRACK_SMALL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><circle cx="6" cy="6" r="4.25" fill="none" stroke="#000" stroke-width="1.5"/></svg>"##;
/// The arc of the 12 px ring: a quarter circle from 12 o'clock to 3 o'clock.
const ARC_SMALL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M6 1.75a4.25 4.25 0 0 1 4.25 4.25" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round"/></svg>"##;

/// How long the ring takes to turn once.
const TURN: Duration = Duration::from_millis(900);

/// The size of a [`WorkingRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkingRingSize {
    /// 14 px across, for the bar.
    Large,
    /// 12 px across, beside a line of text.
    Small,
}

/// A small ring that turns while Blank is busy, with a quarter arc from 12 o'clock to
/// 3 o'clock when it stands at its start.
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (box_size, track, arc) = match self.size {
            WorkingRingSize::Large => (14.0, TRACK_LARGE, ARC_LARGE),
            WorkingRingSize::Small => (12.0, TRACK_SMALL, ARC_SMALL),
        };

        div()
            .relative()
            .flex_none()
            .size(px(box_size))
            .child(
                svg()
                    .data(track)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(px(box_size))
                    .text_color(colors.hairline_strong),
            )
            .child(
                svg()
                    .data(arc)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(px(box_size))
                    .text_color(colors.pencil)
                    .with_timed_transformation(TimedTransformation::rotation(
                        TURN,
                        Transformation::default(),
                    )),
            )
    }
}
