//! The screen that shows an Excel, Word or PDF file in Blank's window.

use std::path::{Path, PathBuf};

use blank_editor_wire::FileKind;
use blank_theme::ActiveTheme;
use blank_ui::{BackLink, TextStyles, WorkingRing, WorkingRingSize};
use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, IntoElement, Render, SharedString, Window, div,
    prelude::*, px,
};

/// What the file view tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileEvent {
    /// The back link was clicked.
    Back,
}

/// The view that shows one file in its editor program.
pub struct FileView {
    /// The name of the place the back link returns to.
    back: SharedString,
    path: PathBuf,
    file_name: SharedString,
    /// The kind of file this is, when Blank has an editor for it.
    kind: Option<FileKind>,
    focus_handle: FocusHandle,
}

impl EventEmitter<FileEvent> for FileView {}

impl FileView {
    /// A view for the file at `path`, whose back link names `back`.
    pub fn new(back: impl Into<SharedString>, path: &Path, cx: &mut Context<Self>) -> Self {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        Self {
            back: back.into(),
            path: path.to_path_buf(),
            file_name: file_name.into(),
            kind: FileKind::from_path(path),
            focus_handle: cx.focus_handle(),
        }
    }

    /// The path of the file this view shows.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The kind of file this view shows, when Blank has an editor for it.
    pub fn kind(&self) -> Option<FileKind> {
        self.kind
    }
}

impl Focusable for FileView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FileView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let back = BackLink::new("file-back", self.back.clone())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FileEvent::Back)));
        let header = div()
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .px(px(26.0))
            .pt(px(14.0))
            .pb(px(10.0))
            .child(back)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_title()
                    .text_color(colors.ink)
                    .child(self.file_name.clone()),
            );
        let body = div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(WorkingRing::new(WorkingRingSize::Small))
            .child(
                div()
                    .text_body()
                    .text_color(colors.soft)
                    .child("Opening the file."),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(header)
            .child(body)
    }
}
