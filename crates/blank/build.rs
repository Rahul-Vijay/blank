//! Gives the Windows program Blank its icon and the details of the program.

fn main() {
    #[cfg(target_os = "windows")]
    windows();
}

/// Compiles the Windows resource with the icon, product name, version and copyright.
#[cfg(target_os = "windows")]
fn windows() {
    use std::path::PathBuf;

    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("the crate folder"));
    let icon = root.join("../../packaging/windows/blank.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let icon = icon
        .canonicalize()
        .unwrap_or(icon)
        .display()
        .to_string()
        .replace('\\', "\\\\");

    let version = std::env::var("CARGO_PKG_VERSION").expect("the package version");
    let numbers: Vec<&str> = version
        .split(['-', '+'])
        .next()
        .unwrap_or("0")
        .split('.')
        .collect();
    let part = |at: usize| -> u16 { numbers.get(at).and_then(|s| s.parse().ok()).unwrap_or(0) };
    let number = format!("{},{},{},{}", part(0), part(1), part(2), part(3));

    let resource = format!(
        "1 ICON \"{icon}\"\n\
\n\
1 VERSIONINFO\n\
FILEVERSION {number}\n\
PRODUCTVERSION {number}\n\
FILEFLAGSMASK 0x3fL\n\
FILEFLAGS 0x0L\n\
FILEOS 0x40004L\n\
FILETYPE 0x1L\n\
FILESUBTYPE 0x0L\n\
BEGIN\n\
  BLOCK \"StringFileInfo\"\n\
  BEGIN\n\
    BLOCK \"040904b0\"\n\
    BEGIN\n\
      VALUE \"CompanyName\", \"Blank\"\n\
      VALUE \"FileDescription\", \"Blank\"\n\
      VALUE \"FileVersion\", \"{version}\"\n\
      VALUE \"InternalName\", \"blank\"\n\
      VALUE \"LegalCopyright\", \"Copyright 2026 Blank. AGPL-3.0-or-later.\"\n\
      VALUE \"OriginalFilename\", \"blank.exe\"\n\
      VALUE \"ProductName\", \"Blank\"\n\
      VALUE \"ProductVersion\", \"{version}\"\n\
    END\n\
  END\n\
  BLOCK \"VarFileInfo\"\n\
  BEGIN\n\
    VALUE \"Translation\", 0x409, 1200\n\
  END\n\
END\n"
    );

    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("the build output folder"));
    let file = out.join("blank.rc");
    std::fs::write(&file, resource).expect("write the Windows resource");
    embed_resource::compile(&file, embed_resource::NONE)
        .manifest_optional()
        .expect("compile the Windows resource");
}
