//! Reusable GPUI UI primitives and layout components for `blank`.

pub mod back_link;
pub mod button;
pub mod fonts;
pub mod key_hint;
pub mod mark;
pub mod text;
pub mod text_input;
pub mod top_bar;
pub mod view_header;

pub use back_link::BackLink;
pub use button::{Button, ButtonVariant};
pub use fonts::{UI_FONT, load_fonts, ui_font_features};
pub use key_hint::KeyHint;
pub use mark::{Mark, MarkKind};
pub use text::TextStyles;
pub use text_input::{TextInput, TextInputEvent, bind_text_input_keys, field_box};
pub use top_bar::{TopBar, TopBarMark, TopBarNotice};
pub use view_header::{HeaderScope, ViewHeader};

/// Common UI imports for view crates.
pub mod prelude {
    pub use crate::{
        Button, ButtonVariant, HeaderScope, KeyHint, Mark, MarkKind, TextInput, TextInputEvent,
        TextStyles, TopBar, TopBarMark, TopBarNotice, UI_FONT, ViewHeader, bind_text_input_keys,
        field_box, load_fonts, ui_font_features,
    };
    pub use blank_theme::{ActiveTheme, Theme, ThemeMode};
}
