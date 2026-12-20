//! Semantic design tokens and Light/Dark theme state for `blank`.

use gpui::{App, Global, Hsla, WindowAppearance, rgb};

/// Active visual theme mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

/// Semantic color tokens used across all `blank` UI surfaces and components.
#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    /// Window background.
    pub window: Hsla,
    /// Hovered or opened row, input field.
    pub raised: Hsla,
    /// Pressed or selected row, disabled button.
    pub pressed: Hsla,
    /// 1 px lines between rows.
    pub hairline: Hsla,
    /// Stronger line: quote bar, key outline.
    pub hairline_strong: Hsla,
    /// Main text, anything a person has approved, the button fill.
    pub ink: Hsla,
    /// The button under the pointer.
    pub ink_hover: Hsla,
    /// Secondary text, the button while pressed.
    pub ink_2: Hsla,
    /// Quiet text: labels, meta, column names.
    pub ink_3: Hsla,
    /// Disabled text only.
    pub ink_4: Hsla,
    /// Anything the AI prepared that nobody has approved yet.
    pub pencil: Hsla,
    /// Dashed line under an AI-prepared value.
    pub pencil_line: Hsla,
    /// Background behind an AI-prepared summary line.
    pub pencil_wash: Hsla,
    /// The approved mark.
    pub emerald: Hsla,
    /// Needs a look.
    pub amber: Hsla,
    /// Failed.
    pub red: Hsla,
    /// First chart series colour.
    pub chart_1: Hsla,
    /// Second chart series colour.
    pub chart_2: Hsla,
    /// Third chart series colour.
    pub chart_3: Hsla,
    /// Fourth chart series colour.
    pub chart_4: Hsla,
    /// Fifth chart series colour.
    pub chart_5: Hsla,
    /// Sixth chart series colour.
    pub chart_6: Hsla,
}

impl ThemeColors {
    /// Dark theme semantic palette.
    pub fn dark() -> Self {
        Self {
            window: rgb(0x090c0b).into(),
            raised: rgb(0x121614).into(),
            pressed: rgb(0x1b1f1d).into(),
            hairline: rgb(0x222725).into(),
            hairline_strong: rgb(0x383f3c).into(),
            ink: rgb(0xeef1f0).into(),
            ink_hover: rgb(0xffffff).into(),
            ink_2: rgb(0xb1b9b6).into(),
            ink_3: rgb(0x7f8985).into(),
            ink_4: rgb(0x555d5a).into(),
            pencil: rgb(0x8dd0e7).into(),
            pencil_line: rgb(0x4b6e79).into(),
            pencil_wash: rgb(0x162021).into(),
            emerald: rgb(0x59d9a2).into(),
            amber: rgb(0xeec066).into(),
            red: rgb(0xf47b74).into(),
            chart_1: rgb(0x8fa2e8).into(),
            chart_2: rgb(0x4fc4c4).into(),
            chart_3: rgb(0xe0b54a).into(),
            chart_4: rgb(0xc88bd0).into(),
            chart_5: rgb(0xa8c85a).into(),
            chart_6: rgb(0x9aa5a0).into(),
        }
    }

    /// Light theme semantic palette.
    pub fn light() -> Self {
        Self {
            window: rgb(0xffffff).into(),
            raised: rgb(0xf2f5f4).into(),
            pressed: rgb(0xe6ebe9).into(),
            hairline: rgb(0xdce1df).into(),
            hairline_strong: rgb(0xbec4c2).into(),
            ink: rgb(0x141a18).into(),
            ink_hover: rgb(0x2b322f).into(),
            ink_2: rgb(0x474f4c).into(),
            ink_3: rgb(0x626b68).into(),
            ink_4: rgb(0x9fa7a3).into(),
            pencil: rgb(0x106ba5).into(),
            pencil_line: rgb(0x6095bf).into(),
            pencil_wash: rgb(0xeaf5ff).into(),
            emerald: rgb(0x007f51).into(),
            amber: rgb(0x9a6500).into(),
            red: rgb(0xc52c2a).into(),
            chart_1: rgb(0x3f4f8c).into(),
            chart_2: rgb(0x1f8a8a).into(),
            chart_3: rgb(0xb8860b).into(),
            chart_4: rgb(0x8e4a8e).into(),
            chart_5: rgb(0x6b8e23).into(),
            chart_6: rgb(0x7a8480).into(),
        }
    }

    /// Returns the palette matching `mode`.
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        }
    }
}

/// Global GPUI theme state.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub colors: ThemeColors,
}

impl Global for Theme {}

impl Theme {
    /// Creates a theme for the given mode.
    pub fn for_mode(mode: ThemeMode) -> Self {
        Self {
            mode,
            colors: ThemeColors::for_mode(mode),
        }
    }

    /// Creates a dark theme.
    pub fn dark() -> Self {
        Self::for_mode(ThemeMode::Dark)
    }

    /// Creates a light theme.
    pub fn light() -> Self {
        Self::for_mode(ThemeMode::Light)
    }

    /// Initializes the global light theme and native window chrome.
    pub fn init(cx: &mut App) {
        cx.set_global(Self::light());
        cx.set_window_appearance(Some(WindowAppearance::Light));
    }
}

/// Extension trait for reading the active [`Theme`] from GPUI's [`App`].
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}
