//! Blank's logo: the lowercase lockup with the pencil-blue cell.

use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, Window, div, prelude::*, px, svg};

/// The height of the logo in pixels by default.
const DEFAULT_HEIGHT: f32 = 30.0;

/// The kit's height in its own units, used to keep the lockup's proportions.
const KIT_HEIGHT: f32 = 83.145;

/// The kit's width in its own units, used to keep the lockup's proportions.
const KIT_WIDTH: f32 = 323.23;

/// Everything in the lockup but the pencil cell, drawn in the theme's ink.
const REST: &[u8] = include_bytes!("../assets/brand/blank-lockup-lowercase-rest.svg");

/// The pencil cell at the top of the stem, drawn in the theme's pencil colour.
const PENCIL: &[u8] = include_bytes!("../assets/brand/blank-lockup-lowercase-pencil.svg");

/// The lowercase Blank lockup, 30 px high by default, in the theme's ink and pencil colours.
#[derive(IntoElement)]
pub struct Logo {
    height: f32,
}

impl Default for Logo {
    fn default() -> Self {
        Self::new()
    }
}

impl Logo {
    /// Creates the logo at its default height of 30 px.
    pub fn new() -> Self {
        Self {
            height: DEFAULT_HEIGHT,
        }
    }

    /// Sets the height of the logo in pixels. The allowed heights are multiples of 6 so
    /// that every cell of the mark is a whole number of pixels; the lockup keeps its
    /// proportions.
    pub fn height(mut self, height: f32) -> Self {
        debug_assert!(
            height > 0.0 && height % 6.0 == 0.0,
            "the logo's height must be a positive multiple of 6"
        );
        self.height = height;
        self
    }
}

impl RenderOnce for Logo {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let height = self.height;
        let width = height * KIT_WIDTH / KIT_HEIGHT;

        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .child(
                svg()
                    .data(REST)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(width))
                    .h(px(height))
                    .text_color(colors.ink),
            )
            .child(
                svg()
                    .data(PENCIL)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(width))
                    .h(px(height))
                    .text_color(colors.pencil),
            )
    }
}
