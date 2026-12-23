#define AppVersion GetEnv("BLANK_VERSION")

[Setup]
AppId={{B7E2C1A4-4D5F-4E8A-9C3B-2F1D6A7C8E90}
AppName=Blank
AppVersion={#AppVersion}
AppVerName=Blank {#AppVersion}
AppPublisher=Blank
AppCopyright=Copyright 2026 Blank. AGPL-3.0-or-later.
DefaultDirName={localappdata}\Programs\Blank
DefaultGroupName=Blank
DisableProgramGroupPage=yes
DisableStartupPrompt=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=blank.ico
UninstallDisplayName=Blank
UninstallDisplayIcon={app}\blank.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "blank.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Blank"; Filename: "{app}\blank.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\blank.exe"; Description: "Launch Blank"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent
