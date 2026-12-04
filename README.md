# AstroT

<p align="center">
  <img src="assets/images/logo.png" alt="AstroT logo" width="180">
</p>

<p align="center">
  <a href="https://github.com/Ft2801/AstroT/actions/workflows/ci.yml"><img src="https://github.com/Ft2801/AstroT/actions/workflows/ci.yml/badge.svg" alt="Continuous Integration"></a>
  <a href="https://github.com/Ft2801/AstroT/releases"><img src="https://img.shields.io/github/v/release/Ft2801/AstroT?style=flat-square" alt="Latest release"></a>
  <a href="https://github.com/Ft2801/AstroT/releases"><img src="https://img.shields.io/github/downloads/Ft2801/AstroT/total?style=flat-square" alt="Release downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square" alt="License: GPL-3.0-or-later"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/MSRV-Rust%201.95%2B-orange?style=flat-square" alt="MSRV: Rust 1.95+"></a>
  <a href="#system-requirements"><img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-4c7a9f?style=flat-square" alt="Desktop platforms"></a>
  <a href="docs/commands.md"><img src="https://img.shields.io/badge/engine-commands%20%2B%20scripts-6f42c1?style=flat-square" alt="Command reference"></a>
</p>

AstroT is a native, cross-platform astrophotography workstation written in Rust. It brings calibration,
registration, deep-sky and planetary stacking, image processing, astrometry, photometry and
annotation into one deterministic engine, exposed through a desktop application, a headless CLI,
scripts and a local automation protocol. It is designed for reproducible processing: the same
command contract drives interactive work, batch runs and UI automation.

## Contents

- [Purpose](#purpose)
- [Architecture at a glance](#architecture-at-a-glance)
- [Functional coverage](#functional-coverage)
- [External integrations](#external-integrations)
- [System requirements](#system-requirements)
- [Installation and quick start](#installation-and-quick-start)
- [Command-line use](#command-line-use)
- [Runtime data and AI models](#runtime-data-and-ai-models)
- [Building and verification](#building-and-verification)
- [Documentation](#documentation)
- [Contributing and support](#contributing-and-support)
- [License and notices](#license-and-notices)

## Purpose

AstroT supports a complete astrophotography workflow:

1. Import astronomical, raster, camera RAW, video and sequence data.
2. Calibrate, register, normalize and stack exposures; reconstruct planetary detail by lucky imaging.
3. Process, restore, measure, annotate and export the result.
4. Reproduce the work through commands, scripts, presets, history and headless execution.

Every processing capability is represented by an engine command. The desktop application, CLI,
scripts, presets and local control protocol use that same contract rather than independent
implementations, so an interactive session can be replayed in a batch job or a test.

## Architecture at a glance

AstroT is a layered Rust workspace. The lower crates define the image model, metadata, statistics,
formats and numerical primitives; the processing crates implement deterministic algorithms; the
engine exposes every operation as a command; the UI and the two binaries (`astrot` and
`astrot-cli`) sit at the outer boundary. Only the interface crates may depend on the windowing and
dialog libraries. The same command registry drives the desktop, the CLI, scripts, presets and the
local control protocol. Read [Architecture](docs/architecture.md) for the crate map and the
extension rules.

## Functional coverage

### Stacking

The Stacking area covers the reconstruction path: calibration with bias, dark, flat and master
frames, cosmetic correction and debayering; global, comet and three-star registration; Drizzle
output; normalization, weighting (including PSF signal and PSF SNR) and rejection maps with
sigma-clipping variants; and live stacking. Its **Planet Stacking** section includes planetary and
solar work: Lucky Imaging selection of the sharpest frames, multipoint (`warp`/`patch`) alignment,
derotation, planetary wavelets, solar post-processing and planet projection. The same engines are
available from scripts (`planetarystacker`, `register_mpp`, `stack_mpp`, `mpp`). Entry points
include New/Open Project, Preprocessing, Registration, Stacking, Planet Stacking, A-Kombat
Register+Stack, Run Script and sequence conversion from FITS, images, RAW and SER/AVI sources.

### Masks and selective processing

- Build masks from luminance, colour range, stars, channels, gradients and thresholding
  (`create_mask`, `mask_from_lum`, `mask_from_color`, `mask_from_stars`, `mask_from_channel`,
  `mask_from_gradient`, `mask_threshold`).
- Refine and store them at 8/16/32 bits, blur or feather the boundary, scale weights, autostretch,
  invert and show/hide the overlay.
- Apply the mask to an image (`apply_mask`), or pass a mask file directly to supported operations,
  so local adjustments and restorations affect only the selected structures.

### Process menu

The Process menu is grouped into the areas below. Each area gathers the commands for one kind of
work; the full command list and its options are in [docs/commands.md](docs/commands.md).

- **Stretch Tools**: brings linear data to a displayable image with automatic, ArcSinh,
  hyperbolic, curve, histogram and star stretches.
- **Color Management**: extracts and neutralizes background, calibrates colour and applies
  selective corrections, channel matching and ICC/soft proofing.
- **AI Processing**: runs the optional Cosmic Clarity, GraXpert, StarNet++, Aberration Remover and
  RC-Astro integrations.
- **Channel Operations**: splits and recombines RGB and luminance, debayers, blends images and
  builds narrowband combinations.
- **Filters & Enhancement**: denoises, deconvolves, sharpens and applies wavelets, morphology,
  defect correction, HDR and local-contrast tools.
- **Stars, PSF & Optics**: measures stars and PSFs and inspects aberrations, sensor tilt, focal
  plane, dithering and trails.
- **Astrometry & Photometry**: solves and annotates fields, handles WCS products, queries
  catalogues, measures magnitudes, SNR and light curves, and exports results.
- **Planetary & Solar**: provides SLaP recipes, derotation, planetary wavelets, solar
  post-processing and planet projection.
- **Utilities**: covers pixel math, geometry, FITS headers and batch work, sequences, blink
  comparison, metadata, tables and the VeraLux tools.
- **Effects**: applies RawEditor adjustments, Orton/bloom/vignette effects, diffraction spikes and
  signature overlays.

### Formats, data and automation

- FITS, compressed FITS, XISF, TIFF, PNG, JPEG, WebP, JXL, BMP, NetPBM, PSB, SER, AVI and camera RAW
  workflows, with ICC colour management, WCS metadata, history, presets and checkpoints.
- Offline Messier/NGC/IC catalogues, PGC galaxies, the SPCC spectral database and local Gaia data;
  the data set is pinned in `data.lock` and bundled for offline use.
- Multi-document desktop workspace with undo/redo, masks, display modes, command search and panels;
  headless CLI, SSF/TSS scripts, JSON presets and a loopback-only JSON Lines control protocol for
  trusted automation and UI testing.

## External integrations

AstroT orchestrates the following third-party programs. They are optional, are not bundled, and
are never contacted without an explicit request. Configure paths in Settings or install models
with the commands shown.

- **ASTAP**: external plate solver, alternative to the built-in native solver.
  `download_astap` fetches and launches the D50 star-database installer for the platform.
  Configure `core.astap_exe`, `core.astap_db` and `paths.astap_extra`, or use `ASTROT_ASTAP_EXE`
  and `ASTROT_ASTAP_DB`.
- **GraXpert**: background extraction and AI denoise through the external executable, used by the
  `graxpert` command. Configure `core.graxpert_path` or `ASTROT_GRAXPERT_EXE`. GraXpert manages its
  own models: the bundle downloaded by `models get graxpert` is verified by AstroT but is not passed
  to the external executable.
- **StarNet++**: star removal through the external engine, used by the `starnet` command. Configure
  `core.starnet_exe` or `ASTROT_STARNET_EXE`; a CPU-only executable can be set with
  `core.starnet_cpu_exe` or `ASTROT_STARNET_CPU_EXE`.
- **Cosmic Clarity**: AI4 sharpening, denoise, star removal and super-resolution;
  `models get cosmic-clarity` installs the bundle.
- **Aberration Remover**: ONNX residual-aberration removal run by AstroT's worker;
  `models get rar` installs the bundle.
- **RC-Astro**: BlurXTerminator, StarXTerminator and NoiseXTerminator through the external
  `rc-astro` CLI, with licence activation, status, model download and CLI upgrade. Set
  `rcastro.exe_path` or `ASTROT_RCASTRO_EXE`; check it with
  `rcastro -status -product=bxt|sxt|nxt`.
- **Local astrometry.net**: optional blind/local solving with `solve-field`, configured through
  `core.asnet_dir` or `ASTROT_ASNET_DIR`.
- **HiPS surveys**: reference imagery for colour and background work through `hips_fetch`.

AI model bundles are downloaded on demand, verified by size and SHA-256, and kept outside the
repository. See [Model bundles](docs/models.md).

## System requirements

### Desktop packages

- **Windows**: Windows 10/11 x86_64 and Windows 11 ARM64; requires a graphics driver with
  OpenGL 2.0 or later.
- **macOS**: macOS 14 or later on Apple Silicon or Intel; packages are produced per architecture
  unless a universal bundle is assembled.
- **Linux**: x86_64 or AArch64 with glibc 2.31 or later; the desktop application uses host OpenGL
  and window-system libraries.

Always verify a downloaded package against the checksum published with its release before installation.

### Source builds

- Rust 1.95 or later, including `rustfmt` and `clippy`. The lock holds crates whose
  manifests declare 1.95 (`egui`/`eframe` 0.37); the CI and the releases build with stable.
- A host-appropriate C toolchain and linker.
- Python 3 for data, localization, and packaging helpers.
- Git for runtime-data refresh operations.

See [Building from source](BUILDING.md) for supported build hosts and package-production instructions.

## Installation and quick start

Obtain a release package for the target platform from the project release channel, verify its checksum, then install or open the package using the platform mechanism. Package creation and verification are documented in [BUILDING.md](BUILDING.md) and [Packaging guide](packaging/README.md).

Release packages include the runtime data required for offline catalog and SPCC workflows. Source
archives may omit `data/`; a source build still compiles without it, and `cargo xtask data` fetches
the pinned data before those workflows are used.

```bash
cargo build --release -p astrot-app -p astrot-cli
./target/release/astrot
```

On Windows, use `target\release\astrot.exe`.

The desktop application accepts image paths as positional arguments:

```bash
./target/release/astrot path/to/image.fit
```

## Command-line use

`astrot-cli` exposes the same command registry used by the desktop application. Start with discovery commands:

```bash
./target/release/astrot-cli --version
./target/release/astrot-cli commands
./target/release/astrot-cli help asinh
```

Execute one or more engine commands:

```bash
./target/release/astrot-cli exec "load input.fit" "autostretch -linked" "save output.fit"
```

Other supported operations include scripts, JSON presets, conversion, image inspection, display rendering, data checks, and headless UI snapshots:

```bash
./target/release/astrot-cli script workflow.ssf
./target/release/astrot-cli convert input.fit output.tiff -f 16
./target/release/astrot-cli info input.fit
./target/release/astrot-cli snapshot --script tour.jsonl -o snapshot.png
```

Use `astrot-cli commands` and `astrot-cli help <command>` as the authoritative runtime interface reference for the version being used.

## Runtime data and AI models

### Runtime data

Runtime data comprise catalogues, the SPCC database, and the spectral-reference FITS table. Some source archives do not include `data/`; `data.lock` records the source, revision, destination, license, and SHA-256 for each managed runtime artifact.

To fetch or refresh the managed data from its pinned sources, use:

```bash
cargo xtask data
```

By default, this writes to `~/.cache/astrot-data`, or to `ASTROT_DATA_DIR` if set. If `data/` is absent, set `ASTROT_DATA_DIR` to the downloaded directory before running `cargo test` directly; the automation scripts set it for their verified data automatically. The command performs network access and may replace local data with the pinned artifacts. Read [ATTRIBUTION.md](ATTRIBUTION.md) before redistributing runtime data.

### AI model bundles

AI model bundles are separate from the source tree and are downloaded only after explicit user action. From the desktop console or an AstroT script:

```text
models list
models get graxpert
models verify graxpert
models remove graxpert
```

From the CLI, send the engine command through `exec`:

```bash
./target/release/astrot-cli exec "models list"
./target/release/astrot-cli exec "models get graxpert"
```

See [AI model bundles](docs/models.md) for model-store locations, integrity behavior, bundle sizes,
specialized download commands, and licensing boundaries. The settings and environment variables
for data, model, Python and bridge locations are listed under
[Runtime locations and overrides](BUILDING.md#runtime-locations-and-overrides).

## Building and verification

The normal development path is:

```bash
rustup component add rustfmt clippy
cargo build -p astrot-app -p astrot-cli
cargo xtask ci
```

Before requesting review or preparing a release, run the complete verification and formatting gates described in [BUILDING.md](BUILDING.md):

```bash
cargo xtask ci
cargo xtask pretty
```

## Documentation

- [BUILDING.md](BUILDING.md): source builds, verification, runtime data and package production.
- [CONTRIBUTING.md](CONTRIBUTING.md): contribution process, review expectations, testing,
  documentation and licensing hygiene.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md): community standards and enforcement.
- [SECURITY.md](SECURITY.md): supported versions and responsible vulnerability reporting.
- [docs/architecture.md](docs/architecture.md): workspace layers, command model, data flow and
  extension boundaries.
- [docs/commands.md](docs/commands.md): every engine command, alias and option, as used by the
  console, scripts and the CLI.
- [docs/control-protocol.md](docs/control-protocol.md): the local JSON Lines automation protocol.
- [docs/models.md](docs/models.md): AI model manifest, storage, integrity controls and licenses.
- [packaging/README.md](packaging/README.md): Windows, macOS and Linux package assembly.
- [CHANGELOG.md](CHANGELOG.md): versioned release history.
- [ATTRIBUTION.md](ATTRIBUTION.md): provenance and licensing records for copied code, data and
  assets.
- [LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md): third-party dependency and bundled component
  notices.

## Contributing and support

Read [CONTRIBUTING.md](CONTRIBUTING.md) and follow the [Code of Conduct](CODE_OF_CONDUCT.md) before participating. Security vulnerabilities must be reported through [SECURITY.md](SECURITY.md), not through public issues or discussions.

## License and notices

Copyright 2026 Fabio Tempera.

AstroT is distributed under the [GNU General Public License, version 3 or later](LICENSE). The source tree incorporates and interoperates with material governed by additional notices and licenses. Read [NOTICE](NOTICE), [ATTRIBUTION.md](ATTRIBUTION.md), and [LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md) before redistributing the project or its packages.
