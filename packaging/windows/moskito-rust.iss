; Installateur Windows Moskito (binaire Rust) — Inno Setup 6 (https://jrsoftware.org/isinfo.php)
;
; Compilation :  iscc packaging\windows\moskito-rust.iss
;   version et dossier source surchargeables :
;   iscc /DMyAppVersion=0.1.0 /DMyAppSourceDir=..\..\publish\Moskito-win-rust ^
;        packaging\windows\moskito-rust.iss
;
; Prérequis : exécuter d'abord packaging\rust\build-windows.ps1 (ou
; packaging\rust\build-windows-cross.sh) pour remplir publish\Moskito-win-rust\
; avec Moskito.exe. L'icône de l'installateur vient de
; src\Moskito\Assets\moskito.ico (régénérée par tools\make-assets.py).

#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#ifndef MyAppSourceDir
  #define MyAppSourceDir "..\..\publish\Moskito-win-rust"
#endif

#define MyAppName "Moskito"
#define MyAppPublisher "Projet Moskito"
#define MyAppExeName "Moskito.exe"

[Setup]
AppId={{D7889B2C-E3CB-4DDE-AB9E-094E2EB87AF0}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName}
SetupIconFile=..\..\src\Moskito\Assets\moskito.ico
OutputDir=..\dist
OutputBaseFilename=moskito-{#MyAppVersion}-win-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#MyAppSourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent
