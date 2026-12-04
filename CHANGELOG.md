# Changelog

All notable changes to AstroT are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Windows installer and release automation

- The Windows installer is a native Windows Installer package (`.msi`, `AstroT_Setup_<version>.msi`
  and `AstroT_Setup_<version>_arm64.msi`) built with the WiX Toolset 5 — MS-RL, no fee, no end-user
  licence to accept, no third-party engine at build time or on the machine of the user. Inno Setup
  and its `.iss` project are gone, with every reference to them in the scripts, the documentation
  and the CI. `packaging/windows/wix_installer.py` stages the installation (the same layout as
  before: `bin`, `data`, `scripts`, `python`, `docs`, `docs/licenses`) and writes the WiX source:
  one component per file with a stable GUID, Start menu and desktop shortcuts, the GPL-3.0 licence
  page in RTF, the logo, the major-upgrade rule and a clear message on a system older than the
  binaries. The update check hands the MSI to `msiexec /i`.
- The CI and the release no longer publish a set of per-job error files: the final gate of each
  writes **one** summary (`AstroT-CI-summary.txt`, `AstroT-release-summary.txt`) with a section per
  pipeline stage and a subsection per operating system, holding the real error lines of each failed
  check, plus a details file with the whole job output (`dev/automation/summary.py`).
- `dev/scripts/set_version.py` moves the version of the whole project: it rewrites
  `[workspace.package]` in `Cargo.toml` and every document that quotes the version; `--check` fails
  when a document drifted. `package_linux.sh` and `package_macos.sh` refuse to run without a
  workspace version instead of falling back to a stale one.
- The version check follows the limits of the Windows Installer (major and minor up to 255, build
  up to 65535), so an out-of-range version is refused by the automation and not by the WiX compiler.
- The installed smoke of the Windows package installs the MSI silently under the temporary folder of
  the runner, exercises the CLI, the bundled Python and the notices, and uninstalls it at the end
  (the checks run before the files are removed).
- Prettier is pinned to 3.10.2, the current stable release, in the CI and in the documentation.

### Engine parity with the reference suite

- Stacking weights `-weight=psfsw` (PSF signal weight) and `-weight=psfsnr` (PSF SNR): the global
  registration (one pass and `-2pass`) measures the PSF terms of every frame against the reference,
  and the sequence file moves to format 8, which stores them (`P psf_flux psf_mean_flux` on the
  registration lines; format 6 files are still read).
- `fixbanding` follows the rewritten banding reduction: `sigma` 0 disables the highlight protection,
  the amount runs in `]0, 4]`, `-vert` is accepted besides `-vertical`, and every channel takes its own
  pedestal.
- `wavelet -anscombe` and the denoising options of `wrecons` (`-denoise`, `-bishrink|-threshold`,
  `-soft|-hard`, `-perband`, `-anscombe`, `-k=`, `-f1=`..`-f6=`); missing coefficients count as 0.
- `light_curve ... -ninastars=file -maxrefs=n` (up to 49 references, 19 by default); the rings of
  `-autoring` serve the run only and no longer change the settings; the references are combined by
  flux and variance.
- Aperture photometry of 1.5: pixel-centred aperture, error from the sum of the squared weights, the
  gain multiplied by `STACKCNT` for a stacked image, no magnitude for a non-positive signal; `setphot`
  validates the rings and the aperture together and changes the aperture mode only when asked.
- `platesolve` and `seqplatesolve`: `-catalog=` (tycho2, nomad, gaia, localgaia, ppmxl, bsc, apass),
  `-nocrop` (the field is otherwise cropped to 5 degrees for the search), `-downscale`, `-disto=`
  (the solution saved as a WCS file with its distortion) and the local astrometry.net solver
  (`-localasnet`, `-blindpos`, `-blindres`, `solve-field` set in `core.asnet_dir`). The default SIP
  order is 3, as in the settings of the reference.
- Background noise (`bgnoise`) counts the zero differences between neighbouring pixels (#1817).
- PSF fitting: the derivative of the width follows its sign (#2015).
- FITS files storing floating point values as scaled integers (BSCALE/BZERO) are read as 32-bit float
  and normalised to `[0, 1]`, the transform recorded in the history.
- `MIPS-FLO`/`MIPS-FHI` follow the output BITPIX and are derived from the display cutoffs.
- CFA images saved to SER without `ROWORDER` get the Bayer pattern of the default row order (#2034).
- `stack` accepts rejection parameters in scientific notation and refuses `inf` and `nan` (#1993).
- `OBJCTRA`/`OBJCTDEC` written in decimal degrees are read for the centre of the solve.
- `requires` compares with script version 1.5.0.

### Live stacking, FITS compression and AI runtime

- `start_ls -watch_files`: the folder is polled (`Engine::poll_live_stack`) and every finished frame is
  calibrated, registered and stacked. The frontends run the same loop (`Engine::run_live_session`):
  the CLI inside `exec`/`script` (a line with `stop_ls` after the opening of the session is run once the
  session stops; Ctrl+C stops it cleanly and leaves the running stack on disk) and the `live`
  subcommand (`astrot-cli live -session=<script.ssf>` or the options of `start_ls`, with
  `-frames=N`, `-warmup=MS` and `--quiet` for automation); the Live Stacking window of the application
  runs it on its worker and follows it through `LiveStackControl` (progress counters, error text and a
  Stop that never blocks the interface while a frame is processed).
- `start_ls -gradient_removal`: a linear gradient is removed from every calibrated frame before the
  stacking.
- `setcompress 1 -type=hcompress [q]` writes FITS `HCOMPRESS_1` tiles (the `hcompress` crate, lossless
  H-transform, `SCALE = 0`; quantized float tiles as the other methods); the codec, its licence notices
  and the Astropy comparisons of `tests` cover the writer and the reader.
- ONNX inference selects a provider per platform: DirectML on Windows x86_64, the WebGPU plugin on
  Linux (Vulkan and a physical GPU required), CoreML where the macOS runtime provides it, and the
  CPU fallback everywhere. `rar -provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU` selects one
  explicitly; provider availability is not taken as proof of physical-GPU execution.
- Intel macOS keeps ONNX Runtime 1.23.2, the last x86_64 wheel; the bridges receive the trusted
  model folder as `--models-dir` and refuse paths outside it, the RAR store bundle is verified by
  the host before use, and the CPU fallback is explicit when no provider is available.

### StarNet and AI tools

- StarNet works as in TStar: the dialog has the linear stretch, the star mask, the GPU choice and the
  stride (16 to 2048); the starless image opens as the new view `<title>_starless`, the image itself is
  left as it was, and with the mask the stars removed open as `<title>_starmask`. On macOS StarNet
  takes the `-i`, `-o` and `-s` options.
- `seqstarnet` writes the star mask of every frame as `starmask_<name>` unless `-nostarmask` is given.
- `download_models` deletes the 1.8 GB Cosmic Clarity archive once its models are extracted.
- The Cosmic Clarity bridge starts again (the model check called a function that does not exist).

### Interface

- The compact dialogs (Save Options, RGB Combination, About, Updates) open as tall as their rows, and
  the Updates window fits again when its content changes; the Save Options labels lost a doubled colon.
- The minigame and its `Ctrl+M` shortcut are removed.
- `astrot-cli render` shows a bottom-up image the way the application does.

### File safety and robustness

- Every file the suite writes is published in one step: the bytes go to a `.astrot-write-`
  temporary file in the destination directory, are flushed to the disk, and a rename makes them
  visible. A crash, a full disk or a power loss during a save leaves the previous file intact
  instead of a truncated one. This covers the image writers (FITS, XISF, TIFF, PNG, JPEG), the
  exports of `astrot-io`, the tile-compressed writer and the live stacking result.
- A settings file that cannot be parsed is copied aside as `settings.json.broken-<timestamp>`
  (one copy per damaged text), the reason is written to the session log and the settings of the
  session are the defaults: a damaged file is no longer replaced in silence. Every save keeps the
  previous file as `settings.json.bak`.
- The time limits of the long operations (AI tools, plate solving, downloads) are on by default:
  a command that hangs stops after a generous deadline (never under half an hour) instead of
  holding the process; the option "No time limit on long operations" removes them for the person
  who wants to wait without a deadline.
- A panic that escapes the dispatch or the interface is written to the session log (thread,
  place and backtrace) by the logger hook, which the application installs before anything that
  can panic runs; the log is the record a desktop launch without a console still keeps.
- The translation check no longer checks Italian only: every painted label must have a row in all
  five languages (English, Italian, Spanish, French and German), and the report of the translators
  separates the labels missing from a language from the ones missing from every table.

### Performance

- Star extraction (SEP) builds its pixel stack lazily: White Balance runs about 30% faster.
- Planetary Wavelets computes one forward transform per channel and the gains once per setting.
- The x86_64 Windows build links with `rust-lld`, on every core.

### Packaging

- A release carries only the six platform installers: the native MSI of Windows, the disk
  image of macOS and the AppImage with the Debian package of Linux, one per architecture. The
  portable archives and the Linux packaging smoke job of CI are gone; `publish` verifies the eight
  packages and writes `SHA256SUMS.txt`.
- Windows ARM64 packages (`AstroT_Setup_<version>_arm64.msi`), built on the `windows-11-arm` runner
  of the release workflow, with the ARM64 Python runtime of the AI tools; `build_release.bat /arm64`
  builds them locally. The update check picks the package of the architecture.
- macOS packages target macOS 14 or later, on both Intel and Apple Silicon; the bundled native
  dependencies are checked against that minimum.
- Pushes to `main` run CI first. A successful CI run triggers the six native release builds for the
  same commit; publication replaces the existing release of the same version after all gates pass.
- Every CI and release job writes the errors of its checks to a text file; the final gates join them
  into the one summary of the run (`AstroT-CI-summary.txt`, `AstroT-release-summary.txt`, see above).
  No Dependabot configuration is kept: dependency updates are deliberate, reviewed commits.
- The Windows ARM64 Python runtime no longer requires `vcruntime140_1.dll`, which only x64 code loads.
- The local tools follow the newest stable Rust as the CI does (`cargo xtask` updates it once a day).

### Documentation

- `docs/commands.md`: the reference of every command, generated from the registry.
- `docs/models.md`: the licence of every AI bundle, the Hugging Face mirror of the GraXpert networks
  and the requirements of the Python AI tools.
- `LICENSE-THIRD-PARTY.md`: the network files of the AI bundles are listed by name next to the
  upstream project of their licence.

## [1.0.0] - 2026-11-01

First public release.

### Workspace and interface

- Desktop workspace for Windows, macOS and Linux with toolbar, menus and MDI sub-windows, organised
  into five top-level menus (`Project`, `Process`, `Stacking`, `Mask`, `View`) and ten first-level
  `Process` categories (`Stretch Tools`, `Color Management`, `AI Processing`, `Channel Operations`,
  `Filters & Enhancement`, `Stars, PSF & Optics`, `Astrometry & Photometry`, `Planetary & Solar`,
  `Utilities` including `VeraLux`, and `Effects`).
- Dropdown menus cap their height at 90% of the screen height and scroll smoothly with top/bottom
  directional arrow controls and hidden scrollbars on compact displays.
- Left sidebar with Console, Header and History; right sidebar with Previews, localised Search
  (`Ctrl+K`), Stats and the Script page of the JavaScript console. Both sidebars slide open and
  resize from their edge.
- Keyboard shortcuts across the workspace (`Ctrl+O`, `Ctrl+S`, `Ctrl+Z`, `Ctrl+Shift+Z` / `Ctrl+Y`,
  `Ctrl+0`, `Ctrl+1`, `Ctrl++`, `Ctrl+-`, `Ctrl+K`, `Ctrl+W`, `F1`) with shortcut hints in toolbar
  tooltips.
- Dark interface with orange accents, rounded spin boxes, sliders and check boxes, and a uniform
  button style in every dialog.
- Tool windows open centred and clamped to the workspace so they stay usable on compact screens;
  windows with many parameters group them in titled boxes laid out in two columns.
- Sub-windows resize from every edge and corner, fade in and out, and can be tiled in a grid, side by
  side or stacked.
- Image window strips: NAME duplicates or renames a view, LINK links the pan and zoom of two views,
  ADAPT gives a window the size of another. Shift and a drag on an image open the selection as a new
  view.
- Command search over the whole registry, a manual in the Help window, a welcome screen and the About
  window.
- Tools run on a worker thread; the interface stays responsive and each result lands with its undo
  step.
- Files open through the system dialog, several at a time or by drag and drop, and load in the
  background.
- Resource monitor for processor and memory load on every platform.
- Settings, models and caches are stored in the standard locations of each operating system.

### File formats

- FITS with tile compression, XISF (with parallel byte shuffling), TIFF with its ICC profile, PNG,
  JPEG, WebP, JXL, BMP, NetPBM and PSB parallel export, SER, AVI, the RAW formats of the major
  camera makers and the project format.
- Bayer and X-Trans demosaicing with all ten algorithms parallelised (including AMaZE, RCD,
  BayerFast, edge-aware and Markesteijn).
- Header Editor with add, update, delete and import of FITS keywords.
- FITS Bundle export: several images written as the extensions of one multi-extension FITS file.
- Color Profile Management: assignment of and conversion to sRGB, Adobe RGB, ProPhoto RGB, Linear RGB
  or an ICC profile file.

### Calibration, registration and stacking

- Image Calibration with master bias, dark and flat creation, synthetic offset, dark optimisation and
  cosmetic correction.
- Registration with star detection, shift, similarity, affine and homography transforms, frame
  selection and quality weighting; comet registration with the comet picked on the first and last
  frame.
- Stacking by sum, mean with rejection (percentile, MAD, sigma, winsorized sigma and others), median,
  extremes, normalised and weighted combination and drizzle.
- Multi-frame deconvolution of aligned frames.
- Live Stacking: a watched folder stacked frame by frame, with master dark and flat calibration and
  star registration on the first frame.
- Stacking projects with their folder structure, and batch conversion of RAW files to FITS, XISF or
  TIFF.

### Planetary

- Frame selection, multipoint alignment and stacking, surface and limb registration, derotation,
  wavelet sharpening and planetary projection, for video and SER sequences.

### Color, tone and structure

- Photometric Color Calibration (PCC) and PCC Distribution with the scatter plots of the reference
  stars.
- Spectrophotometric Color Calibration (SPCC) with the bundled spectral database, background method,
  gradient surface method and full 3x3 color matrix.
- Spectrophotometric Standard Star Calibration (SSSC): the system response solved from the Gaia
  spectra through the filter curves alone, with one gain per channel or a color-dependent gain from
  50 stars.
- Background extraction with polynomial, RBF and sampled models, and catalogue-referenced background
  extraction.
- Background neutralization, SCNR, Magenta Correction, saturation, selective color and temperature
  and tint.
- Histogram Transformation, Generalized Hyperbolic Stretch, ArcSinh, Auto Stretch, Star Stretch and
  Curves on R, G, B and L* with interactive graph editors and histograms.
- Convolution / Deconvolution: convolution, Richardson-Lucy, Split Bregman, Wiener, Van Cittert and
  Larson-Sekanina, with a parametric or stellar PSF, the PSF Estimator, classical denoise (TV,
  non-local means, bilateral, Gaussian, median and wavelet) and multi-frame deconvolution.
- Star Recomposition, Align Channels, Continuum Subtraction, Star Analysis, morphology, multiscale
  decomposition, CLAHE and Wavescale HDR.
- Rotate & Crop with a rotated rectangle drawn on the image, aspect ratio presets and batch crop.

### Effects

- RawEditor (Light and Color): exposure, tone, white balance, HSL, color grading, curves, detail,
  vignette and grain, with a live preview.
- AstroSpike: artificial diffraction spikes, secondary spikes, halos and rainbow effects on the
  detected stars, with stars added or erased by hand on the canvas.
- Diffraction Spikes: spikes computed from a simulated telescope pupil, with its aperture, central
  obstruction, spider vanes and rotation.

### Masks

- Create Mask, Apply Mask, Remove Mask, Invert Mask and Show Overlay; the mask is drawn over the
  view as a red tint, switched on and off per view.

### AI

- Model store for GraXpert (background, denoise, object and stellar deconvolution), the Aberration
  Remover (managed directly from its AI Processing dialog) and Cosmic Clarity. Every file is pinned
  by size and SHA-256; downloads resume after an interruption, and a payload that does not match is
  deleted.
- Models run in the Python runtime included in every package (CPython 3.13 with numpy, tifffile,
  astropy and ONNX Runtime), on the GPU through DirectML on Windows and on the CPU elsewhere.
- Cosmic Clarity: sharpening, denoise, 2x, 3x and 4x super-resolution and satellite trail removal.
- The suite works without any model installed: an AI command reports the missing bundle and the
  command that installs it.

### Catalogues and network

- Native plate solver and ASTAP integration, with the solution written to the header.
- SIMBAD, VizieR, Gaia DR3 and HiPS sky surveys, with an on-disk cache of the tiles.
- Gaia Local Library: the Gaia DR3 stars of a sky region and their XP spectra kept on disk, used by the
  local Gaia catalogue, SPCC and SSSC.
- AstroBin Exporter: the acquisition CSV of AstroBin, grouped by night, filter and exposure.
- `cargo xtask data` fetches the pinned catalogues and the spectral database listed in `data.lock` and
  verifies their SHA-256.
- An offline switch respected by every command.

### Scripting and automation

- Script files (`.ssf`, `.tss`) with a script browser and the Script Runner, a JavaScript console with
  its API reference, and `.jsonl` tours that drive the interface.
- Bundles and Workflows: Function Bundles, View Bundles and step-by-step workflows.
- Table Documents: tables of named columns and rows, edited in the session and saved as CSV.
- `astrot-cli`: the command registry, the executor, the viewer renderer and the headless snapshot of
  the interface.
- A TCP control protocol that opens windows, clicks widgets and takes screenshots of a running
  application.

### Installation and updates

- Every package is built with fat link-time optimisation in one code generation unit and includes
  the Python runtime of the AI tools, the catalogues and the spectral database.
- Windows 10 and 11 x86_64: installer in English and Italian with licence page, Start menu entry,
  optional desktop icon and uninstaller; no Visual C++ Redistributable is required.
- macOS 11 or newer: one disk image for Apple Silicon and one for Intel, each with the Python runtime of
  its architecture.
- Linux x86_64 and ARM64: AppImage and Debian package, for glibc 2.31 or newer.
- A message with the reason and its remedy when the graphics driver cannot open the window.
- Update check against the release feed, with the release notes, the download of the platform package
  and verification against the published checksum; it can be switched off in the settings.

### Languages

- English, Italian, Spanish, French and German, with every interface string present in all five
  languages and verified on every build.
