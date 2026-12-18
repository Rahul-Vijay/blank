//! Reusable GPUI UI primitives and layout components for `blank`.

pub mod button;
pub mod fonts;
pub mod title_bar;

pub use button::{Button, ButtonVariant};
pub use fonts::{UI_FONT, load_fonts, ui_font_features};
pub use title_bar::TitleBar;

/// Common UI imports for view crates.
pub mod prelude {
    pub use crate::{Button, ButtonVariant, TitleBar, UI_FONT, load_fonts, ui_font_features};
    pub use blank_theme::{ActiveTheme, Theme, ThemeMode};
}
