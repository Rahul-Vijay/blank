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
CloseApplications=no
RestartApplications=no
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

[Code]
function CreateFileW(lpFileName: String; dwDesiredAccess, dwShareMode: DWORD;
  lpSecurityAttributes, dwCreationDisposition, dwFlagsAndAttributes: DWORD;
  hTemplateFile: NativeInt): NativeInt;
  external 'CreateFileW@kernel32.dll stdcall';
function CloseHandle(hObject: NativeInt): DWORD;
  external 'CloseHandle@kernel32.dll stdcall';
function GetLastError: DWORD;
  external 'GetLastError@kernel32.dll stdcall';

function HasRelaunch: Boolean;
var
  I: Integer;
  Param: String;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    Param := LowerCase(ParamStr(I));
    if (Param = '/relaunch') or (Copy(Param, 1, 10) = '/relaunch=') then
    begin
      Result := True;
      Exit;
    end;
  end;
end;

function BlankIsRunning: Boolean;
var
  Path: String;
  Handle: NativeInt;
begin
  Result := False;
  Path := ExpandConstant('{app}\blank.exe');
  if not FileExists(Path) then Exit;
  Handle := CreateFileW(Path, $40000000, 0, 0, 3, $80, 0);
  if Handle = -1 then
    Result := GetLastError() = 32
  else
    CloseHandle(Handle);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  while BlankIsRunning do
    Sleep(200);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if (CurStep = ssPostInstall) and WizardSilent and HasRelaunch then
    Exec(ExpandConstant('{app}\blank.exe'), '', ExpandConstant('{app}'),
      SW_SHOWNORMAL, ewNoWait, Code);
end;
