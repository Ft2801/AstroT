# Installers of AstroT

This directory contains the installers of AstroT for the three desktop systems: a native Windows
Installer package (`.msi`) on Windows, a signed application bundle in a disk image on macOS, an
AppImage and a Debian package on Linux. Every package carries the logo, the licence and the
changelog; the platform packages also carry the desktop entry and icons, and the Windows MSI
installs the uninstaller and can create a desktop shortcut.

## What is here

| Path                          | Role                                                                                                      |
| ----------------------------- | --------------------------------------------------------------------------------------------------------- |
| `scripts/make_assets.py`      | renders every icon and bitmap from `assets/images/logo.png` and the Space Grotesk font of the application |
| `scripts/make_text_assets.py` | writes `generated/LICENSE.txt`, `LICENSE.rtf` and `CHANGELOG.txt`, the pages the Windows MSI shows        |
| `assets/AstroT.ico`           | multi-size icon of Windows (16 to 256 px)                                                                 |
| `assets/AstroT.icns`          | icon bundle of macOS (16 to 1024 px)                                                                      |
| `assets/astrot-*.png`         | hicolor icons of Linux (16 to 512 px)                                                                     |
| `assets/wix-banner.bmp`       | plain white banner of the Windows MSI wizard, 493 x 58                                                    |
| `assets/wix-dialog.bmp`       | welcome page of the MSI wizard: the logo and the version, 493 x 312                                       |
| `assets/wix-finish.bmp`       | finish page of the MSI wizard: the splash look and the version, 493 x 312                                 |
| `windows/wix_installer.py`    | stages the installation and writes the WiX source of the MSI                                              |
| `windows/build_installer.bat` | stages the binaries and runs the WiX Toolset                                                              |
| `macos/Info.plist.in`         | property list of the bundle: identifier, version, icon, document types                                    |
| `macos/package_macos.sh`      | bundles, signs, notarises and packs the disk image                                                        |
| `linux/astrot.desktop`        | desktop entry, in the five languages of the suite                                                         |
| `linux/AppRun`                | entry point of the AppImage, points the data lookup at the share directory                                |
| `linux/package_linux.sh`      | builds the AppImage and the Debian package                                                                |

## Build

The installers carry only binaries of the `dist` profile (`cargo +stable build --locked --profile dist`: fat LTO, one
code generation unit, symbols stripped), verified by `scripts/check_binaries.py`, and the Python runtime
of `packaging/python/setup_python.py`. From the root of the repository:

```bash
# Windows x86_64 or Windows ARM64, from the corresponding native machine
# (use a PowerShell or cmd prompt for the .bat commands)
.\dev\automation\build-windows-x86_64.bat
.\dev\automation\build-windows-arm64.bat

# macOS: run the command matching the native machine
bash dev/automation/build-macos-intel.sh
bash dev/automation/build-macos-apple-silicon.sh

# Linux: run the command matching the native machine
bash dev/automation/build-linux-x86_64.sh
bash dev/automation/build-linux-aarch64.sh
```

Each command uses the workspace version, runs the native tests, builds the `dist` binaries, verifies
them, prepares the runtime and FFTW, and builds and checks the packages. The previous Windows
`packaging\windows\build_release.bat` entry point delegates to the same automation. See
[BUILDING.md](../BUILDING.md) and `dev/automation/README.md` in the source checkout for
prerequisites and local versus GitHub checks.

The results land in `dist/`: `AstroT_Setup_1.0.5.msi`, `AstroT_Setup_1.0.5_arm64.msi`, `AstroT-1.0.5-macos-arm64.dmg`,
`AstroT-1.0.5-macos-x86_64.dmg`, `AstroT-1.0.5-x86_64.AppImage`, `astrot_1.0.5_amd64.deb` and the ARM64
packages of Linux. See [BUILDING.md](../BUILDING.md) for the complete steps.

## What each installer does

**Windows.** The MSI is a native Windows Installer package and nothing is left behind outside the
package. Its wizard shows the licence of the suite
(the full GPL-3.0) before the installation, uses the logo and the same pictures as the other installers,
installs the two binaries in `Program Files\AstroT\bin`, the catalogues in `data` next to `bin`, the
documentation and the licences in `docs`, and adds the Start menu entry, the optional desktop icon and a
standard Windows uninstaller (Apps & features). It requires Windows 10 or newer on x86-64 and Windows 11
on ARM, 64 bit; a newer package replaces the previous version before copying anything (`MajorUpgrade`).
The package is built with the WiX Toolset 5, installed as a .NET tool by the build script.

**macOS.** `AstroT.app` carries the icon, the catalogues in `Contents/Resources/data` (the second directory
the data lookup of the binary searches), the documentation and the licence, and declares the project and image
types it opens. Each disk image carries the binaries and the Python runtime of one architecture (two
triples make one universal bundle with `lipo`). The disk image shows the
background with the arrow between the application and the `Applications` folder, and the build signs with
`CODESIGN_IDENTITY` when it is set (ad hoc otherwise) and notarises with `NOTARIZE_PROFILE`.

**Linux.** The AppImage is one file: `AppRun` points `ASTROT_DATA_DIR` at the bundled data and starts the
binary, and the image carries the desktop entry and the icons of every size. The Debian package installs the
same tree under `/usr`, refreshes the desktop database and the icon cache after the installation, and depends
on the glibc of the system that built it (2.31 for the release packages, built in a Debian 11 container).

## The version

The native automation reads the version from `[workspace.package]` in `Cargo.toml` and passes it to
the lower-level packaging scripts. On a push to `main` the release workflow builds the same commit
while the CI tests it; the corresponding `v<version>` release is published or replaced only after
both final gates. See `dev/automation/README.md` in the source checkout for the publication policy.

## The update feed

The application checks `https://github.com/Ft2801/AstroT/releases/latest` and downloads the asset whose name
matches the platform and its architecture: `AstroT-*-windows-x86_64.msi` or `AstroT-*-windows-arm64.msi` on Windows,
`AstroT-*-macos-arm64.dmg` or `AstroT-*-macos-x86_64.dmg` on macOS, `AstroT-*-linux-x86_64.deb` or `AstroT-*-linux-arm64.deb` on
Linux. The checksums of the assets of a release are published in
`SHA256SUMS.txt`, and the download is verified against that file before it can be started. The names of the
assets of this directory are chosen to match.

The update window shows the whole `CHANGELOG.md` of the release (the notes of the release when the file
cannot be read). On Windows "Update Now" downloads the MSI, verifies it, closes AstroT and runs the package
with a progress bar only (`msiexec /i <package> /passive AUTOLAUNCH=1`): the licence was accepted at the first
installation, there is no wizard and no final page, and AstroT starts again once the files are in place. The
verbose log of the installation is written next to the downloaded package (`<package>.install.log`).
