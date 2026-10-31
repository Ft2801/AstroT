# Building AstroT from Source

How to build the AstroT desktop application (`astrot`) and the headless command tool (`astrot-cli`), and how the installers of the three
systems are assembled.

## Table of Contents

- [Prerequisites](#prerequisites)
- [Windows (x86_64)](#windows-x86_64)
- [macOS (Apple Silicon and Intel)](#macos-apple-silicon-and-intel)
- [Linux (x86_64)](#linux-x86_64)
- [Verifying the build](#verifying-the-build)
- [Installers](#installers)
  - [The Python runtime of the AI tools](#the-python-runtime-of-the-ai-tools)
- [Troubleshooting](#troubleshooting)

## Prerequisites

All platforms:

- **Rust stable 1.85 or newer** (edition 2024 target), installed via [rustup](https://rustup.rs/):
  `rustup install stable && rustup default stable`
- The components used by the verification gate: `rustup component add rustfmt clippy`

No other language toolchain is required: every codec and algorithm is pure Rust or vendored C built by the crates' build scripts.

## Windows (x86_64)

Requirements: Windows 10 or newer, 64 bit, the Visual Studio Build Tools with the C++ workload and the Windows SDK (the
`x86_64-pc-windows-msvc` target links against them).

```powershell
cargo build --release -p astrot-app -p astrot-cli
.\target\release\astrot.exe
.\target\release\astrot-cli.exe
```

## macOS (Apple Silicon and Intel)

Requirements: macOS 13 (Ventura) or newer, Xcode Command Line Tools (`xcode-select --install`). No Homebrew dependencies are needed.

```bash
# Apple Silicon (host build)
cargo build --release -p astrot-app -p astrot-cli

# Intel Mac cross-build from an Apple Silicon host (or vice versa):
rustup target add x86_64-apple-darwin        # on an arm64 host
cargo build --release -p astrot-app -p astrot-cli --target x86_64-apple-darwin

rustup target add aarch64-apple-darwin       # on an Intel host
cargo build --release -p astrot-app -p astrot-cli --target aarch64-apple-darwin
```

AstroT opens one OpenGL window through the system frameworks; no extra runtime libraries are required and the binaries are portable across
machines with the same CPU architecture.

## Linux (x86_64)

Native build prerequisites (Debian/Ubuntu names):

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libxkbcommon-dev libwayland-dev
```

Fedora equivalents: `gcc gcc-c++ pkgconf libxkbcommon-devel wayland-devel`.

```bash
cargo build --release -p astrot-app -p astrot-cli
./target/release/astrot          # desktop application (needs a display or Wayland session)
./target/release/astrot-cli      # headless; also works over SSH without a display
```

At runtime the desktop binary loads the system OpenGL (Mesa), X11/XKB or Wayland client libraries. `astrot-cli` does not need them for
offscreen work (snapshots are rasterised by AstroT's own software renderer).

## Verifying the build

```bash
cargo xtask ci                     # fmt, style, layers, assets, headers, translations, clippy, tests, build
./target/release/astrot-cli --version
./target/release/astrot-cli commands | head
```

A successful gate prints the number of registered commands and the number of passing tests.

## Installers

The release workflow (`.github/workflows/release.yml`) builds the targets natively on the runners and turns each one into the installer of
its system (`packaging/README.md`):

| Runner         | Target                     | Installer                                                        |
| -------------- | -------------------------- | ---------------------------------------------------------------- |
| `windows-2022` | `x86_64-pc-windows-msvc`   | `AstroT_Setup_<version>.exe` (Inno Setup)                        |
| `macos-15-intel` | `x86_64-apple-darwin`    | `AstroT-<version>-macos.dmg` (universal bundle)                  |
| `macos-14`     | `aarch64-apple-darwin`     | the same disk image, merged with `lipo`                          |
| `ubuntu-22.04` | `x86_64-unknown-linux-gnu` | `AstroT-<version>-x86_64.AppImage`, `astrot_<version>_amd64.deb` |

Next to the installers the workflow publishes the portable archives of `dev/scripts/package_release.sh`:

```
AstroT-<tag>-<target>/
  bin/astrot            # desktop application
  bin/astrot-cli        # headless tool
  share/astrot/data/    # offline catalogues, SPCC database, spectral library
  LICENSE  LICENSE-THIRD-PARTY.md  ATTRIBUTION.md  NOTICE  README.md
```

The checksums of every package of a release are published together in `SHA256SUMS.txt`, the file the update check of the application reads
before it offers an installer.

To reproduce a package locally:

```bash
cargo build --release -p astrot-app -p astrot-cli
python3 packaging/python/setup_python.py      # the Python runtime of the AI bridges, in deps/python
dev/scripts/package_release.sh "$(git describe --tags --always)" "$(rustc -vV | awk '/host/{print $2}')"

# the installers, one script per system
packaging\\windows\\build_installer.bat 1.0.0
packaging/macos/package_macos.sh 1.0.0 "$(rustc -vV | awk '/host/{print $2}')"
packaging/linux/package_linux.sh 1.0.0 x86_64
ls dist/
```

The icons and the pictures of the installers are not hand-drawn assets: `packaging/scripts/make_assets.py` renders them from
`assets/logo-svg/Logo.png`, so a change of the logo reaches the wizard of Windows, the disk image of macOS and the icons of Linux in one
run.

### The Python runtime of the AI tools

GraXpert, StarNet, the aberration remover and Cosmic Clarity run through the Python bridges of
`scripts/`, which need numpy, tifffile, astropy and ONNX Runtime. Every package of AstroT carries
its own interpreter with them, so a user installs nothing:

```bash
python packaging/python/setup_python.py           # build deps/python for this system
python packaging/python/setup_python.py --check   # import every module of the bridges
```

The script downloads CPython 3.13.17 (the embeddable package of python.org on Windows, the
relocatable build of python-build-standalone on macOS and Linux), checks it against the pinned
SHA-256, and installs `packaging/python/requirements.txt` as binary wheels: ONNX Runtime DirectML
on Windows (any AMD, Intel or NVIDIA GPU), ONNX Runtime on Linux and macOS. 3.13 is the newest
CPython that has ONNX Runtime wheels on all four targets (macOS on Intel stops at 3.13).

The installers copy `deps/python` and the four bridges next to the application: `{app}\python`
and `{app}\scripts` on Windows, `Contents/Resources/python-<arch>` (one per architecture of the
universal bundle) and `Contents/Resources/scripts` on macOS, `share/astrot/python` and
`share/astrot/scripts` on Linux and in the portable archives. AstroT runs the interpreter it finds
there unless `core.python_exe` or `ASTROT_PYTHON` names another one; a development build uses
`deps/python` of the checkout.

## Troubleshooting

- **`linker cc not found`** - install the C toolchain (`build-essential` on Linux, Xcode CLT on macOS); several crates vendor small C
  libraries.
- **Window fails to open on Linux** - install the Mesa OpenGL drivers and, on Wayland sessions, the `wayland` client libraries;
  `LIBGL_ALWAYS_SOFTWARE=1 astrot` is a valid software fallback.
- **Distribution builds** - the release workflow optimises the whole program at once with `CARGO_PROFILE_RELEASE_LTO=fat` and
  `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`; set the same two variables to reproduce a distributed binary locally. Without them a release
  build compiles in parallel and links in seconds.
- **Out of memory while compiling** - Cargo builds on every logical core; on a machine with little RAM, lower the parallelism with
  `CARGO_BUILD_JOBS=2`.
- **Signing or Gatekeeper on macOS** - the packages are unsigned by default; on first launch, right-click the app and choose **Open**.
