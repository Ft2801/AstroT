<div align="center">
  <img src="assets/logo-svg/Logo.png" alt="AstroT Logo" width="200"/>
  <h1>AstroT</h1>
  <h3>Professional Astrophotography Processing Suite</h3>

  ![License](https://img.shields.io/badge/license-GPLv3-blue.svg)
  ![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-orange.svg)
  ![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange.svg)
  ![egui](https://img.shields.io/badge/egui-0.37-green.svg)
  ![Version](https://img.shields.io/badge/version-1.0.0-orange.svg)
  ![Downloads](https://img.shields.io/github/downloads/Ft2801/AstroT/total)
</div>

**Author:** Fabio Tempera

**Repository:** [https://github.com/Ft2801/AstroT](https://github.com/Ft2801/AstroT)

## Table of Contents

- [Overview](#overview)
- [Key Features](#key-features)
- [Tools and Functionalities](#tools-and-functionalities)
  - [File Formats and I/O](#1-file-formats-and-io)
  - [Stretching](#2-stretching)
  - [Color Calibration and Correction](#3-color-calibration-and-correction)
  - [AI and Restoration](#4-ai-and-restoration)
  - [Channel Management](#5-channel-management)
  - [Masking](#6-masking)
  - [Image Pipeline (Preprocessing and Stacking)](#7-image-pipeline-preprocessing-and-stacking)
  - [Utilities and Analysis](#8-utilities-and-analysis)
  - [Effects](#9-effects)
  - [Workspace and Views](#10-workspace-and-views)
  - [Scripting and Automation](#11-scripting-and-automation)
- [AI Models](#ai-models)
- [Translations](#translations)
- [Installation](#installation)
- [Building from Source](#building-from-source)
- [Testing](#testing)
- [Documentation](#documentation)
- [License](#license)
- [Acknowledgments](#acknowledgments)

## Overview

AstroT is a high-performance, cross-platform image processing suite written in Rust, designed for the
demands of astrophotography. It brings together the calibration, registration and stacking engine of
Siril, the tools of TStar and the processing tools of Seti Astro Suite Pro in a single native desktop
application for Windows, macOS and Linux.

Every tool of the interface is also a command of the engine: a line typed in the console, a step of a
script and a call of the headless command-line tool run the same code, with the same parameters and
the same results.

## Key Features

| Feature                          | Description                                                                                                          |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| **Native FITS/XISF Support**     | Read and write of 8, 16 and 32-bit integer and 32-bit floating-point FITS and XISF files, with metadata preservation |
| **MDI Workspace**                | Multi-Document Interface with aspect-ratio-aware image windows, tiling modes and linked views                        |
| **Project Management**           | Workspace projects with dedicated working directories, checkpoints and state persistence                             |
| **History Panel**                | Per-image history of every applied operation with undo and redo                                                      |
| **Professional Astrometry**      | Native plate solver and ASTAP integration with WCS propagation to every downstream tool                              |
| **Scientific Color Calibration** | PCC, SPCC and SSSC workflows grounded in photometric and spectrophotometric data                                     |
| **Complete Preprocessing**       | Calibration, cosmetic correction, registration, stacking with rejection, drizzle and live stacking                   |
| **Planetary Imaging**            | Multipoint registration and stacking, derotation and planetary projection                                            |
| **AI Integration**               | GraXpert, Cosmic Clarity, StarNet++ and the Aberration Remover through a bundled Python runtime                      |
| **Scripting Engine**             | Script files, a JavaScript console and command-line execution of every tool                                          |
| **Headless Tool**                | `astrot-cli` runs the full command registry without a window                                                         |
| **Cross-Platform**               | Windows, macOS (Apple Silicon and Intel) and Linux                                                                   |

## Tools and Functionalities

### 1. File Formats and I/O

| Category     | Formats                                                                                      |
| ------------ | -------------------------------------------------------------------------------------------- |
| Astronomical | FITS (.fits, .fit, .fts, .fz), XISF                                                          |
| Raster       | TIFF (8/16/32-bit), PNG, JPEG, WebP, PSB                                                     |
| Video        | SER                                                                                          |
| Camera RAW   | CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF and the other formats of the major camera makers |

- **Bit-Depth Aware Save:** 8, 16 and 32-bit integer and 32-bit floating-point output for the scientific formats.
- **Metadata Preservation:** FITS and XISF headers, WCS solutions and ICC profiles follow the image through every step.
- **RAW Handling:** Bayer and X-Trans grids are recognized and debayered with the selectable demosaicing algorithms.

### 2. Stretching

| Tool                                     | Description                                                                                                                  |
| ---------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| **Auto Stretch**                         | Statistical stretch based on the image median and dispersion.                                                                |
| **Generalized Hyperbolic Stretch (GHS)** | Parametric stretch with control over the symmetry point, the stretch intensity and the protection of shadows and highlights. |
| **Histogram Transformation**             | Black point, midtones and white point with a real-time histogram.                                                            |
| **Curves Transformation**                | Spline curves per channel and on luminance.                                                                                  |
| **ArcSinh Stretch**                      | Color-preserving stretch with clipping statistics.                                                                           |
| **Star Stretch**                         | Stretch dedicated to star layers.                                                                                            |
| **Logarithmic Stretch**                  | Logarithmic intensity mapping.                                                                                               |

### 3. Color Calibration and Correction

| Tool                                                    | Description                                                                                           |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| **Photometric Color Calibration (PCC)**                 | Star photometry matched against catalogue colors.                                                     |
| **Spectrophotometric Color Calibration (SPCC)**         | Calibration on Gaia XP spectra through the sensor and filter curves of the bundled spectral database. |
| **Spectrophotometric Standard Star Calibration (SSSC)** | The system response solved from the stars through the filter curves alone, without a sensor curve.    |
| **PCC Distribution**                                    | Scatter plots of the reference stars of the last calibration.                                         |
| **Auto and Catalog Background Extraction**              | Polynomial, RBF and sampled background models, and catalogue-referenced gradient extraction.          |
| **Background Neutralization**                           | Removal of residual color casts from the background.                                                  |
| **SCNR, Magenta Correction**                            | Removal of green or magenta casts.                                                                    |
| **Saturation, Selective Color, Temperature and Tint**   | Global and per-hue color adjustments.                                                                 |
| **Color Profile Management**                            | Assignment and conversion of ICC profiles (sRGB, Adobe RGB, ProPhoto RGB, Linear RGB or a file).      |

### 4. AI and Restoration

| Tool                            | Description                                                                                                           |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| **Cosmic Clarity**              | Sharpening, denoise, super-resolution and satellite trail removal.                                                    |
| **GraXpert**                    | AI background extraction and denoise.                                                                                 |
| **StarNet++**                   | Star removal for starless and stars-only workflows.                                                                   |
| **Aberration Remover**          | Correction of optical aberrations and star elongation.                                                                |
| **Convolution / Deconvolution** | Richardson-Lucy, Split Bregman, Wiener, Van Cittert, PSF estimation, classical denoise and multi-frame deconvolution. |
| **Denoise**                     | NL-Bayes denoise with the variance-stabilizing transform and the DA3D final stage.                                    |

### 5. Channel Management

| Tool                                   | Description                                                                                                          |
| -------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| **Extract / Combine Channels**         | Split an image into its channels or compose channels into a color image.                                             |
| **Extract / Recombine Luminance**      | Independent luminance processing and recombination.                                                                  |
| **Align Channels**                     | Star-based alignment of open images.                                                                                 |
| **Debayer**                            | CFA to RGB conversion with selectable algorithms.                                                                    |
| **Image Blending, Star Recomposition** | Blend modes with range masks, and starless and stars-only recomposition.                                             |
| **Narrowband Tools**                   | Perfect Palette Picker, Narrowband Normalization, Narrowband Integration, Continuum Subtraction and NB to RGB Stars. |

### 6. Masking

| Item                     | Description                                                                            |
| ------------------------ | -------------------------------------------------------------------------------------- |
| **Create Mask**          | Luminance, chrominance, star, color, range and hand-drawn masks with blur and preview. |
| **Apply Mask**           | Saved masks and the luminance of other open views.                                     |
| **Remove / Invert Mask** | Removal and inversion of the active mask.                                              |
| **Show Overlay**         | The mask drawn over the view as a red tint, switched per view.                         |

### 7. Image Pipeline (Preprocessing and Stacking)

| Stage                           | Description                                                                                                         |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| **Image Calibration**           | Master bias, dark and flat creation and application, with cosmetic correction.                                      |
| **Registration**                | Star-based alignment with shift, similarity, affine and homography transforms, comet and multipoint registration.   |
| **Stacking**                    | Sum, mean with rejection (sigma, winsorized, linear fit, generalized ESD and others), median, extremes and drizzle. |
| **Normalization and Weighting** | Additive and multiplicative normalization, quality and noise weighting.                                             |
| **Live Stacking**               | A watched folder stacked frame by frame with calibration and star registration.                                     |
| **Planet Stacking**             | Frame selection, multipoint alignment and stacking of video and SER sequences.                                      |

### 8. Utilities and Analysis

| Tool                                                | Description                                                                         |
| --------------------------------------------------- | ----------------------------------------------------------------------------------- |
| **Plate Solving**                                   | Native solver and ASTAP, with WCS written to the headers.                           |
| **Pixel Math**                                      | Expression engine across open images.                                               |
| **Star Analysis, PSF Viewer**                       | FWHM, eccentricity and profile measurements.                                        |
| **Image Annotator**                                 | Catalogue annotation with optional WCS grid and burn-in export.                     |
| **CLAHE, Wavescale HDR, Multiscale Decomposition**  | Local contrast and multiscale tools.                                                |
| **Morphology, Star Halo Removal, Correction Brush** | Structure and artifact correction.                                                  |
| **Rotate & Crop, Binning, Upscale**                 | Geometry tools.                                                                     |
| **Blink Comparator, Aberration Inspector**          | Visual comparison and optical quality inspection.                                   |
| **WCS Mosaic Builder**                              | Mosaic assembly from plate-solved images.                                           |
| **Header Editor**                                   | FITS keyword viewer and editor with import.                                         |
| **Gaia Local Library**                              | Gaia DR3 stars and XP spectra of a sky region kept on disk for offline calibration. |
| **AstroBin Exporter**                               | Acquisition CSV for AstroBin, grouped by night, filter and exposure.                |
| **FITS Bundle Export**                              | Several images written as the extensions of one multi-extension FITS file.          |
| **Table Documents**                                 | Tables of named columns and rows, edited in the session and saved as CSV.           |

### 9. Effects

| Tool                            | Description                                                                                                     |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| **RawEditor (Light and Color)** | Exposure, tone, white balance, HSL, color grading, curves, detail, vignette and grain on one view.              |
| **AstroSpike**                  | Artificial diffraction spikes, halos and rainbow effects on detected stars, with stars added or erased by hand. |
| **Diffraction Spikes**          | Spikes computed from a simulated telescope pupil: aperture, central obstruction, spider vanes and rotation.     |

### 10. Workspace and Views

| Feature              | Description                                                                                         |
| -------------------- | --------------------------------------------------------------------------------------------------- |
| **Sidebars**         | Console, Header and History on the left; Previews, Search, Stats and Script on the right.           |
| **Tiling Modes**     | Grid, horizontal and vertical tiling of the open views.                                             |
| **Linked Views**     | Synchronized zoom and pan between views.                                                            |
| **Display Modes**    | Linear, auto stretch and the other display transforms, with per-channel inspection and false color. |
| **Cursor Magnifier** | A loupe that follows the cursor.                                                                    |
| **Command Search**   | Every command of the registry, searchable by name and summary.                                      |

### 11. Scripting and Automation

| Feature                       | Description                                                  |
| ----------------------------- | ------------------------------------------------------------ |
| **Script Files (.ssf, .tss)** | Scripts in the command language of the suite.                |
| **JavaScript Console**        | A console with bindings to the session and an API reference. |
| **Bundles and Workflows**     | Function Bundles, View Bundles and step-by-step workflows.   |
| **Command Line**              | `astrot-cli` executes commands and scripts without a window. |

```bash
astrot-cli exec "load in.fit" "autostretch -linked" "asinh -human 10" "save out"
astrot-cli commands
```

## AI Models

The neural networks are not part of the installer. They are downloaded on request from the Settings
window or with the `models` command, verified against the pinned size and SHA-256 checksum, and
installed in the model store of the platform. They run in the Python runtime included in every
package. AstroT works without any model: an AI command reports the missing bundle and names the
command that installs it. See [docs/models.md](docs/models.md).

## Translations

| Language | Code | Status    |
| -------- | ---- | --------- |
| English  | `en` | Default   |
| Italian  | `it` | Available |
| Spanish  | `es` | Available |
| French   | `fr` | Available |
| German   | `de` | Available |

The interface language follows the settings or the locale of the system. Every translated string
exists in all five languages; `dev/scripts/check_l10n.py` verifies it on every build.

## Installation

| System               | Package                                                                                  |
| -------------------- | ---------------------------------------------------------------------------------------- |
| Windows 10/11 x86_64 | `AstroT_Setup_<version>.exe` installer with Start menu entry and uninstaller             |
| macOS Apple Silicon  | `AstroT-<version>-macos-arm64.dmg`, macOS 11 or newer                                    |
| macOS Intel          | `AstroT-<version>-macos-x86_64.dmg`, macOS 11 or newer                                   |
| Linux x86_64         | `AstroT-<version>-x86_64.AppImage` or `astrot_<version>_amd64.deb`, glibc 2.31 or newer  |
| Linux ARM64          | `AstroT-<version>-aarch64.AppImage` or `astrot_<version>_arm64.deb`, glibc 2.31 or newer |

Every package includes the Python runtime of the AI tools, the offline catalogues and the spectral
database, so nothing else has to be installed. Portable archives carry the same application, the
headless tool and the licences, and need no installation. Every release publishes `SHA256SUMS.txt` with
the checksum of each package. AstroT checks the release feed for updates and verifies the downloaded
package against the published checksum; the check can be switched off in the settings.

## Building from Source

Rust 1.85 or newer, a C toolchain and, on Linux, the window system libraries.

```bash
cargo build --release -p astrot-app -p astrot-cli
./target/release/astrot
```

Per-platform instructions, the installers and the release pipeline are documented in
[BUILDING.md](BUILDING.md).

## Testing

```bash
cargo xtask ci
cargo test --workspace
```

`cargo xtask ci` runs the full verification: formatting, style, layering, assets, license headers,
translations, clippy, the test suites and the release binaries. The interface is tested headless:
the real interface is rendered to an image without a window, so every dialog can be verified in a
test.

## Documentation

| Document                                             | Content                                 |
| ---------------------------------------------------- | --------------------------------------- |
| [BUILDING.md](BUILDING.md)                           | Build, packaging and release            |
| [CONTRIBUTING.md](CONTRIBUTING.md)                   | Adding a command or a window            |
| [docs/architecture.md](docs/architecture.md)         | Crates, layers and data flow            |
| [docs/control-protocol.md](docs/control-protocol.md) | The control protocol of the application |
| [docs/models.md](docs/models.md)                     | The AI model store and its manifest     |
| [packaging/README.md](packaging/README.md)           | The installers                          |
| [CHANGELOG.md](CHANGELOG.md)                         | Release contents                        |

## License

Copyright (c) 2026 Fabio Tempera.

This project is licensed under the GNU General Public License v3.0 or later (GPL-3.0-or-later). See the
[LICENSE](LICENSE) file for the full text, [NOTICE](NOTICE) for the required notices,
[ATTRIBUTION.md](ATTRIBUTION.md) for the provenance of every source, asset and data file, and
[LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md) for the licences of the bundled components.

**Note:** AstroT is a derivative work of [Siril](https://siril.org/) (hosted at https://gitlab.com/free-astro/siril),
licensed under the GPLv3+, of [TStar](https://github.com/Ft2801/TStar), licensed under the GPLv3, and of
[Seti Astro Suite Pro](https://github.com/setiastro/setiastrosuitepro), licensed under the GPLv3. AstroT
incorporates modifications of their code made by Fabio Tempera (Ft2801) in 2026, and acknowledges the
original copyright holders: team free-astro (c) 2012-2026 for Siril and Franklin Marek (Seti Astro)
(c) 2024-2026 for Seti Astro Suite Pro. Every file derived from another project names it in its header.

## Acknowledgments

AstroT is built on the following open-source projects and libraries:

| Project                                                                | Purpose                                                       |
| ---------------------------------------------------------------------- | ------------------------------------------------------------- |
| [Siril](https://siril.org/)                                            | Calibration, registration, stacking and processing algorithms |
| [TStar](https://github.com/Ft2801/TStar)                               | Tools, dialogs and processing workflow                        |
| [Seti Astro Suite Pro](https://github.com/setiastro/setiastrosuitepro) | Processing tools and the Cosmic Clarity models                |
| [RapidRAW](https://github.com/CyberTimon/RapidRAW)                     | RAW development algorithms                                    |
| [egui](https://github.com/emilk/egui)                                  | User interface                                                |
| [Rust](https://www.rust-lang.org/)                                     | Language and toolchain                                        |
| [ONNX Runtime](https://onnxruntime.ai/)                                | Inference of the AI models                                    |
| [ASTAP](https://www.hnsky.org/astap.htm)                               | Plate solving and star catalogues                             |
| [Gaia DR3](https://www.cosmos.esa.int/web/gaia/dr3)                    | Astrometric and spectrophotometric catalogue                  |

See [ATTRIBUTION.md](ATTRIBUTION.md) for the complete list with versions and licences.
