#define AppName "Open360 Link"
#define AppExe "Open360 Link.exe"

[Setup]
; Keep AppId stable across releases so upgrades reuse the same installation.
AppId=VeriumLabs.Open360Link
AppName={#AppName}
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
DefaultDirName={localappdata}\Programs\{#AppName}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableDirPage=yes
DisableProgramGroupPage=yes
WizardStyle=modern
SetupIconFile=..\..\..\assets\Open360.ico
UninstallDisplayIcon={app}\{#AppExe}
OutputBaseFilename=Open360-Link-{#AppVersion}-Windows-x64-Setup
Compression=lzma2

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Binary}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

#ifdef UpdaterDir
Source: "{#UpdaterDir}\WinSparkle.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#UpdaterDir}\WinSparkle-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
#endif

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#AppExe}"; Flags: nowait skipifnotsilent; Check: IsUpdate

[Code]
function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:OPEN360UPDATE|0}') = '1';
end;
