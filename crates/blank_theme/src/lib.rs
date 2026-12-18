//! Semantic design tokens and Light/Dark theme state for `blank`.

use gpui::{App, Global, Hsla, WindowAppearance, rgb};

/// Active visual theme mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    /// Derives a theme mode from the OS window appearance.
    pub fn from_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
        }
    }

    /// Maps this theme mode to the corresponding GPUI window appearance.
    pub fn to_appearance(self) -> WindowAppearance {
        match self {
            Self::Light => WindowAppearance::Light,
            Self::Dark => WindowAppearance::Dark,
        }
    }

    /// Returns the opposite theme mode.
    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    /// Human-readable display label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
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
    follow_system: bool,
}

impl Global for Theme {}

impl Theme {
    /// Creates a theme for the given mode.
    pub fn for_mode(mode: ThemeMode) -> Self {
        Self {
            mode,
            colors: ThemeColors::for_mode(mode),
            follow_system: true,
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

    /// Initializes the global theme from the current platform appearance.
    pub fn init(cx: &mut App) {
        let mode = ThemeMode::from_appearance(cx.window_appearance());
        cx.set_global(Self::for_mode(mode));
    }

    /// Explicitly overrides the active theme mode and updates native window chrome.
    pub fn set_mode(mode: ThemeMode, cx: &mut App) {
        cx.set_global(Self {
            mode,
            colors: ThemeColors::for_mode(mode),
            follow_system: false,
        });
        cx.set_window_appearance(Some(mode.to_appearance()));
        cx.refresh_windows();
    }

    /// Toggles between Light and Dark mode.
    pub fn toggle(cx: &mut App) {
        let next = cx.theme().mode.toggled();
        Self::set_mode(next, cx);
    }

    /// Syncs the global theme with a system appearance change unless manually overridden.
    pub fn sync_system_appearance(appearance: WindowAppearance, cx: &mut App) {
        let should_sync = cx.try_global::<Self>().is_none_or(|t| t.follow_system);
        if !should_sync {
            return;
        }
        let mode = ThemeMode::from_appearance(appearance);
        cx.set_global(Self::for_mode(mode));
        cx.refresh_windows();
    }

    /// Returns `true` if the theme is currently following the OS appearance.
    pub fn follows_system(&self) -> bool {
        self.follow_system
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn initializes_and_toggles_theme(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Theme::init(cx);
            let initial = cx.theme().mode;
            assert!(cx.theme().follows_system());

            Theme::toggle(cx);
            assert_eq!(cx.theme().mode, initial.toggled());
            assert!(!cx.theme().follows_system());

            // Manual override should ignore subsequent system appearance syncs.
            Theme::sync_system_appearance(initial.to_appearance(), cx);
            assert_eq!(cx.theme().mode, initial.toggled());
        });
    }
}
