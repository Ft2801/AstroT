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
  - [Runtime Locations and Overrides](#runtime-locations-and-overrides)
  - [Binary Verification](#binary-verification)
- [Supported Systems](#supported-systems)
- [Troubleshooting](#troubleshooting)
- [Native CI and release automation](#native-ci-and-release-automation)

## Prerequisites

| Software        | Minimum Version   | Notes                                                                                          |
| --------------- | ----------------- | ---------------------------------------------------------------------------------------------- |
| Rust            | Latest stable     | Install with [rustup](https://rustup.rs/): `rustup install stable && rustup default stable`    |
| rustfmt, clippy | Bundled with Rust | Used by the verification gate: `rustup component add rustfmt clippy`                           |
| C toolchain     | Any recent        | Visual Studio Build Tools on Windows, Xcode Command Line Tools on macOS, GCC or Clang on Linux |
| Python          | 3.10 or newer     | The data, translation and packaging scripts; Pillow for the installer pictures                 |
| Git             | Any recent        | [git-scm.com](https://git-scm.com/)                                                            |

No other language toolchain is required: every codec and algorithm is pure Rust or vendored C built by
the build scripts of the crates.

## Build Profiles

| Profile   | Command                                       | Use                                                                                             |
| --------- | --------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `dev`     | `cargo +stable build --locked`                | Development: fast incremental builds, optimised dependencies, no debugger symbols               |
| `release` | `cargo +stable build --locked --release`      | Local testing of an optimised build, compiled in parallel                                       |
| `dist`    | `cargo +stable build --locked --profile dist` | Every distributed package: fat LTO, one code generation unit, `opt-level = 3`, symbols stripped |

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
Windows SDK; the .NET SDK for the installer: the build script installs the WiX Toolset 5
([wixtoolset.org](https://wixtoolset.org)) as a local .NET tool.

Development build:

```powershell
cargo +stable build --locked --release -p astrot-app -p astrot-cli
.\target\release\astrot.exe
```

Complete native releases (installers and checksums):

```powershell
# Run on Windows x86_64
.\dev\automation\build-windows-x86_64.bat

# Run on Windows ARM64
.\dev\automation\build-windows-arm64.bat
```

Run the command from the repository root, using `dev\automation\...` or `.\dev\automation\...`.
The scripts run tests, build and verify `dist` binaries, prepare the Python runtime and FFTW, and
write the packages and `dist\release-<target>.SHA256SUMS.txt`. The version is read from the workspace
section of `Cargo.toml`. The former `packaging\windows\build_release.bat` entry point delegates to
the same native automation; `/arm64` selects ARM64, `/clean-python` is accepted for compatibility,
and an optional version must match the workspace version. The runtime is rebuilt on every run.

Windows ARM64 requires a native ARM64 machine, native Python and native Rust. Install the Visual
Studio Build Tools with the ARM64 C++ tools and Clang. PyERFA and SEP are built natively from their
pinned source archives in a separate hash-locked build environment. The ARM64 runtime uses the CPU
build of ONNX Runtime. The release workflow uses the `windows-11-arm` runner.

Both Windows targets request the hybrid CRT configuration in `.cargo/config.toml`; CI and release
reject environment variables that override its Rust flags, and binary checks inspect the resulting
imports. The Python runtime carries the Visual C++ libraries its native modules load next to
`python.exe`. The actual linkage must still be checked on the native Windows runner.

The x86_64 packages also carry FFTW 3.3.11 next to the executables (`libfftw3f-3.dll`).
`python packaging\windows\fetch_fftw.py`
downloads the pinned MSYS2 UCRT64 package into `deps\fftw\x86_64` and checks the library by SHA-256: it is
byte for byte the one the reference engine ships, which is what makes the
Fourier tools (`fftd`, `ffti`, `wiener`, `rl`, `sb`, the blind PSF estimators) give the numbers of the reference engine.
`--check` only verifies an existing folder. For tests, `ASTROT_FFTW_DIR` points the application at a
folder holding the library; without it AstroT uses its own transforms. The ARM64 packages carry the
build of MSYS2 CLANGARM64 (`fetch_fftw.py --target aarch64`; there is no build of the reference engine for that architecture to match).

On Linux and macOS, `bash packaging/scripts/build_fftw.sh <target triple>` builds FFTW 3.3.11 from the
official source (pinned by SHA-256) into `deps/fftw/<triple>`: single precision, the SIMD kernels of
the architecture, `$ORIGIN` run path on Linux, macOS 14 and an `@rpath` install name on macOS. AstroT
shares out the transforms among the cores by itself, so the library of the threads is not needed.
`package_linux.sh` puts the library in `usr/lib/astrot` and `package_macos.sh` in
`Contents/Frameworks`, where the application looks for it; the release workflow runs the build
before packaging.

## macOS (Apple Silicon and Intel)

Requirements: a native macOS build machine with Xcode Command Line Tools (`xcode-select --install`)
and an OS that can install the locked wheels; the release workflow uses macOS 15. The target minimum
is macOS 14. The release verifies the actual Mach-O slices of both the application and the bundled
Python runtime against that target; a deployment setting alone does not change prebuilt wheels.
Static checks do not replace execution on the oldest target system.

```bash
cargo +stable build --locked --release -p astrot-app -p astrot-cli
```

Release package of one architecture:

```bash
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo +stable build --profile dist --locked -p astrot-app -p astrot-cli --target aarch64-apple-darwin
python3 packaging/scripts/check_binaries.py macos target/aarch64-apple-darwin/dist --arch arm64 --min-macos 14.0
python3 packaging/python/setup_python.py
bash packaging/macos/package_macos.sh 1.4.1 aarch64-apple-darwin
```

The disk image is `dist/AstroT-<version>-macos-arm64.dmg` (Apple Silicon) or
`dist/AstroT-<version>-macos-x86_64.dmg` (Intel, built on an Intel Mac with `x86_64-apple-darwin`).
The Python runtime of the architecture goes only in the portable zip archive. Giving both triples to
`package_macos.sh` builds one universal image instead, and a portable archive with both runtimes.

On Intel Macs the AI runtime keeps ONNX Runtime 1.23.2, the last release with an x86_64 wheel;
Microsoft's newer releases have none. That version does not carry the model-loading fixes of
1.24.1/1.24.3, so the Python bridges load only the models of the AstroT model store: the host
checks their SHA-256 and passes the folder with `--models-dir`, and `scripts/astrot_onnx.py`
refuses any file outside it, any symbolic link and a run without a store. A model the user points
at from another folder is refused there instead of being loaded.

The application and every library of the Python runtime are signed ad hoc. With `CODESIGN_IDENTITY`
set, they are signed with that Developer ID and the hardened runtime; with `NOTARIZE_PROFILE` set, the
disk image is notarised and stapled.

Known limit: the release workflow has no Developer ID certificate and no notarisation credentials, so
the published disk images are signed ad hoc and not notarised, and Gatekeeper blocks the first launch
(see Troubleshooting).

## Linux (x86_64 and ARM64)

Native build prerequisites (Debian and Ubuntu names):

```bash
sudo apt-get install -y build-essential pkg-config libxkbcommon-dev libwayland-dev patchelf
```

Fedora equivalents: `gcc gcc-c++ pkgconf libxkbcommon-devel wayland-devel patchelf`. The release
build uses `patchelf` to remove build paths from the FFTW libraries and set their runpath to `$ORIGIN`.

```bash
cargo +stable build --locked --release -p astrot-app -p astrot-cli
./target/release/astrot
```

Release packages:

```bash
cargo +stable build --profile dist --locked -p astrot-app -p astrot-cli --target x86_64-unknown-linux-gnu
python3 packaging/scripts/check_binaries.py linux target/x86_64-unknown-linux-gnu/dist --max-glibc 2.31
python3 packaging/python/setup_python.py
bash packaging/linux/package_linux.sh 1.4.1 x86_64 x86_64-unknown-linux-gnu
```

The script builds the AppImage (with `appimagetool`) and the Debian package (with `dpkg-deb`). The
AppImage uses the SHA-256-verified type 2 runtime snapshot in `packaging/linux/appimage-runtime/`. The
release workflow builds both architectures inside a Debian 11 container, so the packages require glibc
2.31 or newer. The Debian package states in its dependencies the newest glibc symbol version the
binaries use, read with `objdump` (binutils), so a package built on a newer system states what its
binaries really need.

The binaries link only the C library and libgcc_s. At run time the desktop binary opens the system
OpenGL (EGL or GLX), xkbcommon and the X11 or Wayland client libraries: the Debian package depends on
them. Without hardware OpenGL it draws with the software renderer of Mesa, and it starts on X11 when
Wayland has no window to give (`astrot --x11` asks for X11 at once). The file dialogs are the ones of
the desktop portal, else `zenity`, else the file browser of AstroT (`ASTROT_FILE_BROWSER=1`).
`astrot-cli` does not need them for off-screen work.

## Verifying the Build

```bash
cargo +stable xtask ci
./target/debug/astrot-cli --version
./target/debug/astrot-cli commands | head
```

`cargo +stable xtask ci` runs the formatting, style, layering, asset, header and translation checks, clippy,
the test suites and the build of the binaries. `cargo +stable xtask pretty` checks Markdown, YAML, HTML,
CSS and JavaScript with Prettier; the CI-pinned version is 3.10.3 on Node 24. Apply formatting with
`cargo fmt --all` and `npx --yes prettier@3.10.3 --write` on the files being changed.

Cargo never removes the builds it no longer reads, and `target/debug` grows at every change of a
dependency or of the compiler. `cargo +stable xtask tidy` removes the superseded ones and their incremental
data, and keeps what the next build reads again; `--look` only tells how much it would free.

## Release Packages

A push to `main` starts the CI workflow, which runs the whole test suite on all six targets and,
at the same time, calls the release workflow (`.github/workflows/release.yml`): it checks out the
same commit and builds every target natively, without running the tests again. Publication
requires the CI final gate, all six target jobs and the release final gate to succeed. The version comes from
`[workspace.package]` in `Cargo.toml`; the official release is published or replaced as
`v<version>`. To move to a new version, run `python3 dev/scripts/set_version.py <version>`: it
rewrites the manifest and every document that quotes the version, and `--check` verifies that no
document drifted from the manifest.

| Runner                        | Target                      | Packages                                                                              |
| ----------------------------- | --------------------------- | ------------------------------------------------------------------------------------- |
| `windows-2022`                | `x86_64-pc-windows-msvc`    | `AstroT-<version>-windows-x86_64.msi`, `AstroT-<version>-windows-x86_64-portable.zip` |
| `windows-11-arm`              | `aarch64-pc-windows-msvc`   | `AstroT-<version>-windows-arm64.msi`, `AstroT-<version>-windows-arm64-portable.zip`   |
| `macos-15`                    | `aarch64-apple-darwin`      | `AstroT-<version>-macos-arm64.dmg`, `AstroT-<version>-macos-arm64-portable.zip`       |
| `macos-15-intel`              | `x86_64-apple-darwin`       | `AstroT-<version>-macos-x86_64.dmg`, `AstroT-<version>-macos-x86_64-portable.zip`     |
| `ubuntu-24.04`, Debian 11     | `x86_64-unknown-linux-gnu`  | `AstroT-<version>-x86_64.AppImage`, `AstroT-<version>-linux-x86_64.deb`               |
| `ubuntu-24.04-arm`, Debian 11 | `aarch64-unknown-linux-gnu` | `AstroT-<version>-aarch64.AppImage`, `AstroT-<version>-linux-arm64.deb`               |

Each job builds and checks the `dist` binaries and the Python runtime, then
builds the installer of its platform. On GitHub, the Windows MSI and the Debian package are installed
in disposable runners and their CLI and bridges are tested; the macOS disk image is mounted and its
signature, CLI and bridges are checked, and the AppImage is started. The portable zip archives of
Windows and macOS are unpacked and run from a temporary folder. The bridge smoke uses a
synthetic CPU model, not real models or a GPU. The `publish` job verifies the 12 packages and writes
`SHA256SUMS.txt` for the release. See `dev/automation/README.md` in the source checkout for
replacement behavior and local versus GitHub checks.

The icons and the pictures of the installers are rendered by `packaging/scripts/make_assets.py` from
`assets/images/logo.png`, so a change of the logo reaches every installer in one run.

### The Python Runtime of the AI Tools

The Python bridges in `scripts/` use NumPy, tifffile, Astropy, ONNX Runtime and other pinned
libraries. The portable packages of Windows and macOS and the Linux packages carry their own
interpreter and these bridge dependencies; the Windows MSI and the macOS disk image leave them out, and the
application downloads them from the portable package of its release (`ai_runtime get`). AI models remain
external and are downloaded separately as before. GraXpert and StarNet also require their separately
distributed executables; the Python runtime does not install those tools. The packages likewise
do not install the other optional programs the engine can drive: ASTAP (an alternative plate
solver, with its D50 star database downloadable from Settings), the RCAstro CLI (BlurXTerminator,
StarXTerminator and NoiseXTerminator), or a local astrometry.net `solve-field` installation. They
are configured in Settings or through the environment: `ASTROT_ASTAP_EXE` and `ASTROT_ASTAP_DB`,
`ASTROT_GRAXPERT_EXE`, `ASTROT_STARNET_EXE`, `ASTROT_RCASTRO_EXE`,
and `ASTROT_ASNET_DIR`. The corresponding settings are `core.astap_exe`, `core.astap_db` and
`paths.astap_extra`, `core.graxpert_path`, `core.starnet_exe`,
`rcastro.exe_path`, and `core.asnet_dir`.

```bash
python packaging/python/setup_python.py           # build the native runtime
python packaging/python/setup_python.py --check   # imports, pip check and bridge smoke
```

The script downloads the native CPython 3.12.16 archive from python-build-standalone, verifies its
pinned SHA-256 and installs the frozen, hash-checked wheels in `packaging/python/requirements.txt`,
then the Cosmic Clarity package and the few libraries it imports from
`packaging/python/cosmic-requirements.txt` with `--no-deps`; `--check` accepts only that package's
optional dependencies as missing in `pip check`.
Windows x86_64 uses the DirectML build of ONNX Runtime; Windows ARM64 uses the CPU build. Linux and
macOS use the platform's ONNX Runtime wheels, and Linux also carries the WebGPU execution-provider
plugin. `Auto` probes the providers of the platform in order and falls back to the CPU; `rar`
accepts `-provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU`. Provider availability or initialization
does not by itself demonstrate physical-GPU execution, and an initialized provider may still leave
individual nodes on the CPU. WebGPU on Linux needs a Vulkan loader and a physical GPU unless the
software adapter is enabled explicitly. See [Model bundles](docs/models.md) for the provider order
and the Intel macOS model-loading rule. On Windows the required Visual C++ runtime libraries are
copied next to `python.exe`. The Windows ARM64 source builds use
`packaging/python/build-requirements.txt`; asset-generation tools use
`packaging/python/tools-requirements.txt`.

On Linux ARM64 the bundled interpreter defaults `OPENBLAS_CORETYPE` to `ARMV8`. An emulated ARMv9 SME
path produced incorrect matrix results, so this conservative choice remains until numerical testing
on native SVE/SME hardware supports a change. It may reduce performance. An explicit environment
setting takes precedence and may re-enable a path that has not been verified.

The portable packages and the Linux ones hold the runtime next to the application: `python` on
Windows, `Contents/Resources/python-<arch>` on macOS, `share/astrot/python` on Linux. The MSI and the
disk image hold only the bridges: the antivirus opens every file of an installer before its first
page, and the runtime is thousands of them. There AstroT offers the download the first time a tool
needs it, or at any time with `ai_runtime get`: it takes the runtime from the portable package of the
same version, checked against `SHA256SUMS.txt`, into `AstroT/ai` in the data folder of the user. AstroT
runs the interpreter it finds unless `core.python_exe` or `ASTROT_PYTHON` names another one; a development
build uses `deps/python` or `deps/python-arm64` of the checkout.

### Runtime Locations and Overrides

The paths can be set from Settings or from the environment. An explicitly configured Python
interpreter or external-tool executable that does not exist is reported instead of being silently
replaced.

| Setting or variable                          | Meaning                                                                                       |
| -------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `ASTROT_CONFIG`                              | Directory of `settings.json`; otherwise the platform configuration directory is used.         |
| `ASTROT_DATA_DIR`                            | Runtime data directory; release layouts and `~/.cache/astrot-data` are also searched.         |
| `ASTROT_MODELS_DIR`                          | Root of the AI model store; otherwise the platform data directory holds `AstroT/models`.      |
| `ASTROT_AI_DIR`                              | Folder of the downloaded AI components; otherwise `AstroT/ai` in the platform data directory. |
| `core.python_exe`, `ASTROT_PYTHON`           | Python interpreter of the AI bridges and `pyscript`.                                          |
| `ASTROT_SCRIPTS_DIR`                         | Directory searched first for the Python bridge scripts.                                       |
| `ASTROT_RAR_MODEL`, `ASTROT_RAR_WORKER`      | Aberration-remover model file and worker script.                                              |
| `ASTROT_ONNX_THREADS`                        | Positive integer limiting the ONNX Runtime CPU thread pool.                                   |
| `ORT_WEBGPU_EP_ALLOW_SOFTWARE_ADAPTER`       | Set to `1` to permit a WebGPU software adapter; the result is not hardware acceleration.      |
| `ASTROT_GAIA_LIBRARY`                        | Local Gaia library directory.                                                                 |
| `ASTROT_HIPS_CACHE`                          | HiPS tile-cache directory.                                                                    |
| `ASTROT_UPDATE_DIR`                          | Folder of the packages downloaded by the update check; otherwise the cache of the platform.   |
| `ASTROT_NO_NETWORK`                          | Set to refuse transfers in the network layer; the `offline` command is the normal interface.  |
| `ASTROT_PACKAGE_DATA_DIR`                    | Data directory copied by the packaging scripts, when it is not `data/`.                       |
| `ASTROT_FFTW_BUILD_JOBS`, `CARGO_BUILD_JOBS` | Parallelism of the FFTW build helper.                                                         |

The AI-specific paths and the trust rules of the Intel macOS runtime are documented in
[Model bundles](docs/models.md).

### Binary Verification

`packaging/scripts/check_binaries.py` checks the `dist` binaries before they are packaged:

| System  | Check                                                                                                                       |
| ------- | --------------------------------------------------------------------------------------------------------------------------- |
| Windows | x86-64 or ARM64 PE32+ executables with no direct Visual C++ Redistributable DLL imports                                     |
| macOS   | The expected architecture, only system libraries and frameworks (Little CMS is compiled statically), and minimum macOS 14.0 |
| Linux   | Only desktop libraries, and no glibc symbol newer than the one promised                                                     |

## Supported Systems

These are the target baselines. A release must pass its platform checks; running tests on an actual
machine is still needed to verify compatibility with a particular OS and device.

| System  | Target versions                                                                       | Architectures                         |
| ------- | ------------------------------------------------------------------------------------- | ------------------------------------- |
| Windows | 10 and 11 (x86_64), 11 (ARM64)                                                        | x86_64, ARM64                         |
| macOS   | 14 (Sonoma) or newer                                                                  | Apple Silicon (arm64), Intel (x86_64) |
| Linux   | glibc 2.31 or newer: Ubuntu 20.04, Debian 11, Fedora 32, openSUSE Leap 15.3 and later | x86_64, ARM64 (aarch64)               |

The graphical interface requires OpenGL 2.0 or newer. When the window cannot be created, AstroT shows
the reason in a message and saves it in `startup-error.log` in its data folder.

## Troubleshooting

- **`linker cc not found`**: install the C toolchain (`build-essential` on Linux, the Xcode Command
  Line Tools on macOS); several crates vendor small C libraries.
- **The window does not open on Linux**: install the Mesa OpenGL drivers and, on Wayland sessions, the
  Wayland client libraries; `LIBGL_ALWAYS_SOFTWARE=1 astrot` is a software fallback. When a Wayland
  session cannot open the window, AstroT starts again on X11 (XWayland) by itself; `WAYLAND_DISPLAY= astrot`
  asks for X11 from the start.
- **The window does not open on Windows**: install the latest driver of the graphics card; in a
  virtual machine or a remote desktop session, enable 3D acceleration.
- **Out of memory while compiling**: Cargo builds on every logical core; the `dist` profile links in
  one unit and needs several gigabytes of memory. Lower the parallelism with `CARGO_BUILD_JOBS=2`.
- **Gatekeeper on macOS**: the released disk images are signed ad hoc and not notarised. On macOS 14
  open the application with a right click and **Open** the first time. On macOS 15 and later that no
  longer works: open the application once, then choose **Open Anyway** in System Settings > Privacy &
  Security, or remove the quarantine flag with `xattr -dr com.apple.quarantine /Applications/AstroT.app`.

## Native CI and release automation

See `dev/automation/README.md` in the source checkout for the pre-commit checks, the six native
release scripts, prerequisites, GitHub publication policy and platform-specific limitations.
