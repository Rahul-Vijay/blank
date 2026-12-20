//! A stand-in for a board block on a page.

use blank_core::Block;
use blank_theme::ActiveTheme;
use blank_ui::TextStyles;
use gpui::{App, IntoElement, div, prelude::*, px};

/// Draws a board block, filling the room it is given. For now it shows the block's title
/// and a quiet line saying that the block is not shown yet.
pub fn board_block(block: &Block, cx: &mut App) -> impl IntoElement {
    let colors = cx.theme().colors;
    let title = match block {
        Block::Board { title, .. } => title.clone(),
        _ => String::new(),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(div().text_strong().text_color(colors.ink).child(title))
        .child(
            div()
                .mt(px(4.0))
                .text_body()
                .text_color(colors.ink_3)
                .child("This block is not shown yet."),
        )
}
