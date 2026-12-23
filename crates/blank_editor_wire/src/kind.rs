//! The kinds of file Blank can open in an editor program.

use std::path::Path;

/// A kind of file that has an editor program of its own.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// A spreadsheet file, opened in the sheet editor.
    Sheet,
    /// A word processing file, opened in the word editor.
    Word,
    /// A PDF file, opened in the PDF editor.
    Pdf,
}

impl FileKind {
    /// Every kind of file, in the order they are shown.
    pub const ALL: [FileKind; 3] = [FileKind::Sheet, FileKind::Word, FileKind::Pdf];

    /// The short stable key used in file names and JSON: `sheet`, `word` or `pdf`.
    pub const fn key(self) -> &'static str {
        match self {
            FileKind::Sheet => "sheet",
            FileKind::Word => "word",
            FileKind::Pdf => "pdf",
        }
    }

    /// The kind for a short key, or `None` if the key names no kind.
    pub fn from_key(key: &str) -> Option<FileKind> {
        FileKind::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// The endings of files of this kind, without the dot. The Excel editor also opens and
    /// saves comma-separated text.
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            FileKind::Sheet => &["xlsx", "csv"],
            FileKind::Word => &["docx"],
            FileKind::Pdf => &["pdf"],
        }
    }

    /// The word a person reads for this kind: `Excel`, `Word` or `PDF`.
    pub const fn label(self) -> &'static str {
        match self {
            FileKind::Sheet => "Excel",
            FileKind::Word => "Word",
            FileKind::Pdf => "PDF",
        }
    }

    /// The name of this kind's editor program, without a system file ending.
    pub const fn program(self) -> &'static str {
        match self {
            FileKind::Sheet => "blank-editor-sheet",
            FileKind::Word => "blank-editor-word",
            FileKind::Pdf => "blank-editor-pdf",
        }
    }

    /// The file name of this kind's editor program on the system the code is built for.
    pub fn program_file(self) -> String {
        format!("{}{}", self.program(), std::env::consts::EXE_SUFFIX)
    }

    /// The kind for a path, judged by its ending without regard to case.
    pub fn from_path(path: impl AsRef<Path>) -> Option<FileKind> {
        let extension = path.as_ref().extension()?.to_str()?;
        FileKind::ALL.into_iter().find(|kind| {
            kind.extensions()
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
    }
}
