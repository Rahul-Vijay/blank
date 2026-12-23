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

    /// The endings of files of this kind that Blank opens and saves back in the same kind,
    /// without the dot. Matched without regard to case.
    pub const fn saving_extensions(self) -> &'static [&'static str] {
        match self {
            FileKind::Sheet => &["xlsx", "xlsm", "xltx", "xltm", "csv", "tsv", "tab"],
            FileKind::Word => &[
                "docx", "docm", "odt", "ott", "fodt", "rtf", "txt", "text", "md", "markdown",
                "html", "htm", "xhtml", "tex", "latex", "ltx",
            ],
            FileKind::Pdf => &["pdf"],
        }
    }

    /// The endings of files of this kind that Blank opens but reads only, without the dot.
    /// Matched without regard to case.
    pub const fn reading_only_extensions(self) -> &'static [&'static str] {
        match self {
            FileKind::Sheet => &["xls", "xlt", "xlsb", "ods", "slk"],
            FileKind::Word => &["doc", "dot", "dotx", "dotm", "mht", "mhtml"],
            FileKind::Pdf => &[],
        }
    }

    /// Whether this kind opens a file with `extension` (without the dot, any case), whether
    /// Blank saves it or reads it only.
    fn opens_extension(self, extension: &str) -> bool {
        self.saving_extensions()
            .iter()
            .chain(self.reading_only_extensions())
            .any(|known| known.eq_ignore_ascii_case(extension))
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

    /// The kind for a path, judged by its ending without regard to case, whether Blank saves
    /// that ending or reads it only.
    pub fn from_path(path: impl AsRef<Path>) -> Option<FileKind> {
        let extension = path.as_ref().extension()?.to_str()?;
        FileKind::ALL
            .into_iter()
            .find(|kind| kind.opens_extension(extension))
    }

    /// Whether Blank opens a file at `path` and saves it back in the same kind. False for the
    /// reading-only endings and for endings Blank does not open.
    pub fn saves_path(path: impl AsRef<Path>) -> bool {
        let Some(extension) = path
            .as_ref()
            .extension()
            .and_then(|extension| extension.to_str())
        else {
            return false;
        };
        FileKind::ALL.into_iter().any(|kind| {
            kind.saving_extensions()
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FileKind;

    #[test]
    fn kinds_are_judged_by_ending_and_know_which_save() {
        assert_eq!(FileKind::from_path("a/b/c.CSV"), Some(FileKind::Sheet));
        assert_eq!(FileKind::from_path("Budget.XLSM"), Some(FileKind::Sheet));
        assert_eq!(FileKind::from_path("old.XLS"), Some(FileKind::Sheet));
        assert_eq!(FileKind::from_path("notes.doc"), Some(FileKind::Word));
        assert_eq!(FileKind::from_path("Page.HTML"), Some(FileKind::Word));
        assert_eq!(FileKind::from_path("scan.PDF"), Some(FileKind::Pdf));
        assert_eq!(FileKind::from_path("photo.png"), None);
        assert!(FileKind::saves_path("Budget.XLSX"));
        assert!(FileKind::saves_path("people.CSV"));
        assert!(FileKind::saves_path("notes.md"));
        assert!(FileKind::saves_path("scan.pdf"));
        assert!(!FileKind::saves_path("old.xls"));
        assert!(!FileKind::saves_path("letter.DOC"));
        assert!(!FileKind::saves_path("photo.png"));
    }
}
