; -----------------------------------------------------------------------------
; This file is part of AstroT, a Professional Astrophotography Processing Suite.
; Copyright (C) 2026 Fabio Tempera (Ft2801)
;
; AstroT is free software: you can redistribute it and/or modify it under the
; terms of the GNU General Public License as published by the Free Software
; Foundation, either version 3 of the License, or (at your option) any later
; version.
;
; AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
; WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
; A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
;
; You should have received a copy of the GNU General Public License along with
; AstroT.  If not, see <https://www.gnu.org/licenses/>.
;
; -----------------------------------------------------------------------------
; Prominent Notice of Modification and Original Copyright
; -----------------------------------------------------------------------------
; This file is an original work of AstroT: no code of another suite is
; incorporated in it.
; -----------------------------------------------------------------------------

; The Windows installer of AstroT, built with Inno Setup 6.
;
;     ISCC.exe /DAppVersion=1.0.0 astrot.iss
;
; or, from the root of the repository, `packaging\windows\build_installer.bat`, which stages the
; binaries, the share directory and the documentation in `packaging\stage\windows` first.
;
; The wizard shows the logo on the left panel and on the small picture of every page, the licence
; page reads `packaging\generated\LICENSE.txt` and the page before the installation shows the
; changelog.

; The version comes from `[workspace.package] version` in Cargo.toml: build_installer.bat reads it
; there and passes it as /DAppVersion. The publisher is the author shown by Installed apps.
#define AppName "AstroT"
#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#define AppPublisher "Fabio Tempera"
#define AppURL "https://github.com/Ft2801/AstroT"
#define AppExeName "astrot.exe"
#define AppIdValue "{{6B8F2C41-3D7E-4A95-9C1B-2E7F5A9D4C83}"

[Setup]
AppId={#AppIdValue}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} v{#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
AppCopyright=Copyright (C) 2026 Fabio Tempera (Ft2801)
VersionInfoVersion={#AppVersion}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} setup
VersionInfoCopyright=Copyright (C) 2026 Fabio Tempera (Ft2801)
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableWelcomePage=no
LicenseFile=..\generated\LICENSE.txt
InfoBeforeFile=..\generated\CHANGELOG.txt
OutputDir=..\..\dist
OutputBaseFilename=AstroT_Setup_{#AppVersion}
SetupIconFile=..\assets\AstroT.ico
WizardImageFile=..\assets\WizardImage.bmp
WizardSmallImageFile=..\assets\WizardSmallImage.bmp
WizardImageStretch=no
UninstallDisplayIcon={app}\bin\{#AppExeName}
UninstallDisplayName={#AppName} v{#AppVersion}
Compression=lzma2/normal
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog commandline
CloseApplications=yes
RestartApplications=no
SetupLogging=yes
AllowNoIcons=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\bin\astrot.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "{#SourceDir}\bin\astrot-cli.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
; The lookup of the application reads `..\data` from the executable, so the catalogues sit
; next to `bin`, exactly as in the portable archive.
Source: "{#SourceDir}\share\astrot\data\*"; DestDir: "{app}\data"; Flags: ignoreversion recursesubdirs createallsubdirs
; The AI bridges and the Python runtime (with ONNX Runtime DirectML) they run in.
Source: "{#SourceDir}\scripts\*.py"; DestDir: "{app}\scripts"; Flags: ignoreversion
; The processing scripts of the Run Script dialog.
Source: "{#SourceDir}\scripts\*.tss"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "{#SourceDir}\python\*"; DestDir: "{app}\python"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\*.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ATTRIBUTION.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE-THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\bin\{#AppExeName}"
Name: "{group}\{#AppName} changelog"; Filename: "{app}\docs\CHANGELOG.md"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\bin\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\docs\CHANGELOG.md"; Description: "Open the changelog"; Flags: shellexec postinstall unchecked skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\data"
; The byte code Python writes next to the runtime and the bridges when the folder allows it.
Type: filesandordirs; Name: "{app}\python"
Type: filesandordirs; Name: "{app}\scripts"

[Registry]
Root: HKCU; Subkey: "Software\{#AppPublisher}\{#AppName}"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey
