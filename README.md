# AstroT

<p align="center">
  <img src="assets/images/logo_ui.png" alt="AstroT logo" width="180">
</p>

<p align="center">
  <a href="https://github.com/Ft2801/AstroT/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Ft2801/AstroT/ci.yml?branch=main&style=for-the-badge&label=CI" alt="Continuous Integration"></a>
  <a href="https://github.com/Ft2801/AstroT/releases"><img src="https://img.shields.io/github/v/release/Ft2801/AstroT?style=for-the-badge" alt="Latest release"></a>
  <a href="https://github.com/Ft2801/AstroT/releases"><img src="https://img.shields.io/github/downloads/Ft2801/AstroT/total?style=for-the-badge&color=2e9e5b" alt="Release downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=for-the-badge" alt="License: GPL-3.0-or-later"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-latest%20stable-orange?style=for-the-badge" alt="Rust: latest stable"></a>
  <a href="#system-requirements"><img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-4c7a9f?style=for-the-badge" alt="Desktop platforms"></a>
  <a href="docs/commands.md"><img src="https://img.shields.io/badge/engine-commands%20%2B%20scripts-6f42c1?style=for-the-badge" alt="Command reference"></a>
</p>

AstroT is a complete and professional astrophotography suite written in Rust for Windows, macOS
and Linux. It covers the full imaging workflow in one deterministic engine, available as a
desktop application or a headless CLI.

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

The Stacking area turns a set of exposures into a single, cleaner image. It calibrates the frames
with bias, dark and flat masters, aligns them globally, on a comet or on selected stars, and stacks
them with quality weighting and outlier rejection; live stacking builds the result as new frames
arrive, leaves out the frames under the quality limits, weighs them by the sharpness of their stars
and gives every filter of a mono camera its own stack, shown in color, or keeps the maximum for
star trails and meteors. The **Planet Stacking** section brings the same workflow to planetary,
lunar and solar videos: it keeps the sharpest frames, aligns them on multiple points, compensates
planet rotation and refines detail, and can calibrate the video with a dark and a flat first. FITS,
images, camera RAW and SER/AVI sources are all supported, and every step can be replayed from a
script or the CLI.

**Stacking > Sort Frames** takes a folder of images in any order, tells the lights, darks, flats, dark
flats and bias apart from their headers, and makes the folders for the scripts, with the calibration
frames that go with each group of lights; the originals stay where they are. To make them by hand, put
the frames in folders named `biases`, `darks`, `flats` and `lights`, choose the folder that holds them with the house icon at the top left, then open Stacking >
Run Script and pick a script such as `OSC_Preprocessing` (color cameras) or `Mono_Preprocessing`.
For a mosaic, `OSC_Mosaic_Preprocessing`, `Seestar_Mosaic_Preprocessing` and `Mono_Mosaic_Preprocessing` place every panel on the sky
by plate solving and blend their edges: the lights need approximate coordinates, focal length and
pixel size in their header. For a Seestar or a DWARF, `Seestar_Preprocessing` and `Dwarf_Preprocessing`
need only the lights, and the Stacking window offers them when it recognizes the frames. The stacked
image, `result.fit`, is written in the same folder. A file that is damaged, or whose copy
was interrupted, is left out of the stack and named, and the others go on. The Calibration, Registration and Stacking windows do the same steps one at a time: each opens on the frames of the step before it, the
masters go to a `masters` folder beside the frames and the result to `astrot_result`.

The Blink Comparator runs the frames of a folder like a film, to discard the bad ones before the
stacking. **Multi-Night Stacking** takes one folder for each night, calibrates every night with its
own darks, flats and bias, aligns them all and makes one stack; nights already registered can also
be added in the Stacking window. Lights of different exposure times are calibrated with the darks of
their own time, stacked by themselves and merged in HDR, so that the core of a bright nebula is not
burnt out; `OSC_HDR_Preprocessing` and `Mono_HDR_Preprocessing` do the same as scripts, from the
folders `lights_long`, `lights_short`, `darks_long` and `darks_short`. The summary at the end says
how much the noise would drop with more hours. A long run can be stopped at any time, and the images
not saved yet are offered again after a crash.

### History

The History panel keeps the steps of each image with their settings. Click a step and the buttons
above the list change its settings or remove it: the steps after it can be repeated, made on a copy
of the image that leaves the original as it was, or removed. The steps can also be saved as a
script, run on a folder of images, or compared with the image of now.

When the steps of large images fill the memory, the older ones go to temporary files on the disk,
deleted when the image is closed. A workspace project keeps the images with their masks and
histories; it is saved in the background, and a save that fails leaves the last version as it was.

### Process menu

The Process menu is grouped into the areas below. Each area gathers the commands for one kind of
work; the full command list and its options are in [docs/commands.md](docs/commands.md).

- **Stretch Tools**: brings linear data to a displayable image with automatic, ArcSinh,
  hyperbolic, curve, histogram and star stretches.
- **Color Management**: extracts and neutralizes background, calibrates color and applies
  selective corrections, channel matching and ICC/soft proofing.
- **AI Processing**: runs the optional Cosmic Clarity, GraXpert, StarNet++, Aberration Remover and
  RCAstro integrations.
- **Channel Operations**: splits and recombines RGB and luminance, debayers, blends images, builds
  narrowband combinations, and aligns the channels, removing the lateral color of the optics with a
  preview of the corners.
- **Filters & Enhancement**: denoises, deconvolves, sharpens and applies wavelets, morphology,
  defect correction, HDR and local-contrast tools.
- **Masks & Selective Processing**: builds masks from luminance, color ranges, stars, channels
  or gradients, refines them with blur, feathering and inversion, and confines adjustments and
  restorations to the selected structures.
- **Stars, PSF & Optics**: measures stars and PSFs and inspects aberrations, sensor tilt, focal
  plane and dithering.
- **Astrometry & Photometry**: solves and annotates fields, handles WCS products, queries
  catalogs, measures magnitudes, SNR and light curves, and exports results.
- **Planetary & Solar**: provides SLaP recipes, derotation, planetary wavelets, solar
  post-processing, lunar and solar mosaics, and planet projection.
- **Utilities**: covers pixel math, geometry, FITS headers and batch work, sequences, blink
  comparison, metadata, tables and the VeraLux tools.
- **Effects**: applies RawEditor adjustments, Orton/bloom/vignette effects, diffraction spikes and
  signature overlays.

### Every entry of the menus

<details>
<summary>The full list</summary>

- **Project**: New Workspace Project, Open Workspace Project, Save Workspace Project, Save Workspace Project As, Close Workspace Project, Delete Workspace Project, Save Checkpoint, Export Metadata as JSON, Export FITS Bundle.
- **Process > Stretch Tools**: Auto Stretch, ArcSinh Stretch, Curves Transformation, Histogram Transformation, GHS (Generalized Hyperbolic), Star Stretch, Threshold (clamp, clip, zero, binary).
- **Process > Color Management**: Auto Background Extraction (ABE), Catalog Background Extraction (CBE), Photometric Color Calibration, Spectrophotometric Color Calibration (SPCC), Background Neutralization, SCNR (Remove Green), Magenta Correction, Saturation, Selective Color Correction, Selective Luminance Correction, Temperature & Tint, White Balance, Digital Development (DDP), HiPS Survey Reference, ICC Profile Tool, Soft Proofing.
- **Process > AI Processing**: Cosmic Clarity, GraXpert, StarNet++, Aberration Remover, RCAstro, Download AI Components.
- **Process > Channel Operations**: Extract Channels, Combine Channels, Align Channels, Linear Fit, Extract Luminance, Recombine Luminance, Remove Pedestal (Auto), Star Recomposition, Image Blending, Perfect Palette Picker, Debayer, Continuum Subtraction, Narrowband Normalization, Narrowband Extraction, Narrowband Integration, NB -> RGB Stars, Swap Red and Blue, Mono to RGB.
- **Process > Filters & Enhancement**: Deconvolution (RL, Split Bregman, Wiener, Van Cittert), Denoise (VST, DA3D or SOS), Unsharp Mask, Wavelets Processing, Frequency Separation, Edge Preserving Filter, Banding Reduction, Linear Defect Removal, Cosmetic Correction, Isophote Modeler, Negative Processing, Wavescale HDR, WaveScale Dark Structure Enhance, CLAHE, Star Halo Removal, Morphology, Multiscale Decomposition.
- **Process > Stars, PSF & Optics**: Star Analysis, Aberration Inspector (9-Points), Star Synthesis, PSF Kernel, Dynamic PSF, Dither Analysis, Focal Plane and Sensor Tilt Analysis, Intensity Plot.
- **Process > Astrometry & Photometry**: Plate Solving, Image Annotator, WCS Mosaic Builder, Copy Astrometric Solution, Astrometric Distortion, Unwarp (Remove SIP Distortion), Crop to Equatorial Rectangle, Field Rotation (Alt-Az), Catalog Export, Gaia Local Library, Asteroids and Comets, Asteroid Measurement, Light Curve, Period Analysis, Magnitude Tool, SNR Tool, Supernova Hunter.
- **Process > Planetary & Solar**: Solar Lunar and Planetary (SLaP), Planet Derotation, Planetary Wavelets, Solar Post-Processing, Lunar & Solar Mosaic, Planet Projection.
- **Process > Utilities**: Pixel Math, Binning, Upscale, Resize Canvas, Auto Crop, Exposure Merge, Correction Brush, FITS Header Editor, Batch Modify FITS Headers, Batch Rename FITS Files, Blink Comparator, Bundles and Workflows, AstroBin Exporter, Batch Processing, Export for the Web, Export Animation.
- **Process > Utilities > VeraLux**: VeraLux Alchemy (Narrowband), VeraLux Curves, VeraLux HyperMetric Stretch, VeraLux Nox (Gradient & Background), VeraLux Revela (Structure), VeraLux Silentium (Denoise), VeraLux StarComposer, VeraLux Vectra (Color Grading).
- **Process > Effects**: RawEditor (Light and Color), FX (Orton, Bloom, Vignette), AstroSpike (Diffraction Spikes), Signature Insert.
- **Stacking**: Sort Frames, Convert RAW to FITS, Preprocessing (Calibration), Registration (Star Alignment), Stacking, Multi-Night Stacking, Run Script, Planet Stacking, Live Stacking, Convert Images to Sequence.
- **Mask**: Create Mask, Apply Mask, Remove Mask, Invert Mask, Show Overlay.
- **View**: Tile Images (Smart Grid), Tile Images Vertical, Tile Images Horizontal, Compare Images, Toggle WCS Grid & Compass, Save Display Snapshot (PNG), Copy Display Snapshot to Clipboard, PDF Viewer, Script Console, All Commands.

</details>

### Scripting

AstroT embeds a JavaScript engine (Boa) in the desktop application. The Script panel
(View > Script Console) edits and runs `.js` scripts on a worker thread, with syntax
highlighting, an output console, ready-made templates and a built-in API reference. Scripts
drive the same commands as the UI: `App.run` executes any engine command line, process classes
such as `Curves`, `GHS` and `SPCC` expose the Process menu as objects with typed properties and
`executeOn(view)`, `Tools` describes every command with its parameters and defaults, and `Image`
reads and writes pixels, statistics, histograms and FITS headers. A widget toolkit (dialogs,
sliders, spin boxes, combo boxes, histograms) lets a script build its own modal windows.
AstroT command scripts (`.atsf`) and JSON presets complete the picture and run unchanged from the CLI.
See [Scripting](docs/scripting.md).

### Built for agents

Every menu item, tool and dialog runs a command from one registry. The desktop UI, the headless
CLI, scripts and the JSON control channel all call the same commands, so anything you can click,
a script or an AI agent can do too: batch jobs and agents get the full engine, not a reduced API.

```bash
# Headless: open, process, save
astrot-cli exec "load m42.fit" "asinh -human 20" "savetif m42"

# Every command explains itself, also as machine-readable JSON
astrot-cli commands --json
astrot-cli help asinh

# Replay a whole workflow
astrot-cli script workflow.atsf
```

The desktop app also offers an authenticated, loopback-only control channel
(`astrot --control PORT`) for inspecting UI state, driving tools with pointer and key events, and
taking screenshots: an agent can discover every command and its parameter schema at runtime, run
it, and look at the result. See [Control protocol](docs/control-protocol.md).

### Formats and data

- FITS, compressed FITS, XISF, TIFF, PNG, JPEG, WebP, JXL, BMP, NetPBM, SER, AVI and camera RAW
  workflows, with ICC color management, WCS metadata, history, presets and checkpoints.
- Pictures for the web in sRGB, reduced and signed, also as HDR JPEG with brighter highlights on the
  screens that support it.
- Offline Messier/Caldwell/NGC/IC catalogs, bright PGC galaxies, the SPCC spectral database and local Gaia data;
  the data set is pinned in `data.lock` and bundled for offline use.
- Multi-document desktop workspace with undo/redo, masks, display modes, command search and panels.

## External integrations

AstroT orchestrates the following third-party programs and services. They are optional and are never
started or contacted without an explicit request; the programs are not bundled, except the Cosmic
Clarity package and the worker of the Aberration Remover (their models are
downloaded). Configure paths in Settings or install models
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
  `core.starnet_exe` or `ASTROT_STARNET_EXE`. On macOS open the `.pkg` to install StarNet
  first, then press Search Again in the Settings: the path is the installed program, not the package.
- **Cosmic Clarity**: sharpening, denoise, super-resolution, satellite and star removal and
  aberration correction. Its unmodified package ships in the AI components; the first time the
  tool runs, the package's own installer sets up its AI runtime (PyTorch) and downloads the
  proprietary models, with the progress on the console. Settings > Cosmic Clarity can install them
  in advance or repair the runtime.
- **Aberration Remover**: ONNX aberration removal run by AstroT's worker;
  `models get rar` installs the bundle.
- **RCAstro**: BlurXTerminator, StarXTerminator and NoiseXTerminator through the external
  `RCAstro` CLI, installed separately. The licenses are activated once with RCAstro itself
  (`rc-astro license`); AstroT never asks for them and only checks their status with
  `rcastro -status -product=bxt|sxt|nxt`. The executable is found in its default folder or set
  in Settings (`rcastro.exe_path`, `ASTROT_RCASTRO_EXE`).
- **Local astrometry.net**: optional blind/local solving with `solve-field`, configured through
  `core.asnet_dir` or `ASTROT_ASNET_DIR`.
- **HiPS surveys**: DSS2, Northern Sky Narrowband Survey, Pan-STARRS and unWISE pictures of the field,
  as references for Catalog Background Extraction or saved by `hips_fetch`; authors and terms are in [ATTRIBUTION.md](ATTRIBUTION.md).

The Python scripts and these AI tools, except RCAstro, run on the AI components, a Python runtime with its libraries. The
portable packages and the Linux ones hold it; with the Windows installer and the macOS disk image,
AstroT offers to download it the first time a tool needs it. After a no, it asks again with the
next tool, and the download stays in Process > AI Processing > Download AI Components, in Settings
and in the `ai_runtime get` command.

AI model bundles are downloaded on demand, verified by size and SHA-256, and kept outside the
repository. See [Model bundles](docs/models.md).

## System requirements

### Desktop packages

- **Windows**: Windows 10/11 x86_64 and Windows 11 ARM64; requires a graphics driver with
  OpenGL 2.0 or later.
- **macOS**: macOS 14 or later on Apple Silicon or Intel; packages are produced per architecture
  unless a universal bundle is assembled. The disk images are not notarised: the first launch needs
  **Open Anyway** in System Settings > Privacy & Security (see BUILDING.md, Troubleshooting).
- **Linux**: x86_64 or AArch64 with glibc 2.31 or later; the desktop application uses host OpenGL
  and window-system libraries.

Always verify a downloaded package against the checksum published with its release before installation.

### Source builds

- The latest stable Rust (`rustup update stable`), including `rustfmt` and `clippy`: the same one the
  CI and the releases build with.
- A host-appropriate C toolchain and linker.
- Python 3.10 or newer for the data, localization and packaging helpers.
- Git for runtime-data refresh operations.

See [Building from source](BUILDING.md) for supported build hosts and package-production instructions.

## Installation and quick start

Obtain a release package for the target platform from the project release channel, verify its checksum, then install or open the package using the platform mechanism. Package creation and verification are documented in [BUILDING.md](BUILDING.md) and [Packaging guide](packaging/README.md).

Release packages include the runtime data required for offline catalog and SPCC workflows. The
components of the AI tools are in the portable and Linux packages only: see
[External integrations](#external-integrations).

Every platform has an installer and a portable package that runs from any folder or drive without
an installation: the `-portable.zip` archives of Windows (start `astrot.exe` in the unpacked
`AstroT` folder) and macOS (the `AstroT.app` bundle), and the AppImage of Linux. The settings, the
downloaded models and the logs stay in the folders of the user in both cases.

```bash
cargo build --release -p astrot-app -p astrot-cli
./target/release/astrot
```

On Windows, use `target\release\astrot.exe`.

The desktop application accepts image paths as positional arguments:

```bash
./target/release/astrot path/to/image.fit
```

### Keyboard shortcuts

| Keys                           | Action                      |
| ------------------------------ | --------------------------- |
| Ctrl+O, Ctrl+S                 | Open, save                  |
| Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y | Undo, redo                  |
| Ctrl+D                         | Duplicate the active image  |
| Ctrl+E                         | Export for the Web          |
| Ctrl+H                         | History                     |
| Ctrl+F                         | Search the tools            |
| Ctrl+plus, Ctrl+minus, Ctrl+1  | Zoom in, zoom out, 100%     |
| Ctrl+0                         | Fit the image to its window |
| Ctrl+W                         | Close the active window     |

The complete list is in Help, under Keyboard Shortcuts.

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
./target/release/astrot-cli script workflow.atsf
./target/release/astrot-cli convert input.fit output.tiff -f 16
./target/release/astrot-cli info input.fit
./target/release/astrot-cli snapshot --script tour.jsonl -o snapshot.png
```

Use `astrot-cli commands` and `astrot-cli help <command>` as the authoritative runtime interface reference for the version being used.

## Runtime data and AI models

### Runtime data

Runtime data comprise catalogs, the SPCC database, and the spectral-reference FITS table. `data.lock` records the source, revision, destination, license, and SHA-256 for each managed runtime artifact.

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
- [docs/scripting.md](docs/scripting.md): the embedded JavaScript engine, the Script panel,
  process classes, custom dialogs and headless scripting.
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
