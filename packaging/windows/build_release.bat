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
rem Prominent Notice of Modification and Original Copyright
rem -----------------------------------------------------------------------------
rem This file is an original work of AstroT: no code of another suite is
rem incorporated in it.
rem -----------------------------------------------------------------------------

rem The complete Windows release of AstroT in one command, the same steps the release workflow
rem runs on GitHub:
rem
rem     packaging\windows\build_release.bat [version] [/arm64] [/clean-python]
rem
rem  1. checks the tools: Rust with the target, the Visual C++ build tools (with the ARM64 ones
rem     and clang for /arm64), Python 3 and Inno Setup 6;
rem  2. builds astrot.exe and astrot-cli.exe with the dist profile (fat LTO, one code generation
rem     unit, symbols stripped) and the static C runtime, for the baseline of every 64-bit
rem     Windows 10 and 11 PC (x86-64) or of every Windows 11 on ARM PC (/arm64,
rem     aarch64-pc-windows-msvc, from an x86-64 PC as well);
rem  3. verifies the machine of the executables, that they import no Visual C++ runtime DLL and,
rem     when this PC can run them, that they start;
rem  4. builds the Python runtime of the AI tools in deps\python, deps\python-arm64 for /arm64
rem     (kept when it passes its check, rebuilt with /clean-python), with the Visual C++ runtime
rem     it needs next to python.exe;
rem  5. builds dist\AstroT_Setup_<version>.exe (AstroT_Setup_<version>_arm64.exe) and the portable
rem     archive, and writes their SHA-256.
rem The packages carry the FFTW libraries next to astrot.exe (packaging\windows\fetch_fftw.py, pinned
rem by SHA-256): on x86_64 the build Siril 1.4.4 ships, so the Fourier tools give Siril's numbers; on
rem ARM64 the build of MSYS2 CLANGARM64.
rem
rem The version defaults to the one of Cargo.toml.
setlocal enabledelayedexpansion

set "ROOT=%~dp0..\.."
pushd "%ROOT%" || exit /b 1
set "TRIPLE=x86_64-pc-windows-msvc"

set "VERSION="
set "CLEAN_PYTHON=0"
for %%A in (%*) do (
    if /i "%%~A"=="/clean-python" (
        set "CLEAN_PYTHON=1"
    ) else if /i "%%~A"=="/arm64" (
        set "TRIPLE=aarch64-pc-windows-msvc"
    ) else (
        set "VERSION=%%~A"
    )
)
set "OUT=target\%TRIPLE%\dist"
set "ARCH=x86_64"
set "PYDIR=deps\python"
set "SUMS=windows.SHA256SUMS.txt"
if /i "%TRIPLE%"=="aarch64-pc-windows-msvc" (
    set "ARCH=aarch64"
    set "PYDIR=deps\python-arm64"
    set "SUMS=windows-arm64.SHA256SUMS.txt"
)
rem An x86-64 PC cannot start ARM64 programs; Windows on ARM starts both.
set "RUNS_HERE=1"
if "%ARCH%"=="aarch64" if /i not "%PROCESSOR_ARCHITECTURE%"=="ARM64" if /i not "%PROCESSOR_ARCHITEW6432%"=="ARM64" set "RUNS_HERE=0"

echo [1/7] Checking the tools
where cargo >nul 2>&1 || (echo error: cargo was not found, install Rust from https://rustup.rs & goto fail)
where python >nul 2>&1 || (echo error: python was not found, install Python 3 from https://www.python.org & goto fail)
rustup target list --installed | findstr /x "%TRIPLE%" >nul || (
    echo installing the Rust target %TRIPLE%
    rustup target add %TRIPLE% || goto fail
)
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" (echo error: the Visual Studio Build Tools are missing, install them with the C++ workload & goto fail)
set "ISCC="
if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if "%ISCC%"=="" (
    where ISCC.exe >nul 2>&1 || (echo error: Inno Setup 6 is missing, install it from https://jrsoftware.org/isdl.php & goto fail)
)
if not exist "data\spcc-database" (echo error: data\spcc-database is missing & goto fail)
if "%VERSION%"=="" (
    for /f "usebackq delims=" %%V in (`python -c "import re;print(re.search(r'(?m)^version = .([0-9.]+).', open('Cargo.toml').read()).group(1))"`) do set "VERSION=%%V"
)
if "%VERSION%"=="" (echo error: the version could not be read from Cargo.toml & goto fail)
echo AstroT %VERSION% for %TRIPLE%

echo [2/7] Building the dist binaries (fat LTO, static C runtime)
cargo build --profile dist --locked -p astrot-app -p astrot-cli --target %TRIPLE% || goto fail

echo [3/7] Verifying the executables
python packaging\scripts\check_binaries.py windows "%OUT%" || goto fail
if "%RUNS_HERE%"=="1" (
    "%OUT%\astrot-cli.exe" --version || goto fail
) else (
    echo %OUT%\astrot-cli.exe is ARM64 code, it does not start on this PC
)

echo [4/7] Preparing the Python runtime of the AI tools
set "PY_OK=0"
if "%CLEAN_PYTHON%"=="0" if exist "%PYDIR%\python.exe" (
    python packaging\python\setup_python.py --target %ARCH% --check >nul 2>&1 && set "PY_OK=1"
)
if "%PY_OK%"=="1" (
    echo %PYDIR% passes its check, kept
) else (
    python packaging\python\setup_python.py --target %ARCH% || goto fail
)

echo [5/7] Preparing the FFTW libraries
python packaging\windows\fetch_fftw.py --target %ARCH% --check >nul 2>&1 && (echo deps\fftw\%ARCH% passes its check, kept) || (
    python packaging\windows\fetch_fftw.py --target %ARCH% || goto fail
)

echo [6/7] Building the installer
call packaging\windows\build_installer.bat %VERSION% %TRIPLE% || goto fail

echo [7/7] Building the portable archive and the checksums
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\portable_zip.ps1 -Version "v%VERSION%" -Target %TRIPLE% || goto fail

echo.
echo The Windows release of AstroT %VERSION% is in dist\:
set "SETUP=AstroT_Setup_%VERSION%.exe"
if "%ARCH%"=="aarch64" set "SETUP=AstroT_Setup_%VERSION%_arm64.exe"
dir /b dist\!SETUP! dist\AstroT-v%VERSION%-%TRIPLE%.zip dist\%SUMS%
popd
endlocal
exit /b 0

:fail
echo.
echo error: the Windows release was not built
popd
endlocal
exit /b 1
