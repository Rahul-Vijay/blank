use std::sync::{Arc, LazyLock};

use gpui::{App, FontFeatures, Result};

/// Primary UI font family: the computer's own UI font.
pub const UI_FONT: &str = ".SystemUIFont";

/// Registers bundled font faces with GPUI's text system.
///
/// The app now uses the system UI font, so nothing needs loading; this stays for callers.
pub fn load_fonts(_cx: &mut App) -> Result<()> {
    Ok(())
}

/// OpenType font features used for all UI text, with tabular figures enabled.
pub fn ui_font_features() -> FontFeatures {
    static TABULAR_FIGURES: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TABULAR_FIGURES.clone()
}
