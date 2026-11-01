# Changelog

AstroT 1.0.0: what the suite contains, section by section.

The version follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 1.0.0

### The application

- File > Save with Burn Annotations also burns the circles, rectangles, arrows and texts drawn with the
  Annotation Tool.
- A desktop workspace for Windows, macOS and Linux: toolbar, menus, MDI sub-windows, the left
  sidebar with Console, Header and History, the right sidebar with Previews, Search, Stats and the
  Script page of the JavaScript console,
  the pixel inspector, the plot windows and the session snapshots.
- The startup splash in its own frameless window, centred on the screen, with the staged messages
  and the progress bar; the window then opens maximized and fades in.
- The sidebars slide open and closed in 250 ms; the left one is 350 px wide and the right one
  175 px (Search and Stats one and a half times that, Script three times); both resize with the handle on their edge.
  The console shows the time of every line, keeps a progress line in place while it updates, and
  opens for two seconds on a new message unless the "Auto-open console on log" box is off.
- Sub-windows resize from every edge and corner down to 250 x 350, fade in when they open and fade
  out when they close, and grow to fit their content when they appear.
- The strips of the image windows: NAME dragged onto the workspace duplicates the view and a double
  click renames it, LINK dragged onto another view links the pan and zoom of the views, ADAPT
  dragged onto a window gives it the same size. Shift and a drag on an image open the selected
  area as a new view.
- The Previews page lists the collapsed views and opens by itself when the first view collapses.
- The menus open with the entries of TStar in TStar order, followed by the other tools of the
  family; the View menu tiles the views in a grid, stacked or side by side.
- Files open through the dialog of the system, several at a time, and by dropping them on the
  window; they are read in the background and appear one after the other.
- The tools run on a worker thread: the window keeps answering, the image being processed shows
  the running tool, and the result lands with its undo step when the work is done.
- The display stretch of the views is computed on every core.
- The tool windows of the TStar tools carry the layout of their TStar dialog: the same rows,
  groups, labels, ranges, defaults, buttons, titles and sizes in the dark Fusion palette, opened in
  the centre of the workspace; the options of the Siril and SASPro versions of a tool follow the
  TStar rows. Curves has its graph editor (points added, dragged and removed on the curve over the
  histogram), Histogram and GHS their histogram widget with zoom, ghost and transfer curve, and
  Background Neutralization and GHS take a rectangle drawn on the image.
- Nine file formats read and written: FITS with tile compression, XISF, TIFF with its ICC profile,
  PNG, JPEG, the RAW containers of the major camera makers, SER, AVI and the project format.
- Bayer and X-Trans demosaicing, including the edge-aware and markesteijn variants and the pass
  count of the Bayer and X-Trans grids.
- A command palette over the whole registry, a tutorial in nine sections, a welcome screen and the
  About window with the author, the three links, the year and the build time.
- The logo of the empty workspace is drawn from its vector source at the size it takes on the
  screen, sharp at every scale of the display.
- The resource monitor reports the load of the processor and the memory on Windows, macOS and
  Linux, and the memory budgets of the multipoint stacking and of the deconvolution follow the
  memory of the machine.
- Settings, models and caches live where each system keeps them: `%APPDATA%` and `%LOCALAPPDATA%`
  on Windows, `~/.config` and the XDG data and cache directories on macOS and Linux.

### Calibration, registration and stacking

- Image Registration lists the frames of a folder with their status, shifts and star counts, takes
  the reference by hand or from the star counts, and runs the star alignment with the detection
  sigma, the star limits, rotation and the sub-pixel option of the window.
- New Stacking Project creates the folder structure of a project (biases, darks, flats, lights,
  process, output) from a location and a name; Convert RAW Files to FITS writes a list of files
  as FITS, XISF or TIFF of 16 or 32 bits, with debayering of the colour cameras, and the same
  conversion is the command `convert_raw_fits`.
- Script Runner holds the script, its variables, the load and save of `.tss` files and the output
  of the run.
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

- Magenta Correction can be restricted to the stars with the star mask of the dialog.
- Star Recomposition stretches the star layer with the colour method (independent, human or even
  weighted luminance, saturation) and the blending (clip, rescale, RGB blend, global rescale) of
  the dialog.
- Align Channels registers other views on a reference view with the rotation, scale and detection
  threshold of the dialog (the command `align_views`).
- Continuum Subtraction runs the whole pipeline on the starry and starless pairs (the command
  `continuum_pipeline`), and Star Analysis measures the stars with flux, half flux radius,
  eccentricity and axes above a sigma threshold (the commands `star_stats` and `extract_stars`).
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

- Plate Solving offers a native solver beside ASTAP: the stars of the frame are matched with the Gaia
  stars of the field around the centre and the scale given, and the solution is written in the header.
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
