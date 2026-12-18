use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

use gpui::{App, FontFeatures, Result};

/// Primary UI font family bundled with the application.
pub const UI_FONT: &str = "Archivo";

/// Registers the bundled Archivo font faces with GPUI's text system.
pub fn load_fonts(cx: &mut App) -> Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Archivo-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Archivo-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Archivo-SemiBold.ttf").as_slice()),
    ])
}

/// OpenType font features used for all UI text, with tabular figures enabled.
pub fn ui_font_features() -> FontFeatures {
    static TABULAR_FIGURES: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TABULAR_FIGURES.clone()
}
