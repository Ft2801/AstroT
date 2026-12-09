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
where python >nul 2>&1 || (echo Python 3.10+ is required & exit /b 1)
python "%~dp0build_release.py" --target aarch64-pc-windows-msvc %*
exit /b %ERRORLEVEL%
