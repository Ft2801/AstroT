@echo off
rem -----------------------------------------------------------------------------
rem This file is part of AstroT, a Professional Astrophotography Processing Suite.
rem Copyright (C) 2026 Fabio Tempera (Ft2801)
rem
rem AstroT is free software: you can redistribute it and/or modify it under the
rem terms of the GNU General Public License as published by the Free Software
rem Foundation, either version 3 of the License, or (at your option) any later
rem version.
rem
rem AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
rem WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
rem A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
rem
rem You should have received a copy of the GNU General Public License along with
rem AstroT.  If not, see <https://www.gnu.org/licenses/>.
rem
rem -----------------------------------------------------------------------------
rem -----------------------------------------------------------------------------
rem This file is an original work of AstroT: no code of another suite is
rem incorporated in it.
rem -----------------------------------------------------------------------------

rem Builds the Windows installer of AstroT with Inno Setup 6.
rem
rem     packaging\windows\build_installer.bat [version] [target-triple]
rem
rem The binaries come from target\<triple>\dist, or from target\dist without a triple: only the
rem dist profile of Cargo.toml (fat LTO, one code generation unit, static C runtime) is packaged.
rem The installer lands in dist\ as AstroT_Setup_<version>.exe, AstroT_Setup_<version>_arm64.exe for
rem the triple aarch64-pc-windows-msvc.
rem
setlocal enabledelayedexpansion

set "ROOT=%~dp0..\.."
pushd "%ROOT%" || exit /b 1

set "VERSION=%~1"
rem Without an argument the version is the one of the workspace ([workspace.package] in Cargo.toml).
if "%VERSION%"=="" for /f "usebackq delims=" %%V in (`powershell -NoProfile -Command "((Get-Content Cargo.toml) -match '^version = ')[0] -replace '[^0-9.]',''"`) do set "VERSION=%%V"
if "%VERSION%"=="" set "VERSION=1.0.0"
set "TRIPLE=%~2"
set "RELEASE=target\%TRIPLE%\dist"
if "%TRIPLE%"=="" set "RELEASE=target\dist"
echo Building the AstroT %VERSION% installer from %RELEASE%

if not exist "%RELEASE%\astrot.exe" (
    echo error: %RELEASE%\astrot.exe is missing, run cargo +stable build --locked --profile dist -p astrot-app -p astrot-cli first
    popd & exit /b 1
)
set "DATA_DIR=data"
if defined ASTROT_PACKAGE_DATA_DIR set "DATA_DIR=%ASTROT_PACKAGE_DATA_DIR%"
if not exist "%DATA_DIR%\spcc-database" (
    echo error: %DATA_DIR%\spcc-database is missing, the installer would ship without the SPCC database
    popd & exit /b 1
)

rem The icon and the wizard pictures, rendered from the master logo like on macOS and Linux.
python packaging\scripts\make_assets.py || (
    echo error: python packaging\scripts\make_assets.py failed
    popd & exit /b 1
)

rem The plain text copies the licence page and the changelog page of the setup read.
python packaging\scripts\make_text_assets.py || (
    echo error: python packaging\scripts\make_text_assets.py failed
    popd & exit /b 1
)

set "STAGE=packaging\stage\windows"
if exist "%STAGE%" rmdir /s /q "%STAGE%"
mkdir "%STAGE%\bin" 2>nul
mkdir "%STAGE%\share\astrot" 2>nul

copy /y "%RELEASE%\astrot.exe" "%STAGE%\bin\" >nul || exit /b 1
copy /y "%RELEASE%\astrot-cli.exe" "%STAGE%\bin\" >nul || exit /b 1
if exist "%DATA_DIR%" xcopy /e /i /q /y "%DATA_DIR%" "%STAGE%\share\astrot\data" >nul || exit /b 1
rem The AI bridges and the Python runtime they run in (packaging\python\setup_python.py), the one of
rem deps\python-arm64 for ARM64.
set "PYDIR=deps\python"
set "PYARG="
if /i "%TRIPLE%"=="aarch64-pc-windows-msvc" (
    set "PYDIR=deps\python-arm64"
    set "PYARG= --target aarch64"
)
if not exist "%PYDIR%\python.exe" (
    echo error: %PYDIR% is missing, run python packaging\python\setup_python.py%PYARG% first
    popd & exit /b 1
)
mkdir "%STAGE%\scripts" 2>nul
for %%S in (astrot_onnx cosmic_bridge graxpert_bridge rar_worker starnet_converter) do (
    copy /y "scripts\%%S.py" "%STAGE%\scripts\" >nul || exit /b 1
)
copy /y "scripts\*.tss" "%STAGE%\scripts\" >nul || exit /b 1
rem Robocopy includes hidden and system files; codes below 8 are non-fatal.
robocopy "%PYDIR%" "%STAGE%\python" /E /COPY:DAT /DCOPY:DAT /XJ /R:2 /W:1 /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 (
    echo error: failed to copy the Python runtime
    popd & exit /b 1
)
rem Inno Setup skips hidden source entries in wildcard scans. The stage is disposable.
attrib -h -s "%STAGE%\python\*" /s /d || (
    echo error: failed to prepare Python files for the installer
    popd & exit /b 1
)
rem The FFTW libraries of the target (packaging\windows\fetch_fftw.py) go next to the
rem executables, where crates\astrot-fftw looks for them, and their licences with the others.
set "FFTW_ARCH=x86_64"
if /i "%TRIPLE%"=="aarch64-pc-windows-msvc" set "FFTW_ARCH=aarch64"
set "FFTW=deps\fftw\%FFTW_ARCH%"
python packaging\windows\fetch_fftw.py --target %FFTW_ARCH% --check || (
    echo error: %FFTW% is missing or altered, run python packaging\windows\fetch_fftw.py --target %FFTW_ARCH% first
    popd & exit /b 1
)
copy /y "%FFTW%\*.dll" "%STAGE%\bin\" >nul || exit /b 1
xcopy /e /i /q /y "%FFTW%\licenses" "%STAGE%\licenses" >nul || exit /b 1
for %%D in (README.md CHANGELOG.md BUILDING.md CONTRIBUTING.md CODE_OF_CONDUCT.md SECURITY.md) do (
    if exist "%%D" copy /y "%%D" "%STAGE%\" >nul
)
for %%D in (LICENSE NOTICE ATTRIBUTION.md LICENSE-THIRD-PARTY.md data.lock) do (
    if exist "%%D" copy /y "%%D" "%STAGE%\" >nul
)
rem Keep the relative documentation links in README.md usable after installation.
if exist "docs" xcopy /e /i /q /y "docs" "%STAGE%\docs" >nul
if exist "packaging\README.md" (
    mkdir "%STAGE%\packaging" 2>nul
    copy /y "packaging\README.md" "%STAGE%\packaging\" >nul
)

set "ISCC=ISCC.exe"
if not exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" goto found
set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
:found
if not exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" goto run
if "%ISCC%"=="ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
:run
rem the per-user install of Inno Setup (winget without administrator rights)
if "%ISCC%"=="ISCC.exe" if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"

if not exist "dist" mkdir "dist"
set "ISS_ARCH="
set "SETUP=AstroT_Setup_%VERSION%.exe"
if /i "%TRIPLE%"=="aarch64-pc-windows-msvc" (
    set "ISS_ARCH=/DArm64"
    set "SETUP=AstroT_Setup_%VERSION%_arm64.exe"
)
"%ISCC%" /DAppVersion=%VERSION% %ISS_ARCH% /Qp packaging\windows\astrot.iss || (
    echo error: Inno Setup failed, install it from https://jrsoftware.org/isdl.php
    popd & exit /b 1
)

echo.
echo dist\%SETUP%
popd
endlocal
exit /b 0
