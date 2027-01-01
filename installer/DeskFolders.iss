; Per-user installer. Stable AppId + install directory make newer releases upgrade in place.
#define MyAppName "DeskFolders"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#define MyAppPublisher "DeskFolders"
#define MyAppExeName "DeskFolders.exe"

[Setup]
AppId={{B4F9B80A-27C5-4E75-9D20-DF6E2E6A9B11}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\DeskFolders
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
CloseApplications=yes
; OutputDir is relative to this .iss file, so go up to the repository root.
OutputDir=..\dist
OutputBaseFilename=DeskFolders-Setup
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
UninstallDisplayIcon={app}\{#MyAppExeName}
SetupLogging=yes
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"; Flags: unchecked

[Files]
; Source paths are also relative to this script's directory.
Source: "..\target\x86_64-pc-windows-msvc\release\deskfolders.exe"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\DeskFolders"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\DeskFolders"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Запустить DeskFolders"; Flags: postinstall nowait skipifsilent
