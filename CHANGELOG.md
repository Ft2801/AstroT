# Changelog

AstroT 1.0.0: what the suite contains, section by section.

The version follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 1.0.0

### The application

- A desktop workspace for Windows, macOS and Linux: toolbar, menus, MDI sub-windows, the left
  sidebar with Console, Header and History, the right sidebar with Previews, Search, Stats and
  Script, the pixel inspector, the plot windows and the session snapshots.
- Nine file formats read and written: FITS with tile compression, XISF, TIFF with its ICC profile,
  PNG, JPEG, the RAW containers of the major camera makers, SER, AVI and the project format.
- Bayer and X-Trans demosaicing, including the edge-aware and markesteijn variants and the pass
  count of the Bayer and X-Trans grids.
- A command palette over the whole registry, a tutorial in nine sections, a welcome screen and the
  credits window with the link of every project the suite is built on.
- The logo of the empty workspace is drawn from its vector source at the size it takes on the
  screen, sharp at every scale of the display.
- The resource monitor reports the load of the processor and the memory on Windows, macOS and
  Linux, and the memory budgets of the multipoint stacking and of the deconvolution follow the
  memory of the machine.
- Settings, models and caches live where each system keeps them: `%APPDATA%` and `%LOCALAPPDATA%`
  on Windows, `~/.config` and the XDG data and cache directories on macOS and Linux.

### Calibration, registration and stacking

- Master bias or synthetic offset, master dark with optional optimisation, master flat and the
  cosmetic correction.
- Star detection, the affine transform, quality weighting and frame selection.
- Sum, mean with the rejection algorithms (percentile, MAD, sigma, winsorised sigma), median,
  extreme combination, normalised and weighted combination, drizzle on a scaled grid.
- Multiframe deconvolution of the aligned frames.

### Planetary

- Frame selection, multipoint alignment, surface and limb registration, de-rotation, wavelet
  sharpening and the stacking of a video or a SER sequence.

### Colour, tone and structure

- SPCC with the bundled spectral database, PCC against a catalogue, manual background
  neutralisation.
- Histogram transformation, GHS, arc-sinh, auto stretch, curves on R/G/B and L*, saturation,
  selective colour and SCNR.
- Background extraction with polynomial, RBF and sampled models, gradient removal, morphology,
  multiscale decomposition and deconvolution (Richardson-Lucy, Wiener, Van Cittert, blind).

### AI

- The model store: GraXpert (background, denoise, object and stellar deconvolution), the
  aberration remover and Cosmic Clarity (sharpening, denoise, star removal, super-resolution).
- Every file is pinned by size and SHA-256 in the manifest, downloads resume after an interruption,
  and a payload that does not match is deleted and never run.
- The networks run in the Python runtime every package carries (CPython 3.13 with numpy, tifffile,
  astropy and ONNX Runtime), so nothing has to be installed next to AstroT. On Windows ONNX Runtime
  runs through DirectML, on any AMD, Intel or NVIDIA GPU, and falls back to the CPU elsewhere.
- Cosmic Clarity sharpens stars and non-stellar detail with its own PSF, denoises luminance and
  colour, and enlarges by 2x, 3x or 4x, in tiles that fit any image size; the aberration remover
  works in overlapping tiles of the size the user picks.
- The suite works without any model installed: an AI command reports the missing bundle and names
  the call that installs it.

### Scripting and automation

- Three dialects over one engine: `.ssf` and `.tss` scripts, JavaScript with the console and its
  API reference, and `.jsonl` tours that drive the interface.
- `astrot-cli`: the registry, the executor, the renderer of the viewer display and the headless
  snapshot of the interface.
- A TCP control protocol that opens windows, clicks widgets and takes screenshots of a running
  application.

### Catalogues and network

- SIMBAD, VizieR, Gaia DR3 and the HiPS sky surveys, with an on-disk cache of the tiles.
- `cargo xtask data` fetches the pinned catalogues and the spectral database listed in `data.lock`
  and verifies their SHA-256.
- An offline switch that every command respects: a session can be run with no network at all.

### Installation and updates

- Windows: Inno Setup wizard in English and Italian, with the licence page, the changelog page, the
  Start menu entry, the optional desktop icon and the uninstaller. The executables carry the icon
  of the application and their version information, and the application opens without a console.
- macOS: a universal application bundle in a disk image, signed and notarisable, with a Python
  runtime for Apple Silicon and one for Intel.
- Linux: a portable AppImage and a Debian package with the desktop entry and the icons of every
  size.
- The update check reads the release feed, shows the notes, downloads the package of the platform
  and its architecture, verifies it against the published checksum and offers to run it; a package
  the checksum file does not list is never downloaded. It runs two seconds after start-up and can
  be switched off in the settings.

### Languages

- English, Italian, Spanish, French and German, with every string the interface translates present
  in all five languages and checked on every push.
