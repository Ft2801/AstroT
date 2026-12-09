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
rem This file is an original work of AstroT: no code of another suite is
rem incorporated in it.
rem -----------------------------------------------------------------------------

rem Builds the native Windows Installer package (MSI) of AstroT with the WiX Toolset v5.
rem
rem     packaging\windows\build_installer.bat [version] [target-triple]
rem
rem The binaries come from target\<triple>\dist, or from target\dist without a triple: only the
rem dist profile of Cargo.toml (fat LTO, one code generation unit, static C runtime) is packaged.
rem The package lands in dist\ as AstroT_Setup_<version>.msi; the ARM64 triple adds _arm64.
rem
rem Requirements: the .NET SDK, Python 3.10 or newer with Pillow, the dist binaries, the Python
rem runtime of the AI tools (packaging\python\setup_python.py) and the FFTW libraries
rem (packaging\windows\fetch_fftw.py). WiX itself is a .NET tool: the first run installs it, the
rem following ones use it.
setlocal enabledelayedexpansion

set "ROOT=%~dp0..\.."
pushd "%ROOT%" || exit /b 1

set "VERSION=%~1"
rem Without an argument the version is the one of the workspace ([workspace.package] in Cargo.toml).
if "%VERSION%"=="" for /f "usebackq delims=" %%V in (`python -c "import sys; sys.path.insert(0,'dev/automation'); from common import workspace_version; print(workspace_version())"`) do set "VERSION=%%V"
if "%VERSION%"=="" (
    echo error: cannot read the workspace version from Cargo.toml
    popd & exit /b 1
)
set "TRIPLE=%~2"
set "ARCH=x64"
if /i "%TRIPLE%"=="aarch64-pc-windows-msvc" set "ARCH=arm64"

where dotnet >nul 2>&1 || (
    echo error: the .NET SDK is required for the WiX Toolset, see https://dotnet.microsoft.com
    popd & exit /b 1
)

echo Building the AstroT %VERSION% MSI from target\%TRIPLE%\dist

rem The WiX toolset v5 and its UI extension. The release workflow installs WiX itself and puts it on
rem the PATH, so the build uses that one; on a developer PC the script installs it once, per user.
set "WIX_VERSION=5.0.2"
set "WIX="
for %%W in (wix.exe) do if not defined WIX if exist "%%~$PATH:W" set "WIX=%%~$PATH:W"
if not defined WIX if exist "%USERPROFILE%\.dotnet\tools\wix.exe" set "WIX=%USERPROFILE%\.dotnet\tools\wix.exe"
if not defined WIX (
    echo Installing the WiX Toolset %WIX_VERSION%...
    dotnet tool install --global wix --version %WIX_VERSION% || (
        echo error: could not install the WiX Toolset
        popd & exit /b 1
    )
    set "WIX=%USERPROFILE%\.dotnet\tools\wix.exe"
)
"%WIX%" extension add -g WixToolset.UI.wixext/%WIX_VERSION% 2>nul

rem Stage the binaries, catalogues, runtime, licences and documentation, write the .wxs, and
rem validate it with the WiX compiler before the package is built.
python packaging\windows\wix_installer.py --version %VERSION% --target %TRIPLE% --check --wix "%WIX%" || (
    echo error: staging or WiX authoring failed
    popd & exit /b 1
)

rem -arch selects the package architecture; the per-file platform check happens at install time.
set "MSI=dist\AstroT-%VERSION%-windows-x86_64.msi"
if /i "%TRIPLE%"=="aarch64-pc-windows-msvc" set "MSI=dist\AstroT-%VERSION%-windows-arm64.msi"
if not exist "dist" mkdir "dist"
rem WiX resolves File/@Source and the WixVariable paths against the working directory: build
rem from the stage, where the .wxs and the payload sit, and write the MSI back under the root.
pushd "packaging\stage\windows" || (
    echo error: cannot enter the stage directory
    popd & exit /b 1
)
"%WIX%" build -ext WixToolset.UI.wixext -loc AstroT.wxl -arch %ARCH% -o "%ROOT%\%MSI%" AstroT.wxs || (
    echo error: wix build failed
    popd & popd & exit /b 1
)
popd

echo.
echo %MSI%
popd
endlocal
exit /b 0
