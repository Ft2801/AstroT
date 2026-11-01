# AstroT

A professional astrophotography processing suite: calibration, registration, stacking, colour,
stretching, star removal, planetary work and a full scripting console, in one desktop application
for Windows, macOS and Linux.

AstroT is written in Rust, renders its interface with egui, and speaks the command language of the
astrophotography engines: every tool you click is also a line you can type, and every line you type
can live in a script.

## Table of Contents

- [What it does](#what-it-does)
- [Install](#install)
- [The interface](#the-interface)
- [Command line](#command-line)
- [Scripting](#scripting)
- [AI models](#ai-models)
- [Updates](#updates)
- [Languages](#languages)
- [Repository](#repository)
- [Building](#building)
- [Testing](#testing)
- [Documentation](#documentation)
- [License](#license)

## What it does

**Acquisition formats.** FITS, XISF, TIFF, PNG, JPEG, SER and the RAW containers of the major
camera makers, with the Bayer and X-Trans grids, the ICC profile of a TIFF and the metadata of the
frame preserved.

**Calibration.** Master bias or a synthetic offset, master dark with optional optimisation, master
flat, cosmetic correction and defective-pixel repair.

**Registration and stacking.** Star detection, the affine transform, quality weighting, sum, mean with the rejection algorithms,
median, extremes, drizzle on a scaled grid, and multiframe deconvolution of the aligned frames.

**Planetary.** Frame selection, multipoint alignment, surface and limb registration, de-rotation,
wavelet sharpening and the planetary stacking of a video or a SER sequence.

**Colour and tone.** SPCC with the bundled spectral database, PCC against a catalogue, background
neutralisation, histogram transformation, GHS, arc-sinh, curves on R/G/B and L*, saturation and
selective colour.

**Background and structure.** Background extraction with polynomial, RBF and sampled models,
gradient removal, morphology, multiscale decomposition, wavelets and deconvolution.

**Stars and AI.** Star detection and analysis, star removal, denoise, sharpening, super-resolution
and background extraction through the AI bundles (GraXpert, the aberration remover and Cosmic
Clarity), each downloaded only when asked for.

**Analysis.** Statistics, PSF and FWHM measurement, star profiles, quality maps, photometry,
curves of light and 3D plots.

## Install

| System               | Package                            | Notes                                                        |
| -------------------- | ---------------------------------- | ------------------------------------------------------------ |
| Windows 10/11 x86_64 | `AstroT_Setup_<version>.exe`       | wizard in English and Italian, Start menu entry, uninstaller |
| macOS 11 or newer    | `AstroT-<version>-macos.dmg`       | one universal application for Apple Silicon and Intel        |
| Linux x86_64         | `AstroT-<version>-x86_64.AppImage` | one file, run it                                             |
| Linux x86_64         | `astrot_<version>_amd64.deb`       | installs the desktop entry and the icons                     |

Portable archives (`<target>.tar.gz` and `.zip`) carry the same application, the headless tool
`astrot-cli`, the offline catalogues and the licences, and need no installation. Every release
publishes `SHA256SUMS.txt` with the digest of each package.

## The interface

A main window with the toolbar and the two sidebars: Console, Header and History on the left,
Previews, Search, Stats and Script on the right, both sliding open and resizable from their edge. Every
tool opens in its own window inside the workspace, with the parameters, the preview and the Apply
and Close buttons; the windows resize from every edge and corner.

The toolbar holds the file and view buttons and the menus of an imaging session: Project, Process
(stretch, colour, AI, channels, utilities, effects), Stacking, Mask, View and Settings. Help,
About, the image annotation and the colour profiles sit at the bottom of the left sidebar.

The strips on the left of an image window act on the view: NAME dragged onto the workspace
duplicates it (a double click renames it), LINK dragged onto another view links their pan and
zoom, ADAPT dragged onto a window gives it the same size. Shift and a drag on an image open the
selected area as a new view.

Every window is available from the command palette too: _View → All Commands_ lists every command
of the registry with a filter over its name and its summary, and a row opens the same window its
menu entry would open.

## Command line

```bash
astrot-cli exec "load in.fit" "autostretch -linked" "asinh -human 10" "save out"
astrot-cli render in.fit view.png --mode auto      # the viewer display, saved to a PNG
astrot-cli commands                               # the registry, with usage and summary
astrot-cli snapshot --script tour.jsonl -o ui.png # the interface, rendered headless
```

`astrot` is the application, `astrot-cli` is the headless tool: both run the same registry, so a
script that works in the console works on the command line.

## Scripting

Three dialects, one engine:

- **`.ssf` and `.tss`** scripts, the command language of the suite.
- **JavaScript**, in the Script page of the right sidebar (or _View → Script Console_), with the
  console, the bindings to the session and the API reference.
- **`.jsonl` tours**, the scripted session that drives the interface for a screenshot or a test.

## AI models

The neural networks are not part of the installer: `Settings → Models` and the `models` command
download a bundle when the user asks for it, verify its size and its SHA-256 against the pinned
manifest, and install it in the model store of the platform. The networks run in the Python
runtime every package carries (numpy, tifffile, astropy and ONNX Runtime, on the GPU where there is
one), so nothing else has to be installed. AstroT works without any model: an AI command reports
the missing bundle and names the call that installs it.

## Updates

AstroT reads the release feed, compares the version with the running build, shows the notes and
downloads the installer of the platform, verified against the published checksum. The check runs
two seconds after start-up and can be switched off in the settings; it is available on demand from
_Help → Check for Updates_.

## Languages

English, Italian, Spanish, French and German. The interface language follows the settings, or the
locale of the system, and every string the interface translates exists in all five languages:
`dev/scripts/check_l10n.py` fails otherwise and the CI runs it on every push.

## Repository

```
crates/          the 23-crate workspace: core, I/O, calibration, registration, stacking,
                 colour, demosaic, engine, UI, cli and the numeric kernels
xtask/           build and verification automation (cargo xtask ci is the full gate)
packaging/       the installers of the three systems, their icons and their pictures
data/            offline catalogues, the SPCC database and the spectral library
dev/             the scripts that regenerate the generated sources and check the suite
docs/            architecture, the control protocol and the model store
assets/          the logo, the icons, the typeface and the minigame
scripts/         the bridges to the external AI tools
```

## Building

Rust stable 1.85 or newer, a C toolchain and the Linux window libraries. Short version:

```bash
cargo build --release -p astrot-app -p astrot-cli
./target/release/astrot
```

Per-platform instructions, the installers and the release pipeline are in
[BUILDING.md](BUILDING.md).

## Testing

```bash
cargo xtask ci          # formatting, style, layers, assets, headers, translations, clippy, tests, binaries
cargo test --workspace  # the test suites
```

The interface has its own verification: `astrot_cli::snapshot` renders the real egui tree to a PNG
without a window, so a dialog can be checked pixel by pixel in a test, and the control protocol
drives a running application from a script.

## Documentation

| Document                                             | Content                             |
| ---------------------------------------------------- | ----------------------------------- |
| [BUILDING.md](BUILDING.md)                           | build, packaging and release        |
| [CONTRIBUTING.md](CONTRIBUTING.md)                   | how to add a command or a window    |
| [docs/architecture.md](docs/architecture.md)         | crates, layers and data flow        |
| [docs/control-protocol.md](docs/control-protocol.md) | the TCP protocol of the application |
| [docs/models.md](docs/models.md)                     | the AI model store and its manifest |
| [packaging/README.md](packaging/README.md)           | the installers, file by file        |
| [CHANGELOG.md](CHANGELOG.md)                         | what each release contains          |

## License

AstroT is free software, released under the **GNU General Public License v3.0 or later**
(GPL-3.0-or-later); the distributed binaries are GPL-3.0.

- [LICENSE](LICENSE): the full text of the licence.
- [NOTICE](NOTICE): the notices the licence requires.
- [ATTRIBUTION.md](ATTRIBUTION.md): the provenance of every source, asset and data file the suite
  carries.
- [LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md): the licence of every bundled component.
