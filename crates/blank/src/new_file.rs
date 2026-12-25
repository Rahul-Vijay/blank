//! Starting a new Excel, Word or PDF file from Blank's menus and the bar.

use std::path::PathBuf;

use blank_editor_wire::FileKind;
use blank_ui::ToastTone;
use gpui::{AppContext, Context};

use crate::app::BlankWindow;

/// The words shown when a new file could not be made.
pub const COULD_NOT_MAKE: &str = "Blank could not make this file.";

/// The name the save dialog fills in for a new file of `kind`.
pub const fn suggested_name(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Sheet => "Untitled.xlsx",
        FileKind::Word => "Untitled.docx",
        FileKind::Pdf => "Untitled.pdf",
    }
}

/// The ending a new file of `kind` has, without the dot.
const fn ending(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Sheet => "xlsx",
        FileKind::Word => "docx",
        FileKind::Pdf => "pdf",
    }
}

/// Adds `kind`'s ending to `path` when its name does not already end in it, in any case.
pub fn with_ending(kind: FileKind, path: PathBuf) -> PathBuf {
    let suffix = format!(".{}", ending(kind));
    let name = path.file_name();
    if let Some(name) = name
        && name
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(&suffix)
    {
        return path;
    }
    match name {
        Some(name) => {
            let mut new_name = name.to_os_string();
            new_name.push(&suffix);
            path.with_file_name(new_name)
        }
        None => path,
    }
}

/// The folder the save dialog opens in: the person's Documents folder when they have
/// one, and their home folder otherwise.
pub fn dialog_folder() -> PathBuf {
    let Some(home) = home_folder() else {
        return PathBuf::new();
    };
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

fn home_folder() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .filter(|value| !value.is_empty())
            .or_else(|| std::env::var_os("HOME").filter(|value| !value.is_empty()))
            .map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    }
}

/// What making a new file before the file screen found.
enum Ready {
    /// The empty file is on disk.
    Made,
    /// The editor program has to be downloaded first; the file screen does that.
    NeedsEditor,
    /// The editor program failed to make the file.
    Failed,
}

impl BlankWindow {
    /// Opens the save dialog for a new file of `kind`, waiting for sign-in first.
    pub(crate) fn ask_new_file(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        if self.sign_in_screen(cx).is_some() {
            self.waiting_new_file = Some(kind);
            return;
        }
        let folder = dialog_folder();
        let asked = cx.prompt_for_new_path(&folder, Some(suggested_name(kind)));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else {
                return;
            };
            let path = with_ending(kind, path);
            this.update(cx, |this, cx| this.make_new_file(kind, path, cx))
                .ok();
        })
        .detach();
    }

    /// Makes the new file at `path`, or shows its file screen when the editor must come first.
    fn make_new_file(&mut self, kind: FileKind, path: PathBuf, cx: &mut Context<Self>) {
        let destination = path.clone();
        let job = cx.background_spawn(async move {
            match blank_editors::installed(kind) {
                Some(program) => {
                    match blank_editors::new_file::make_empty(kind, &program, &destination) {
                        Ok(()) => Ready::Made,
                        Err(error) => {
                            tracing::warn!(?error, "could not make a new file");
                            Ready::Failed
                        }
                    }
                }
                None => Ready::NeedsEditor,
            }
        });
        cx.spawn(async move |this, cx| {
            let ready = job.await;
            this.update(cx, |this, cx| match ready {
                Ready::Made => this.open_file_from_outside(&path, cx),
                Ready::NeedsEditor => this.show_new_file(&path, cx),
                Ready::Failed => this.show_toast(COULD_NOT_MAKE, ToastTone::Bad, None, cx),
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::with_ending;
    use blank_editor_wire::FileKind;
    use std::path::PathBuf;

    #[test]
    fn adds_the_kinds_ending_when_the_name_does_not_end_in_it() {
        let path = |name: &str| PathBuf::from(format!("/Users/sam/Documents/{name}"));
        let ended = |name: &str| {
            with_ending(FileKind::Sheet, path(name))
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(ended("Budget"), "Budget.xlsx");
        assert_eq!(ended("Budget.XLSX"), "Budget.XLSX");
        assert_eq!(ended("Budget.csv"), "Budget.csv.xlsx");
        assert_eq!(ended("Budget."), "Budget..xlsx");
        assert_eq!(
            with_ending(FileKind::Word, path("Notes"))
                .file_name()
                .unwrap(),
            "Notes.docx"
        );
        assert_eq!(
            with_ending(FileKind::Pdf, path("Scan.PDF"))
                .file_name()
                .unwrap(),
            "Scan.PDF"
        );
        assert_eq!(
            with_ending(FileKind::Pdf, path("Scan"))
                .file_name()
                .unwrap(),
            "Scan.pdf"
        );
        assert_eq!(
            with_ending(FileKind::Sheet, PathBuf::from("Budget")),
            PathBuf::from("Budget.xlsx")
        );
    }
}
