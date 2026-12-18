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
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub accent_text: Hsla,
    pub element_hover: Hsla,
    pub element_active: Hsla,
}

impl ThemeColors {
    /// Dark theme semantic palette.
    pub fn dark() -> Self {
        Self {
            background: rgb(0x111214).into(),
            surface: rgb(0x181a1f).into(),
            surface_elevated: rgb(0x20232a).into(),
            border: rgb(0x2b2f38).into(),
            border_subtle: rgb(0x22252c).into(),
            text: rgb(0xf2f4f8).into(),
            text_muted: rgb(0x8c93a3).into(),
            accent: rgb(0x4f7cff).into(),
            accent_hover: rgb(0x638bff).into(),
            accent_active: rgb(0x3d68eb).into(),
            accent_text: rgb(0xffffff).into(),
            element_hover: rgb(0x252932).into(),
            element_active: rgb(0x2e3340).into(),
        }
    }

    /// Light theme semantic palette.
    pub fn light() -> Self {
        Self {
            background: rgb(0xf7f8fa).into(),
            surface: rgb(0xffffff).into(),
            surface_elevated: rgb(0xf0f2f5).into(),
            border: rgb(0xdce0e8).into(),
            border_subtle: rgb(0xe8ebf0).into(),
            text: rgb(0x14171f).into(),
            text_muted: rgb(0x5d6475).into(),
            accent: rgb(0x2e5bff).into(),
            accent_hover: rgb(0x1f4be8).into(),
            accent_active: rgb(0x193ec4).into(),
            accent_text: rgb(0xffffff).into(),
            element_hover: rgb(0xebedf2).into(),
            element_active: rgb(0xe0e4ec).into(),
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
