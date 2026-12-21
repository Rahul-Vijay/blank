//! Blank's logo: the lowercase lockup with the pencil-blue cell.

use blank_theme::ActiveTheme;
use gpui::{App, IntoElement, RenderOnce, Window, div, prelude::*, px, svg};

/// The height of the logo in pixels.
const HEIGHT: f32 = 30.0;

/// The width of the logo in pixels, kept to the kit's proportions.
const WIDTH: f32 = HEIGHT * 323.23 / 83.145;

/// Everything in the lockup but the pencil cell, drawn in the theme's ink.
const REST: &[u8] = include_bytes!("../assets/brand/blank-lockup-lowercase-rest.svg");

/// The pencil cell at the top of the stem, drawn in the theme's pencil colour.
const PENCIL: &[u8] = include_bytes!("../assets/brand/blank-lockup-lowercase-pencil.svg");

/// The lowercase Blank lockup, 30 px high, in the theme's ink and pencil colours.
#[derive(IntoElement)]
pub struct Logo;

impl Default for Logo {
    fn default() -> Self {
        Self::new()
    }
}

impl Logo {
    /// Creates the logo.
    pub fn new() -> Self {
        Self
    }
}

impl RenderOnce for Logo {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;

        div()
            .relative()
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .child(
                svg()
                    .data(REST)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(WIDTH))
                    .h(px(HEIGHT))
                    .text_color(colors.ink),
            )
            .child(
                svg()
                    .data(PENCIL)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(WIDTH))
                    .h(px(HEIGHT))
                    .text_color(colors.pencil),
            )
    }
}
