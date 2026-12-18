//! Reusable GPUI UI primitives and layout components for `blank`.

pub mod button;
pub mod title_bar;

pub use button::{Button, ButtonVariant};
pub use title_bar::TitleBar;

/// Common UI imports for view crates.
pub mod prelude {
    pub use crate::{Button, ButtonVariant, TitleBar};
    pub use blank_theme::{ActiveTheme, Theme, ThemeMode};
}
