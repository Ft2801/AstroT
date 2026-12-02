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
; The ARM64 build (build_installer.bat passes /DArm64 for aarch64-pc-windows-msvc) installs only on
; Windows on ARM and names its setup with the architecture; the x86-64 one keeps the plain name
; and still installs on Windows 11 on ARM, which runs x64 programs.
#ifdef Arm64
  #define SetupSuffix "_arm64"
  #define SetupArch "arm64"
#else
  #define SetupSuffix ""
  #define SetupArch "x64compatible"
#endif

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
OutputBaseFilename=AstroT_Setup_{#AppVersion}{#SetupSuffix}
SetupIconFile=..\assets\AstroT.ico
WizardImageFile=..\assets\WizardImage.bmp
WizardSmallImageFile=..\assets\WizardSmallImage.bmp
WizardImageStretch=no
UninstallDisplayIcon={app}\bin\{#AppExeName}
UninstallDisplayName={#AppName} v{#AppVersion}
Compression=lzma2/normal
SolidCompression=yes
ArchitecturesAllowed={#SetupArch}
ArchitecturesInstallIn64BitMode={#SetupArch}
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
; build_installer.bat creates this stage directory before invoking ISCC. The paths are relative to
; this .iss file, not to the shell that invoked the compiler.
Source: "..\stage\windows\bin\astrot.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "..\stage\windows\bin\astrot-cli.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
; FFTW 3.3.11 single precision with its OpenMP threads (x86_64 only), loaded at run time from the
; folder of the executable; without it the application uses its own transforms.
Source: "..\stage\windows\bin\*.dll"; DestDir: "{app}\bin"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\stage\windows\licenses\*"; DestDir: "{app}\docs\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
; The lookup of the application reads `..\data` from the executable, so the catalogues sit
; next to `bin`, exactly as in the portable archive.
Source: "..\stage\windows\share\astrot\data\*"; DestDir: "{app}\data"; Flags: ignoreversion recursesubdirs createallsubdirs
; The AI bridges and the Python runtime (with ONNX Runtime DirectML) they run in.
Source: "..\stage\windows\scripts\*.py"; DestDir: "{app}\scripts"; Flags: ignoreversion
; The processing scripts of the Run Script dialog.
Source: "..\stage\windows\scripts\*.tss"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "..\stage\windows\python\*"; DestDir: "{app}\python"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\stage\windows\*.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\stage\windows\data.lock"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\stage\windows\docs\*"; DestDir: "{app}\docs\docs"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\stage\windows\packaging\README.md"; DestDir: "{app}\docs\packaging"; Flags: ignoreversion
Source: "..\stage\windows\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\stage\windows\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\stage\windows\ATTRIBUTION.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\stage\windows\LICENSE-THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\bin\{#AppExeName}"
Name: "{group}\{#AppName} changelog"; Filename: "{app}\docs\CHANGELOG.md"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\bin\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\docs\CHANGELOG.md"; Description: "Open the changelog"; Flags: shellexec postinstall unchecked skipifsilent

[InstallDelete]
; An update rebuilds the installation from nothing: whatever an earlier version left in the folder
; (old binaries, catalogues, a Python runtime with other packages, removed scripts) goes before the
; new files are copied. The settings and the downloaded models live in the profile of the user
; (%APPDATA% and %LOCALAPPDATA%), never here, so they are kept.
Type: filesandordirs; Name: "{app}\bin"
Type: filesandordirs; Name: "{app}\data"
Type: filesandordirs; Name: "{app}\python"
Type: filesandordirs; Name: "{app}\scripts"
Type: filesandordirs; Name: "{app}\docs"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\data"
; The byte code Python writes next to the runtime and the bridges when the folder allows it.
Type: filesandordirs; Name: "{app}\python"
Type: filesandordirs; Name: "{app}\scripts"

[Registry]
Root: HKCU; Subkey: "Software\{#AppPublisher}\{#AppName}"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey

[CustomMessages]
english.RemovingOldVersion=Removing the installed version of AstroT before the new one is installed...
italian.RemovingOldVersion=Rimozione della versione installata di AstroT prima di installare quella nuova...

[Code]
{ The uninstall command of an installed AstroT, from the key of this AppId (machine or user). }
function GetUninstallString(): String;
var
    Key: String;
    Value: String;
begin
    Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B8F2C41-3D7E-4A95-9C1B-2E7F5A9D4C83}_is1';
    Value := '';
    if not RegQueryStringValue(HKLM64, Key, 'UninstallString', Value) then
        if not RegQueryStringValue(HKLM32, Key, 'UninstallString', Value) then
            RegQueryStringValue(HKCU, Key, 'UninstallString', Value);
    Result := Value;
end;

{ Once the user confirms the installation, the previous version is uninstalled silently, as the
  reference installer does: the new one starts from a clean folder. The uninstaller removes only
  the folder of the program; the settings and the models of the user stay. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
    Uninstaller: String;
    Code: Integer;
begin
    Result := '';
    Uninstaller := RemoveQuotes(GetUninstallString());
    if (Uninstaller <> '') and FileExists(Uninstaller) then
    begin
        WizardForm.StatusLabel.Caption := CustomMessage('RemovingOldVersion');
        Exec(Uninstaller, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Code);
    end;
end;
