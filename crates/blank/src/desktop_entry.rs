//! Adds Blank to the Linux application menu when it runs from an AppImage.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use blank_core::APP_ID;

/// Blank's icon as the menu shows it.
const ICON: &[u8] = include_bytes!("../assets/brand/icon_512x512.png");

/// Puts Blank's icon in the person's own icons folder for the AppImage at `APPIMAGE`.
/// Does nothing outside an AppImage; a failure is logged and never stops Blank from
/// starting.
pub fn install() {
    let Some(_appimage) = env::var_os("APPIMAGE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    let Some(data) = data_home() else {
        tracing::warn!("could not add Blank to the application menu: the home folder is not known");
        return;
    };
    if let Err(error) = write_icon(&data) {
        tracing::warn!(%error, "could not add Blank's icon to the application menu");
    }
}

/// The person's own data folder: `$XDG_DATA_HOME` when absolute, else `~/.local/share`.
fn data_home() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local/share"))
        })
}

/// Writes Blank's icon into the hicolor theme at 512 by 512 when it differs from what is
/// there.
fn write_icon(data_home: &Path) -> Result<()> {
    let path = data_home
        .join("icons/hicolor/512x512/apps")
        .join(format!("{APP_ID}.png"));
    write_if_changed(&path, ICON).with_context(|| format!("writing {}", path.display()))
}

/// Writes `bytes` to `path` when the file does not already hold them, making its folder
/// first.
fn write_if_changed(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(path).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, bytes)
}
