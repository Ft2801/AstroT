# Installers of AstroT

The professional installation of AstroT on the three desktop systems: a wizard on Windows, a signed
application bundle in a disk image on macOS, an AppImage and a Debian package on Linux. Every installer
carries the logo of the application, a wizard picture, the licence and the changelog, and registers the
desktop entry, the icon and the uninstaller of the system.

## What is here

| Path                          | Role                                                                                                        |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `scripts/make_assets.py`      | renders every icon and bitmap from `assets/logo-svg/Logo.png` and the Space Grotesk font of the application |
| `scripts/make_text_assets.py` | writes `generated/LICENSE.txt` and `generated/CHANGELOG.txt`, the plain text the Windows wizard shows       |
| `assets/AstroT.ico`           | multi-size icon of Windows (16 to 256 px)                                                                   |
| `assets/AstroT.icns`          | icon bundle of macOS (16 to 1024 px)                                                                        |
| `assets/astrot-*.png`         | hicolor icons of Linux (16 to 512 px)                                                                       |
| `assets/WizardImage.bmp`      | left panel of the Windows wizard, 164 x 314                                                                 |
| `assets/WizardSmallImage.bmp` | small picture of the pages of the wizard, 55 x 55                                                           |
| `assets/dmg-background.png`   | background of the macOS disk image, 660 x 430                                                               |
| `windows/astrot.iss`          | Inno Setup script: wizard picture, icon, licence page, changelog page, English and Italian                  |
| `windows/build_installer.bat` | stages the binaries and runs Inno Setup                                                                     |
| `macos/Info.plist.in`         | property list of the bundle: identifier, version, icon, document types                                      |
| `macos/package_macos.sh`      | bundles, signs, notarises and packs the disk image                                                          |
| `linux/astrot.desktop`        | desktop entry, in the five languages of the suite                                                           |
| `linux/AppRun`                | entry point of the AppImage, points the data lookup at the share directory                                  |
| `linux/package_linux.sh`      | builds the AppImage and the Debian package                                                                  |

## Build

From the root of the repository, after `cargo build --release -p astrot-app -p astrot-cli`:

```bash
# Windows (Inno Setup 6 in the PATH or in Program Files)
packaging\windows\build_installer.bat 1.0.0

# macOS, universal binary from the two release builds
packaging/macos/package_macos.sh 1.0.0 x86_64-apple-darwin aarch64-apple-darwin

# Linux
packaging/linux/package_linux.sh 1.0.0 x86_64
```

The results land in `dist/`: `AstroT_Setup_1.0.0.exe`, `AstroT-1.0.0-macos.dmg`,
`AstroT-1.0.0-x86_64.AppImage`, `astrot_1.0.0_amd64.deb`.

## What each installer does

**Windows.** The Inno Setup wizard shows the licence of the suite (the full GPL-3.0) before the installation
and the changelog on the page before it, opens with the logo on the left panel, offers English and Italian,
installs the two binaries in `Program Files\AstroT`, the catalogues in `data` next to `bin`, the documentation
in `docs`, and adds the Start menu entry, the optional desktop icon and the uninstaller. It requires Windows
10 or newer, 64 bit, and asks for elevation because it installs for every user of the machine (the dialog can
still install for the current user only).

**macOS.** `AstroT.app` carries the icon, the catalogues in `Contents/Resources/data` (the second directory
the data lookup of the binary searches), the documentation and the licence, and declares the project and image
types it opens. `lipo` merges the two architectures into one universal bundle. The disk image shows the
background with the arrow between the application and the `Applications` folder, and the build signs with
`CODESIGN_IDENTITY` when it is set (ad hoc otherwise) and notarises with `NOTARIZE_PROFILE`.

**Linux.** The AppImage is one file: `AppRun` points `ASTROT_DATA_DIR` at the bundled data and starts the
binary, and the image carries the desktop entry and the icons of every size. The Debian package installs the
same tree under `/usr`, refreshes the desktop database and the icon cache after the installation, and depends
on the libraries the binary links.

## The version

The three scripts take the version as their first argument and default to `1.0.0`. The release workflow passes
the tag of the release, so the name of the installer, the property list of the bundle and the control file of
the Debian package always carry the version of the binaries.

## The update feed

The application checks `https://github.com/Ft2801/AstroT/releases/latest` and downloads the asset whose name
matches the platform: `AstroT_Setup_*.exe` on Windows, `AstroT-*-macos.dmg` on macOS,
`AstroT-*-x86_64.AppImage` on Linux. The checksums of the assets of a release are published in
`SHA256SUMS.txt`, and the download is verified against that file before it can be started. The names of the
assets of this directory are chosen to match.
