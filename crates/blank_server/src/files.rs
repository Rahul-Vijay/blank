//! The files a request may read and change, and the editor programs that do it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use blank_protocol::ContextItem;

/// The folder inside a workspace that holds its files.
const FILES_FOLDER: &str = "files";

/// The folders one request may use and whether it was told to stop.
pub(crate) struct FileTurn {
    #[expect(dead_code, reason = "read by the file tools")]
    folders: Vec<PathBuf>,
    stop: AtomicBool,
}

impl FileTurn {
    /// The files one request may use: the workspace's `files` folder and the folder of each
    /// file the person had open. A path that is not absolute or whose folder is not there is
    /// dropped and logged.
    pub(crate) fn new(workspace: Option<&Path>, context: &str, turn: i64) -> FileTurn {
        let mut folders = Vec::new();
        if let Some(workspace) = workspace {
            let files = workspace.join(FILES_FOLDER);
            match fs::create_dir_all(&files) {
                Ok(()) => folders.push(files),
                Err(error) => {
                    tracing::warn!(turn, %error, "could not make the workspace's files folder");
                }
            }
        }
        match serde_json::from_str::<Vec<ContextItem>>(context) {
            Ok(items) => {
                for item in items {
                    let ContextItem::File { path } = item else {
                        continue;
                    };
                    match folder_of(&path) {
                        Some(folder) => {
                            if !folders.contains(&folder) {
                                folders.push(folder);
                            }
                        }
                        None => {
                            let reason = if Path::new(&path).is_absolute() {
                                "its folder is not there"
                            } else {
                                "the path is not absolute"
                            };
                            tracing::warn!(turn, path = %path, reason, "a file in view was dropped");
                        }
                    }
                }
            }
            Err(error) => {
                tracing::debug!(turn, %error, "the request's view could not be read for files");
            }
        }
        FileTurn {
            folders,
            stop: AtomicBool::new(false),
        }
    }

    /// Ends the request's editors, whatever it was doing.
    pub(crate) fn end(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The folder that holds the file at `path`, when `path` is absolute and its folder is there.
pub(crate) fn folder_of(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return None;
    }
    let folder = path.parent()?;
    if !folder.is_dir() {
        return None;
    }
    Some(folder.to_path_buf())
}
