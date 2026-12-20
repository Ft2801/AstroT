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

## Interface

`AstroTApp` = `Session` (documents, each with image, undo/redo snapshots, history, revision; all
changes through `Session::apply`) + `UiState` (serde: sub-windows in z-order, sidebars, display
options, search, console input). Each frame draws the toolbar, the status bar, the left strip, the
right strip and the MDI area (background, sub-windows, sidebar overlays). Interactions queue
`Pending` actions that run after the frame; the Apply of a tool window runs its command on a
worker thread, the result (the changed image or a new view) lands in a later frame. Undo snapshots
are capped at 10 steps and at a quarter of the memory of the machine. Image windows cache their display texture by
(document revision, display options, preview key); the texture is the display transform of the
suite (`astrot_stretch::display::render`). Large frames are drawn on a thread of their own and the
previous texture stays on show until the new one arrives. Tool previews are worked out when a
slider is released, first on a proxy of 2048 pixels and then at the full size of the frame on a
background thread; histograms and clipping values follow the sliders. The background work runs in
its own thread pool, so the counts the window waits for never queue behind it.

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
