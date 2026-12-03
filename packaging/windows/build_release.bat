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

rem Compatibility entry point for the native release automation:
rem     packaging\windows\build_release.bat [workspace-version] [/arm64] [/clean-python]
rem The version must match Cargo.toml. The runtime is rebuilt on every invocation,
rem so /clean-python is accepted for compatibility and does not change the work.
rem /arm64 requires a native Windows ARM64 machine, Python and Rust compiler.
setlocal
set "TARGET=x86_64-pc-windows-msvc"
set "ASTROT_REQUESTED_VERSION="
for %%A in (%*) do (
    if /i "%%~A"=="/arm64" (
        set "TARGET=aarch64-pc-windows-msvc"
    ) else if /i "%%~A"=="/clean-python" (
        rem Runtime is always rebuilt by the native automation.
    ) else (
        if defined ASTROT_REQUESTED_VERSION (
            echo error: at most one workspace version may be specified
            exit /b 2
        )
        set "ASTROT_REQUESTED_VERSION=%%~A"
    )
)
where python >nul 2>&1 || (echo Python 3.10 or newer is required & exit /b 1)
if defined ASTROT_REQUESTED_VERSION (
    python -c "import os,sys; sys.path.insert(0,sys.argv[1]); from common import workspace_version; v=workspace_version(); print('Workspace version:',v); sys.exit(0 if os.environ['ASTROT_REQUESTED_VERSION']==v else 2)" "%~dp0..\..\dev\automation"
    if errorlevel 1 (echo error: the requested version must match Cargo.toml & exit /b 2)
)
python "%~dp0..\..\dev\automation\build_release.py" --target %TARGET%
exit /b %ERRORLEVEL%
