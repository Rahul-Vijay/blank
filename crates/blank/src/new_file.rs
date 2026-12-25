//! Starting a new Excel, Word or PDF file from Blank's menus and the bar.

use std::path::PathBuf;

use blank_editor_wire::FileKind;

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
