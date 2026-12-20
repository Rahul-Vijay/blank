use blank_theme::ActiveTheme;
use gpui::{App, Div, Pixels, Styled, div, px};

use crate::TextStyles;

/// The height of a single-line field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldSize {
    /// A field 40 px high, for a page or a form.
    #[default]
    Regular,
    /// A field 32 px high, for a sheet's field row.
    Compact,
}

impl FieldSize {
    /// The height of a field of this size.
    pub(crate) fn height(self) -> Pixels {
        match self {
            Self::Regular => px(40.0),
            Self::Compact => px(32.0),
        }
    }
}

/// The box a field of the round sits in: radius 6 px, a 1 px border, the raised
/// background, 12 px left and right, body text in ink, and an `ink_3` border while it
/// holds the keyboard.
pub(crate) fn field_frame(cx: &App, focused: bool, disabled: bool) -> Div {
    let colors = cx.theme().colors;
    div()
        .flex()
        .items_center()
        .px(px(12.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(if focused {
            colors.ink_3
        } else {
            colors.hairline
        })
        .bg(colors.raised)
        .overflow_hidden()
        .text_body()
        .text_color(if disabled { colors.ink_4 } else { colors.ink })
}

/// Registers the key bindings of the round's fields. Call once at start-up.
pub fn bind_field_keys(cx: &mut App) {
    crate::number_field::bind_number_field_keys(cx);
    crate::long_text::bind_long_text_keys(cx);
    crate::date_picker::bind_date_picker_keys(cx);
}
