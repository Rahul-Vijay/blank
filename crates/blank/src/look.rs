//! Drawing a picture of a screen for the AI's `look` tool.
//!
//! The server asks a window to draw one screen and a window hands the request to [`draw`].
//! The drawing itself is the picture code's: this module keeps the one function the store
//! calls, with exactly what a picture needs: which screen, its content as the views take
//! it, the size in points and whether the look is light or dark.

use blank_core::{SheetRef, Workspace};
use blank_protocol::{LookAt, LookContent, LookSize, LookView};
use blank_theme::ThemeMode;

use crate::picture::{self, PictureRequest, Screen};

/// Draws `screen` with `content` at `size` in `mode` and gives PNG bytes, or one plain
/// sentence saying why there is no picture.
pub fn draw(
    screen: LookAt,
    content: LookContent,
    size: LookSize,
    mode: ThemeMode,
) -> Result<Vec<u8>, String> {
    let LookContent {
        workspace: looked,
        view,
    } = content;
    let day = looked.date;
    let workspace = Workspace {
        pages: looked.pages,
        lists: looked.lists,
        day: looked.day,
    };
    let (today, screen) = match (screen, view) {
        (LookAt::Today, LookView::Today { items }) => (items, Screen::Today),
        (
            LookAt::List {
                list,
                form,
                view,
                month,
                week,
            },
            LookView::List {
                summary: _,
                page,
                board,
                calendar,
                timeline,
            },
        ) => (
            Vec::new(),
            Screen::List {
                list,
                page,
                new_row_form_open: form,
                view,
                board,
                calendar,
                timeline,
                month,
                week,
                day,
            },
        ),
        (LookAt::Sheet { kind, key }, LookView::Sheet { sheet, history }) => (
            Vec::new(),
            Screen::Record {
                at: SheetRef { kind, key },
                sheet,
                history,
            },
        ),
        (LookAt::Page { page: id }, LookView::Page { page }) => {
            (Vec::new(), Screen::Page { id, page, day })
        }
        _ => {
            return Err("The picture asked for one screen and its content is another.".to_string());
        }
    };
    picture::draw(PictureRequest {
        workspace,
        today,
        screen,
        size: Some((size.width as f32, size.height as f32)),
        mode,
    })
}
