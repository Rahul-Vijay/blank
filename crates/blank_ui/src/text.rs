use gpui::{FontWeight, Styled, px};

/// Text style helpers for the v0 type scale.
pub trait TextStyles: Styled + Sized {
    /// First-run titles: 24 px, 30 px line height, semibold.
    fn text_hello(self) -> Self {
        self.text_size(px(24.0))
            .line_height(px(30.0))
            .font_weight(FontWeight::SEMIBOLD)
    }

    /// View and sheet titles: 20 px, 26 px line height, semibold.
    fn text_title(self) -> Self {
        self.text_size(px(20.0))
            .line_height(px(26.0))
            .font_weight(FontWeight::SEMIBOLD)
    }

    /// Names, top-bar names, amounts: 14 px, 20 px line height, medium.
    fn text_strong(self) -> Self {
        self.text_size(px(14.0))
            .line_height(px(20.0))
            .font_weight(FontWeight::MEDIUM)
    }

    /// Body text and quoted words: 14 px, 20 px line height, regular.
    fn text_body(self) -> Self {
        self.text_size(px(14.0))
            .line_height(px(20.0))
            .font_weight(FontWeight::NORMAL)
    }

    /// Button labels: 14 px, 20 px line height, semibold.
    fn text_button(self) -> Self {
        self.text_size(px(14.0))
            .line_height(px(20.0))
            .font_weight(FontWeight::SEMIBOLD)
    }

    /// Meta lines, column names, counts: 12 px, 16 px line height, regular.
    fn text_meta(self) -> Self {
        self.text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::NORMAL)
    }
}

impl<T: Styled> TextStyles for T {}
