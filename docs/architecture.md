# Architecture

## Layers (enforced by `cargo xtask layers`)

| Layer | Crates                                                                                                                               | Role                                                                                |
| ----- | ------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------- |
| L0    | astrot-core, astrot-par, astrot-stats, astrot-fftw, astrot-lcmsff                                                                    | image model (planar f32, nominal [0,1]), parallelism, FFTW/LCMS bridges, statistics |
| L1    | astrot-fits, astrot-xisf, astrot-expr, astrot-cv, astrot-gsl, astrot-demosaic, astrot-net                                            | format crates, expression languages, kernels and network, on top of L0 only         |
| L2    | astrot-io                                                                                                                            | format detection and load/save dispatch                                             |
| L3    | astrot-stretch, astrot-ops, astrot-filters, astrot-color, astrot-calib, astrot-seq, astrot-register, astrot-stack, astrot-background | pure, deterministic processing                                                      |
| L4    | astrot-engine                                                                                                                        | command registry, word parser, parameter schemas, scripts, history                  |
| L5    | astrot-ui                                                                                                                            | the interface on egui (no windowing), control dispatcher, headless renderer         |
| L6    | astrot-cli, astrot-app                                                                                                               | binaries: `astrot-cli` (headless) and `astrot` (the application, eframe/glow)       |

Only L5 and L6 may depend on egui/eframe/winit/rfd.

## Command model

`CommandSpec` = canonical name, aliases (the alternative spellings a script may use),
usage, summary, origins, `needs_image`, `records_history`, parser (words to canonical JSON),
executor (JSON to effect), `params` (the dialog schema, with the labels and the ranges of the
window). The JSON form is the contract: GUI dialogs, CLI lines, .atsf scripts, JSON presets and
the control channel meet there, so history replays exactly. `Engine::exec_json` wraps every
executor in `catch_panic`.

## Parallel work

Loops go through `astrot-par` (`parx` in each crate). The helpers that work on samples or rows
(`each_mut`, `map_collect`, `collect_range`) stay on one core under 32768 items; a few heavy pieces
(frames, channels, tiles) go through `parx::tasks`, `task_range` and `each_task`. The result never
depends on the number of cores: sums whose order counts, random draws and the integration of the
frames keep their order.

The number of cores the user allows (the setting of the threads, `setcpu`) lives in
`astrot_core::host::cores()`, and `with_cores` runs a command inside a pool of that size. Code that
sizes its own work asks `cores()`, never the system.

## Memory

The samples of an image and of a mask are `astrot_core::Samples`: a copy shares them with the
original, and the first change of either makes its own. Undo steps, previews and worker threads
therefore copy images freely, and the history counts pixels held by several steps once.

FITS files are read by parts (`astrot-fits/src/source.rs`): the headers without the data, the pixels
in blocks decoded on every core, and of a compressed frame only the rows of tiles asked for, so a
stack of `.fz` frames needs no more memory than one of plain frames.

## Interface

`AstroTApp` = `Session` (documents, each with image, undo/redo snapshots, history, revision; all
changes through `Session::apply`) + `UiState` (serde: sub-windows in z-order, sidebars, display
options, search, console input). Each frame draws the toolbar, the status bar, the left strip, the
right strip and the MDI area (background, sub-windows, sidebar overlays). Interactions queue
`Pending` actions that run after the frame; the Apply of a tool window runs its command on a worker
thread, the result (the changed image or a new view) lands in a later frame. Undo snapshots are
capped at 10 steps; past a quarter of the memory of the machine, or when it is short, the older ones
move to temporary files (`states.rs`). Projects are written and read by worker threads
(`projectjob.rs`). Image windows cache their view by (document revision, display options, preview
key): `docview` draws a small picture of the whole frame and, over it, the part on screen with the
pixels the zoom asks for, through the display transform of the suite (`astrot_stretch::display`).
Large frames are drawn on a thread of their own and the previous view stays on show until the new
one arrives. Tool previews are worked out when a slider is released, first on a proxy of 2048 pixels
and then at the full size of the frame on a background thread; histograms and clipping values follow
the sliders. The background work runs in its own thread pool, so the counts the window waits for
never queue behind it.

The tool windows share their parts: `qt::value_slider` and `Form::value_field` draw a value as a
slider and a box with arrows, `tstar_dialogs::arranged` puts the buttons in their order (Reset,
Preview and the extras on the left, Close and Apply on the right), and `viewzoom` holds the zoom of
the previews. `viewzoom::canvas_view` reads the wheel and the drags, `viewzoom::canvas_bar` draws the
bar centred under the picture; a preview worked out on a reduced copy calls `set_canvas_unit`, so
that the bar counts the pixels of the image. Buttons drawn by hand take a name with `qt::named` for
the screen readers.

Hosts: `astrot-app` (eframe/glow window, TCP control server, screenshots by
`ViewportCommand::Screenshot`) and `astrot_ui::Headless` (egui context without a window plus a CPU
rasteriser of the tessellated meshes, used by `astrot-cli snapshot` and the tests).

## Data

`data.lock` pins every runtime catalogue and the spectral database with its source and its
SHA-256. Release packages carry them in `data/` and work offline. `cargo xtask data` fetches them
into the runtime lookup path. That command verifies every digest and is the only data-preparation
step that needs the network.

## External tools

The optional third-party programs are reached through ordinary engine commands, never by linking
their code into the engine. Each integration resolves its executable from the Settings (or the
environment override), validates any database or model it needs, stages the input in a temporary
directory and reports a missing tool instead of degrading silently. ASTAP solves fields, the
GraXpert and StarNet++ executables process images, the RCAstro CLI runs the three RCAstro
products, and a local astrometry.net `solve-field` can solve blind or locally. None of them is
bundled or contacted without an explicit request. Their commands, settings and setup are listed
in the README; the downloadable networks, their store and their licences are in `docs/models.md`.

## Distribution (the `packaging/` directory)

The installers are part of the source tree, not of a build farm: `packaging/windows/` stages the
installation and writes the WiX source of the native MSI, `packaging/macos/` bundles, signs and packs the disk image,
`packaging/linux/` builds the AppImage and the Debian package. The pictures of all three come from
`packaging/scripts/make_assets.py`, which renders them from the same logo and the same typeface the
application uses, so no installer carries a stale mark.

The update check of the application reads the same names those scripts produce: a release publishes
`AstroT-<version>-windows-<arch>.msi`, `AstroT-<version>-macos-<arch>.dmg` and
`AstroT-<version>-linux-<arch>.deb` for `x86_64` and `arm64`, and `SHA256SUMS.txt` lists them all.
`docs/models.md` covers the other half of the distribution: the AI networks, which are never
bundled and are downloaded on request with a pinned size and SHA-256.
