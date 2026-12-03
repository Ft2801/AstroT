# AstroT

<p align="center">
  <img src="assets/images/logo.png" alt="AstroT logo" width="180">
</p>

[![Continuous Integration](https://github.com/Ft2801/AstroT/actions/workflows/ci.yml/badge.svg)](https://github.com/Ft2801/AstroT/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square)](LICENSE)
[![MSRV: Rust 1.95+](https://img.shields.io/badge/MSRV-Rust%201.95%2B-orange?style=flat-square)](https://www.rust-lang.org/)
[![Desktop platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-4c7a9f?style=flat-square)](#system-requirements)

AstroT is a native, cross-platform astrophotography processing suite written in Rust. It provides a shared processing engine for the desktop application, the `astrot-cli` command-line tool, scripts, presets, and local UI automation.

## Contents

- [Purpose](#purpose)
- [Capabilities](#capabilities)
- [Architecture at a glance](#architecture-at-a-glance)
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

1. Import astronomical, raster, camera RAW, and sequence data.
2. Calibrate, register, normalize, and stack exposures.
3. Inspect, solve, measure, annotate, and manage image metadata.
4. Apply display transforms and image-processing operations.
5. Reproduce work through commands, scripts, presets, history, and headless execution.

A processing capability is represented by a shared engine command. The desktop application, CLI, scripts, presets, and local control protocol use that same command contract rather than independent implementations.

## Capabilities

### Image processing

- FITS, compressed FITS, XISF, TIFF, PNG, JPEG, WebP, JXL, BMP, NetPBM, PSB, SER, AVI, and camera RAW workflows.
- Calibration with master frames, cosmetic correction, debayering, registration, weighting, rejection, stacking, drizzle, live stacking, and planetary workflows.
- Display and stretch operations including Auto Stretch, ArcSinh, generalized hyperbolic stretch, histogram transformation, curves, and logarithmic transforms.
- Colour management, photometric and spectrophotometric calibration, background extraction, narrowband processing, and channel operations.
- Analysis tools including plate solving, WCS-aware operations, FITS header editing, star and PSF measurement, pixel math, annotation, and mosaic workflows.

### Restoration and AI-assisted operations

- Native restoration, denoise, convolution, and deconvolution operations.
- Optional integrations for GraXpert, Cosmic Clarity, the Aberration Remover, and StarNet-related workflows.
- Opt-in model bundles stored outside the repository and validated against the source manifest. See [AI model bundles](docs/models.md).

### Desktop, scripting, and automation

- Multi-document workspace with history, undo and redo, masks, display modes, command search, and configurable panels.
- `astrot-cli` for command execution, scripts, presets, conversion, inspection, rendering, and headless snapshots.
- Script and console interfaces backed by the same engine registry as the desktop application. See the [Command reference](docs/commands.md) for every command and its options.
- Loopback-only JSON Lines control protocol for trusted local automation and UI testing. See [Local control protocol](docs/control-protocol.md).

## Architecture at a glance

The workspace has explicit layers. Core crates define image types, metadata, statistics, formats, and numerical primitives. Processing crates implement algorithms. The engine exposes commands, while the UI and executable hosts sit at the outer boundary.

```text
    astrot-app and astrot-cli
                |
            astrot-ui
                |
          astrot-engine
                |
    processing and I/O crates
                |
  core, parallelism, statistics
```

The project checks its crate dependency rules with `cargo xtask layers`. Read [Architecture](docs/architecture.md) for the crate map, data flow, command model, and extension guidance.

## System requirements

### Desktop packages

| Platform | Supported target                           | Notes                                                                          |
| -------- | ------------------------------------------ | ------------------------------------------------------------------------------ |
| Windows  | Windows 10/11 x86_64, Windows 11 ARM64     | Requires a graphics driver with OpenGL 2.0 or later.                           |
| macOS    | macOS 14 or later, Apple Silicon or Intel  | Packages are produced per architecture unless a universal bundle is assembled. |
| Linux    | x86_64 or AArch64 with glibc 2.31 or later | The desktop application uses host OpenGL and window-system libraries.          |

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

The repository includes the runtime data required for offline catalog and SPCC workflows. A normal source build does not require a data download.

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

See [AI model bundles](docs/models.md) for model-store locations, integrity behavior, bundle sizes, specialized download commands, and licensing boundaries.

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

| Document                                             | Purpose                                                                                   |
| ---------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| [BUILDING.md](BUILDING.md)                           | Source builds, verification, runtime data, and package production.                        |
| [CONTRIBUTING.md](CONTRIBUTING.md)                   | Contribution process, review expectations, testing, documentation, and licensing hygiene. |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)             | Community standards and enforcement process.                                              |
| [SECURITY.md](SECURITY.md)                           | Supported versions and responsible vulnerability reporting.                               |
| [docs/architecture.md](docs/architecture.md)         | Workspace layers, command model, data flow, and extension boundaries.                     |
| [docs/control-protocol.md](docs/control-protocol.md) | Local JSON Lines automation protocol.                                                     |
| [docs/models.md](docs/models.md)                     | AI model manifest, storage, integrity controls, and licenses.                             |
| [packaging/README.md](packaging/README.md)           | Windows, macOS, and Linux package assembly.                                               |
| [CHANGELOG.md](CHANGELOG.md)                         | Versioned release history.                                                                |
| [ATTRIBUTION.md](ATTRIBUTION.md)                     | Provenance and licensing records for copied code, data, and assets.                       |
| [LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md)     | Third-party dependency and bundled component notices.                                     |

## Contributing and support

Read [CONTRIBUTING.md](CONTRIBUTING.md) and follow the [Code of Conduct](CODE_OF_CONDUCT.md) before participating. Security vulnerabilities must be reported through [SECURITY.md](SECURITY.md), not through public issues or discussions.

## License and notices

Copyright 2026 Fabio Tempera.

AstroT is distributed under the [GNU General Public License, version 3 or later](LICENSE). The source tree incorporates and interoperates with material governed by additional notices and licenses. Read [NOTICE](NOTICE), [ATTRIBUTION.md](ATTRIBUTION.md), and [LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md) before redistributing the project or its packages.
