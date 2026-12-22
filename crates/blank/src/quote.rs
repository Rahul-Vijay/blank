use blank_core::QuotePiece;
use blank_theme::ActiveTheme;
use blank_ui::TextStyles;
use gpui::{App, Div, HighlightStyle, StyledText, UnderlineStyle, div, prelude::*, px};

/// Quoted words with the pieces Blank picked out underlined.
pub fn quoted(pieces: &[QuotePiece], cx: &App) -> Div {
    let colors = cx.theme().colors;
    let mut text = String::new();
    let mut highlights = Vec::new();
    for piece in pieces {
        let start = text.len();
        text.push_str(&piece.text);
        if piece.marked {
            highlights.push((
                start..text.len(),
                HighlightStyle {
                    color: Some(colors.ink),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(colors.wait_line),
                        wavy: false,
                    }),
                    ..Default::default()
                },
            ));
        }
    }
    div()
        .text_body()
        .text_color(colors.ink)
        .child(StyledText::new(text).with_highlights(highlights))
}
