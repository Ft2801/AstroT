# Building AstroT from Source

This document provides complete instructions for building the AstroT desktop application (`astrot`) and
the headless command-line tool (`astrot-cli`) on all supported platforms, and for assembling the
installers. Read the section that applies to your operating system.

## Table of Contents

- [Prerequisites](#prerequisites)
- [Build Profiles](#build-profiles)
- [Windows (x86_64 and ARM64)](#windows-x86_64-and-arm64)
- [macOS (Apple Silicon and Intel)](#macos-apple-silicon-and-intel)
- [Linux (x86_64 and ARM64)](#linux-x86_64-and-arm64)
- [Verifying the Build](#verifying-the-build)
- [Release Packages](#release-packages)
  - [The Python Runtime of the AI Tools](#the-python-runtime-of-the-ai-tools)
  - [Binary Verification](#binary-verification)
- [Supported Systems](#supported-systems)
- [Troubleshooting](#troubleshooting)

## Prerequisites

| Software        | Minimum Version     | Notes                                                                                          |
| --------------- | ------------------- | ---------------------------------------------------------------------------------------------- |
| Rust            | 1.85 (edition 2024) | Install with [rustup](https://rustup.rs/): `rustup install stable && rustup default stable`    |
| rustfmt, clippy | Bundled with Rust   | Used by the verification gate: `rustup component add rustfmt clippy`                           |
| C toolchain     | Any recent          | Visual Studio Build Tools on Windows, Xcode Command Line Tools on macOS, GCC or Clang on Linux |
| Python          | 3 (any recent)      | The data, translation and packaging scripts; Pillow for the installer pictures                 |
| Git             | Any recent          | [git-scm.com](https://git-scm.com/)                                                            |

No other language toolchain is required: every codec and algorithm is pure Rust or vendored C built by
the build scripts of the crates.

## Build Profiles

| Profile   | Command                      | Use                                                                                             |
| --------- | ---------------------------- | ----------------------------------------------------------------------------------------------- |
| `dev`     | `cargo build`                | Development: fast incremental builds, optimised dependencies                                    |
| `release` | `cargo build --release`      | Local testing of an optimised build, compiled in parallel                                       |
| `dist`    | `cargo build --profile dist` | Every distributed package: fat LTO, one code generation unit, `opt-level = 3`, symbols stripped |

The installers and archives are built only from the `dist` profile: every packaging script looks for
the binaries in `target/<triple>/dist` and refuses to run without them, and
`packaging/scripts/check_binaries.py` refuses any other folder.

No profile sets `target-cpu`: the binaries run on every processor of their target triple. The element
kernels of `astrot-par` (which every per-pixel loop of the suite goes through) are compiled once more
for AVX2 with FMA and for SSE4.1 on x86-64, and for NEON on AArch64, and the processor picks the widest
set it supports on the first call (the `multiversion` crate). The results are the same bit for bit on
every set. Panics keep unwinding in every profile, since the application catches them around every
tool.

## Windows (x86_64 and ARM64)

Requirements: Windows 10 or 11, 64 bit; the Visual Studio Build Tools with the C++ workload and the
Windows SDK; Inno Setup 6 for the installer ([jrsoftware.org](https://jrsoftware.org/isdl.php)).

Development build:

```powershell
cargo build --release -p astrot-app -p astrot-cli
.\target\release\astrot.exe
```

Complete release (installer, portable archive and checksums) in one command:

```powershell
packaging\windows\build_release.bat
```

The script checks the tools, builds the `dist` binaries for `x86_64-pc-windows-msvc`, verifies them,
prepares the Python runtime of the AI tools and the FFTW libraries, builds
`dist\AstroT_Setup_<version>.exe` and the portable archive, and writes `dist\windows.SHA256SUMS.txt`.
The version is read from `Cargo.toml`; a version can be given as the first argument, and
`/clean-python` rebuilds the Python runtime from scratch. The release workflow runs the same script.

Windows on ARM (Windows 11 on ARM64 processors) has its own packages:

```powershell
packaging\windows\build_release.bat /arm64
```

builds `aarch64-pc-windows-msvc`, `dist\AstroT_Setup_<version>_arm64.exe` (installs only on Windows on
ARM), the portable archive of that triple and `dist\windows-arm64.SHA256SUMS.txt`. It needs the Rust
target (`rustup target add aarch64-pc-windows-msvc`, the script adds it), the components "MSVC ARM64
build tools" and "C++ Clang compiler for Windows" of the Visual Studio Build Tools (`ring` compiles
its ARM64 code with clang). It runs on an ARM64 PC or on an x86-64 one: there the executables are
cross-compiled and only checked (machine, imported DLLs), since they cannot start. The Python runtime
of the AI tools goes to `deps\python-arm64` (`python packaging\python\setup_python.py --target
aarch64`): pyerfa and sep publish no ARM64 wheel for Windows, so their pinned source archives are
compiled by the full CPython of NuGet (`pythonarm64`; from an x86-64 PC the x64 `python` package
cross-compiles with the ARM64 import library, as cibuildwheel does), and Windows on ARM takes the CPU
build of ONNX Runtime and OpenCV 5.1, the first with ARM64 wheels. The release workflow builds the
ARM64 packages natively on the `windows-11-arm` runner. The x86-64 installer also runs on Windows 11
on ARM, under its x64 emulation.

The x86_64 executables are linked by `rust-lld` (`.cargo/config.toml`), the LLVM linker that ships
with Rust and links on all the cores; the ARM64 ones by the linker of Visual Studio.

The executables use the hybrid C runtime configured in `.cargo/config.toml` (static Visual C++
runtime with the system Universal C Runtime `ucrtbase.dll` built into Windows 10 and 11), so they
need no Visual C++ Redistributable while matching the system math runtime used by Python, NumPy and
Siril. They are built for the x86-64 baseline of the target, so they run on every 64-bit processor.
The Python runtime carries the Visual C++ runtime its native modules load next to `python.exe`.

The x86_64 packages also carry FFTW 3.3.11 next to the executables (`libfftw3f-3.dll`,
`libfftw3f_omp-3.dll`, `libgomp-1.dll`, `libwinpthread-1.dll`). `python packaging\windows\fetch_fftw.py`
downloads the pinned MSYS2 UCRT64 packages into `deps\fftw\x86_64` and checks every file by SHA-256: the
two FFTW libraries and `libgomp` are byte for byte the ones Siril 1.4.4 ships, which is what makes the
Fourier tools (`fftd`, `ffti`, `wiener`, `rl`, `sb`, the blind PSF estimators) give Siril's numbers.
`--check` only verifies an existing folder. For tests, `ASTROT_FFTW_DIR` points the application at a
folder holding these files; without them AstroT uses its own transforms. The ARM64 packages carry the
build of MSYS2 CLANGARM64 (`fetch_fftw.py --target aarch64`: the library and its POSIX threads
variant; there is no Siril build for that architecture to match).

On Linux and macOS, `bash packaging/scripts/build_fftw.sh <target triple>` builds FFTW 3.3.11 from the
official source (pinned by SHA-256) into `deps/fftw/<triple>`: single precision, POSIX threads, the
SIMD kernels of the architecture, `$ORIGIN` run path on Linux, macOS 11 and `@loader_path` install
names on macOS. `package_linux.sh` puts the libraries in `usr/lib/astrot` and `package_macos.sh` in
`Contents/Frameworks`, where the application looks for them; the release workflow runs the build
before packaging.

## macOS (Apple Silicon and Intel)

Requirements: macOS 13 or newer to build, Xcode Command Line Tools (`xcode-select --install`). The
packages run on macOS 11 or newer.

```bash
cargo build --release -p astrot-app -p astrot-cli
```

Release package of one architecture:

```bash
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --profile dist --locked -p astrot-app -p astrot-cli --target aarch64-apple-darwin
python3 packaging/scripts/check_binaries.py macos target/aarch64-apple-darwin/dist --arch arm64 --min-macos 11.0
python3 packaging/python/setup_python.py
packaging/macos/package_macos.sh 1.0.0 aarch64-apple-darwin
```

The disk image is `dist/AstroT-<version>-macos-arm64.dmg` (Apple Silicon) or
`dist/AstroT-<version>-macos-x86_64.dmg` (Intel, built on an Intel Mac with `x86_64-apple-darwin`).
Each one carries the Python runtime of its architecture. Giving both triples to `package_macos.sh`
builds one universal image instead, with both runtimes.

The application and every library of the Python runtime are signed ad hoc. With `CODESIGN_IDENTITY`
set, they are signed with that Developer ID and the hardened runtime; with `NOTARIZE_PROFILE` set, the
disk image is notarised and stapled.

## Linux (x86_64 and ARM64)

Native build prerequisites (Debian and Ubuntu names):

```bash
sudo apt-get install -y build-essential pkg-config libxkbcommon-dev libwayland-dev
```

Fedora equivalents: `gcc gcc-c++ pkgconf libxkbcommon-devel wayland-devel`.

```bash
cargo build --release -p astrot-app -p astrot-cli
./target/release/astrot
```

Release packages:

```bash
cargo build --profile dist --locked -p astrot-app -p astrot-cli --target x86_64-unknown-linux-gnu
python3 packaging/scripts/check_binaries.py linux target/x86_64-unknown-linux-gnu/dist --max-glibc 2.31
python3 packaging/python/setup_python.py
packaging/linux/package_linux.sh 1.0.0 x86_64 x86_64-unknown-linux-gnu
```

The script builds the AppImage (with `appimagetool`) and the Debian package (with `dpkg-deb`). The
release workflow builds both architectures inside a Debian 11 container, so the packages require glibc
2.31 or newer; a package built on a newer system requires the glibc of that system, and the Debian
package states it in its dependencies.

At run time the desktop binary loads the system OpenGL (Mesa), X11/XKB or Wayland client libraries.
`astrot-cli` does not need them for off-screen work.

## Verifying the Build

```bash
cargo xtask ci
./target/release/astrot-cli --version
./target/release/astrot-cli commands | head
```

`cargo xtask ci` runs the formatting, style, layering, asset, header and translation checks, clippy,
the test suites and the build of the binaries.

## Release Packages

The release workflow (`.github/workflows/release.yml`) builds every package natively on its own
system on every push to `main` (packages kept as workflow artifacts) and publishes them when it is
dispatched by hand with a version tag:

| Runner                        | Target                      | Packages                                                                     |
| ----------------------------- | --------------------------- | ---------------------------------------------------------------------------- |
| `windows-2022`                | `x86_64-pc-windows-msvc`    | `AstroT_Setup_<version>.exe`, portable `.zip`                                |
| `windows-11-arm`              | `aarch64-pc-windows-msvc`   | `AstroT_Setup_<version>_arm64.exe`, portable `.zip`                          |
| `macos-15`                    | `aarch64-apple-darwin`      | `AstroT-<version>-macos-arm64.dmg`, `.tar.gz`                                |
| `macos-15-intel`              | `x86_64-apple-darwin`       | `AstroT-<version>-macos-x86_64.dmg`, `.tar.gz`                               |
| `ubuntu-24.04`, Debian 11     | `x86_64-unknown-linux-gnu`  | `AstroT-<version>-x86_64.AppImage`, `astrot_<version>_amd64.deb`, `.tar.gz`  |
| `ubuntu-24.04-arm`, Debian 11 | `aarch64-unknown-linux-gnu` | `AstroT-<version>-aarch64.AppImage`, `astrot_<version>_arm64.deb`, `.tar.gz` |

Each job runs the test suite on its target, builds the `dist` binaries, verifies them, builds and
self-tests the Python runtime, builds the packages and starts the finished package once: the Windows setup is installed silently and the
installed application started, the macOS disk image is mounted and its signature verified, the
AppImage is started and the Debian package installed. The `publish` job writes one `SHA256SUMS.txt` for
the whole release, the file the update check of the application reads before it offers a package.

The portable archives carry the same layout:

```
AstroT-<tag>-<target>/
  bin/astrot            desktop application
  bin/astrot-cli        headless tool
  share/astrot/data/    offline catalogues, SPCC database, spectral library
  share/astrot/python/  Python runtime of the AI tools
  share/astrot/scripts/ AI bridges
  README.md  CHANGELOG.md  BUILDING.md  CONTRIBUTING.md  CODE_OF_CONDUCT.md  SECURITY.md
  LICENSE  LICENSE-THIRD-PARTY.md  ATTRIBUTION.md  NOTICE  data.lock
  docs/                 architecture, control-protocol and model documentation
  packaging/README.md   package-assembly guide
```

The icons and the pictures of the installers are rendered by `packaging/scripts/make_assets.py` from
`assets/images/logo.png`, so a change of the logo reaches every installer in one run.

### The Python Runtime of the AI Tools

GraXpert, StarNet, the Aberration Remover and Cosmic Clarity run through the Python bridges of
`scripts/`, which need numpy, tifffile, astropy and ONNX Runtime. Every package of AstroT carries its
own interpreter with them, so a user installs nothing:

```bash
python packaging/python/setup_python.py           # build deps/python for this system
python packaging/python/setup_python.py --check   # import every module of the bridges
```

The script downloads CPython 3.13.17 (the embeddable package of python.org on Windows, the relocatable
build of python-build-standalone on macOS and Linux), checks it against the pinned SHA-256, and
installs `packaging/python/requirements.txt` as binary wheels: ONNX Runtime DirectML on Windows (any
AMD, Intel or NVIDIA GPU), ONNX Runtime on Linux and macOS. On Windows it also copies the Visual C++
runtime next to `python.exe`, from the redistributable folder of the Visual Studio installation.

The installers copy `deps/python` and the bridges next to the application: `{app}\python` and
`{app}\scripts` on Windows, `Contents/Resources/python-<arch>` and `Contents/Resources/scripts` on
macOS, `share/astrot/python` and `share/astrot/scripts` on Linux and in the portable archives.
AstroT runs the interpreter it finds there unless `core.python_exe` or `ASTROT_PYTHON` names another
one; a development build uses `deps/python` of the checkout.

### Binary Verification

`packaging/scripts/check_binaries.py` checks the `dist` binaries before they are packaged:

| System  | Check                                                                                                                         |
| ------- | ----------------------------------------------------------------------------------------------------------------------------- |
| Windows | x86-64 PE32+ executables that import no Visual C++ Redistributable DLL (the system UCRT is linked dynamically via hybrid CRT) |
| macOS   | The expected architecture, only system libraries and frameworks (Little CMS is compiled statically), and minimum macOS 11.0   |
| Linux   | Only desktop libraries, and no glibc symbol newer than the one promised                                                       |

## Supported Systems

| System  | Versions                                                                              | Architectures                         |
| ------- | ------------------------------------------------------------------------------------- | ------------------------------------- |
| Windows | 10 and 11 (x86_64), 11 (ARM64)                                                        | x86_64, ARM64                         |
| macOS   | 11 (Big Sur) or newer                                                                 | Apple Silicon (arm64), Intel (x86_64) |
| Linux   | glibc 2.31 or newer: Ubuntu 20.04, Debian 11, Fedora 32, openSUSE Leap 15.3 and later | x86_64, ARM64 (aarch64)               |

The graphical interface requires OpenGL 2.0 or newer. When the window cannot be created, AstroT shows
the reason in a message and saves it in `startup-error.log` in its data folder.

## Troubleshooting

- **`linker cc not found`**: install the C toolchain (`build-essential` on Linux, the Xcode Command
  Line Tools on macOS); several crates vendor small C libraries.
- **The window does not open on Linux**: install the Mesa OpenGL drivers and, on Wayland sessions, the
  Wayland client libraries; `LIBGL_ALWAYS_SOFTWARE=1 astrot` is a software fallback.
- **The window does not open on Windows**: install the latest driver of the graphics card; in a
  virtual machine or a remote desktop session, enable 3D acceleration.
- **Out of memory while compiling**: Cargo builds on every logical core; the `dist` profile links in
  one unit and needs several gigabytes of memory. Lower the parallelism with `CARGO_BUILD_JOBS=2`.
- **Gatekeeper on macOS**: packages signed ad hoc open with a right click on the application and
  **Open** the first time.
