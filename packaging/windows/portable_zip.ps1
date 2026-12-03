# -----------------------------------------------------------------------------
# This file is part of AstroT, a Professional Astrophotography Processing Suite.
# Copyright (C) 2026 Fabio Tempera (Ft2801)
#
# AstroT is free software: you can redistribute it and/or modify it under the
# terms of the GNU General Public License as published by the Free Software
# Foundation, either version 3 of the License, or (at your option) any later
# version.
#
# AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
# WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
# A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License along with
# AstroT.  If not, see <https://www.gnu.org/licenses/>.
#
# -----------------------------------------------------------------------------
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------

# The portable archive of Windows and the checksums of the Windows packages:
#
#     packaging\windows\portable_zip.ps1 -Version v1.0.0 -Target x86_64-pc-windows-msvc
#     packaging\windows\portable_zip.ps1 -Version v1.0.0 -Target aarch64-pc-windows-msvc
#
# The archive carries the dist binaries, the catalogues, the AI bridges, the Python runtime and the
# licences, in the layout the application looks for (bin\ next to share\astrot\). The checksums of
# the archive and of the installer are written to dist\windows.SHA256SUMS.txt, for ARM64 to
# dist\windows-arm64.SHA256SUMS.txt.

param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Target
)
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..\..")

$bin = "target\$Target\dist"
foreach ($exe in @("astrot.exe", "astrot-cli.exe")) {
    if (-not (Test-Path "$bin\$exe")) { throw "$bin\$exe is missing; run cargo +stable build --locked --profile dist first" }
}
$arm64 = $Target -like "aarch64-*"
$python = if ($arm64) { "deps\python-arm64" } else { "deps\python" }
if (-not (Test-Path "$python\python.exe")) { throw "$python is missing; run packaging\python\setup_python.py first" }

$name = "AstroT-$Version-$Target"
$stage = "dist\.work\$name"
if (Test-Path "dist\.work") { Remove-Item -Recurse -Force "dist\.work" }
New-Item -ItemType Directory -Force -Path "$stage\bin", "$stage\share\astrot\scripts" | Out-Null
Copy-Item "$bin\astrot.exe", "$bin\astrot-cli.exe" "$stage\bin\"
# FFTW next to the executables, checked against the pinned build of the target first.
$fftwArch = if ($arm64) { "aarch64" } else { "x86_64" }
python packaging\windows\fetch_fftw.py --target $fftwArch --check
if ($LASTEXITCODE -ne 0) { throw "deps\fftw\$fftwArch is missing or altered; run python packaging\windows\fetch_fftw.py --target $fftwArch" }
Copy-Item "deps\fftw\$fftwArch\*.dll" "$stage\bin\"
Copy-Item -Recurse "deps\fftw\$fftwArch\licenses" "$stage\licenses"
foreach ($doc in @("README.md", "CHANGELOG.md", "BUILDING.md", "CONTRIBUTING.md", "CODE_OF_CONDUCT.md", "SECURITY.md", "LICENSE", "ATTRIBUTION.md", "NOTICE", "LICENSE-THIRD-PARTY.md", "data.lock")) {
    Copy-Item $doc "$stage\"
}
# Preserve the relative documentation links in README.md for users of the portable archive.
Copy-Item -Recurse "docs" "$stage\docs"
New-Item -ItemType Directory -Force -Path "$stage\packaging" | Out-Null
Copy-Item "packaging\README.md" "$stage\packaging\"
$dataDir = if ($env:ASTROT_PACKAGE_DATA_DIR) { $env:ASTROT_PACKAGE_DATA_DIR } else { "data" }
if (-not (Test-Path (Join-Path $dataDir "spcc-database"))) { throw "SPCC database missing in $dataDir" }
Copy-Item -Recurse $dataDir "$stage\share\astrot\data"
foreach ($bridge in @("astrot_onnx", "cosmic_bridge", "graxpert_bridge", "rar_worker", "starnet_converter")) {
    Copy-Item "scripts\$bridge.py" "$stage\share\astrot\scripts\"
}
Copy-Item "scripts\*.tss" "$stage\share\astrot\scripts\"
# Include hidden and system files and treat a failed directory copy as a packaging error.
robocopy $python "$stage\share\astrot\python" /E /COPY:DAT /DCOPY:DAT /XJ /R:2 /W:1 /NFL /NDL /NJH /NJS /NP
if ($LASTEXITCODE -ge 8) { throw "could not copy the Python runtime (robocopy exit $LASTEXITCODE)" }
Get-ChildItem -Recurse -Force -Directory -Filter "__pycache__" "$stage" | Remove-Item -Recurse -Force

$zip = "dist\$name.zip"
# Python writes standard forward-slash ZIP paths even under Windows PowerShell 5.1.
python packaging\windows\write_portable_zip.py "$stage" "$zip"
if ($LASTEXITCODE -ne 0) { throw "could not create the portable ZIP" }
Remove-Item -Recurse -Force "dist\.work"

$number = $Version.TrimStart("v")
$lines = @()
$setup = if ($arm64) { "AstroT_Setup_${number}_arm64.exe" } else { "AstroT_Setup_$number.exe" }
$sums = if ($arm64) { "dist\windows-arm64.SHA256SUMS.txt" } else { "dist\windows.SHA256SUMS.txt" }
foreach ($file in @($setup, "$name.zip")) {
    if (Test-Path "dist\$file") {
        $hash = (Get-FileHash "dist\$file" -Algorithm SHA256).Hash.ToLower()
        $lines += "$hash  $file"
    }
}
$lines | Out-File -Encoding ascii $sums
Get-Content $sums
