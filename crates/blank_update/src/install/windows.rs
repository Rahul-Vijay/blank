//! Updating a Windows copy of Blank through its setup program.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{Install, InstallError, SelfUpdate};
use crate::CheckedDownload;

pub fn can_update_self() -> SelfUpdate {
    let Ok(exe) = std::env::current_exe() else {
        return SelfUpdate::NotInstalled;
    };
    let Some(folder) = exe.parent() else {
        return SelfUpdate::NotInstalled;
    };
    if folder.join("unins000.exe").is_file() {
        SelfUpdate::Possible(Install::Windows)
    } else {
        SelfUpdate::NotInstalled
    }
}

pub fn install(download: &CheckedDownload, _reopen: Option<&Path>) -> Result<(), InstallError> {
    use std::os::windows::process::CommandExt;

    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new(&download.path)
        .arg("/VERYSILENT")
        .arg("/SUPPRESSMSGBOXES")
        .arg("/NORESTART")
        .arg("/SP-")
        .arg("/relaunch")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|error| {
            tracing::warn!(?error, "could not start the setup program");
            InstallError::StartFailed
        })
}
