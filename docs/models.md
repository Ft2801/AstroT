# Model bundles

The AI functions of the suite (background removal, denoise, deconvolution, star removal,
sharpening, aberration removal) run networks that belong to other projects. AstroT does not
redistribute them: it fetches them from the projects that publish them, checks them against a
manifest and keeps them outside the repository, in a store the user owns.

This page documents the store, the manifest, the commands and the licences.

## The store

| Platform      | Default location                                                    |
| ------------- | ------------------------------------------------------------------- |
| All           | `$ASTROT_MODELS_DIR`, when the variable is set                      |
| Linux / macOS | `$XDG_DATA_HOME/AstroT/models`, else `~/.local/share/AstroT/models` |
| Windows       | `%LOCALAPPDATA%/AstroT/models`                                      |

The layout is one directory per bundle:

```text
<store>/graxpert/graxpert-denoise-3.0.2.onnx
<store>/graxpert/graxpert-denoise-3.0.2.onnx.part      a download that is not finished
<store>/rar/model_v2_5_0.onnx
<store>/cosmic-clarity/SASPro_Models_AI4.zip     during the download only
<store>/cosmic-clarity/models/                    the extracted models
```

The `.part` file of an interrupted download is resumed from the byte it reached, not restarted. A
server that ignores the range request is detected (it answers `200` instead of `206`) and the file
is taken again from zero, so a mirror cannot corrupt a model by ignoring the header.

## The manifest

`crates/astrot-net/src/models.rs` holds the manifest. Every file names its URL, the size, the
SHA-256 and, when one exists, a mirror. A model is moved from `.part` to its final name only after
both match; a file that does not match is deleted.

Each entry pins the size and the digest of the asset as its publisher ships it. To pin a release:

```bash
# 1. Record the size and the digest of the new asset.
curl -fL -o /tmp/model.onnx <url>
stat -c %s /tmp/model.onnx
sha256sum /tmp/model.onnx

# 2. Update the entry in crates/astrot-net/src/models.rs.

# 3. Check the store against the manifest.
cargo run -p astrot-cli -- exec "models verify rar"
```

A bundle whose manifest entry has no checksum reports itself as unpinned and is not downloaded:
the store refuses to install bytes it cannot check.

## The command

```text
models                          the bundles, their size, their licence and their state
models list                     the same, explicitly
models get graxpert             download and verify a bundle, resuming what is on disk
models verify rar               re-check the bytes of an installed bundle
models remove cosmic-clarity    delete a bundle and its unfinished downloads
models dir                      the directory the store is rooted at
```

`models get` is idempotent: an installed and verified bundle is not downloaded again. The command
is also what the two installer commands of the workspace use, so there is exactly one way a model
arrives on disk:

- `download_rar` (invoked from Process -> AI Processing -> Aberration Remover) stores the verified
  aberration model in the local model store, where the Aberration Remover dialog picks it up
  automatically;
- `download_models` fetches the Cosmic Clarity archive through the store, checks it and extracts
  it into the models directory the cosmic tools read (`core.cosmic_models_dir`, else the default);
  the 1.8 GB archive is deleted once its models are out (`models list` then reports the bundle as
  installed from the extracted models), and a new download fetches it again.

## The bundles

| Bundle           | Files                                                                                    | Size    | Producer                                    |
| ---------------- | ---------------------------------------------------------------------------------------- | ------- | ------------------------------------------- |
| `graxpert`       | background 1.0.1, denoise 3.0.2, deconvolution object 1.0.1, deconvolution stellar 1.0.0 | 1.16 GB | GraXpert (Frank Sackenheim, Steffen Hirtle) |
| `rar`            | aberration remover 2.5.0                                                                 | 24.7 MB | Riccardo Alberghi                           |
| `cosmic-clarity` | sharpening, denoise, star removal and super-resolution (AI4)                             | 1.81 GB | Seti Astro (Franklin Marek)                 |

## Who runs the networks

The networks are run by the Python bridges of `scripts/`, in the interpreter every package of AstroT
carries (`packaging/python/setup_python.py`, see BUILDING.md): `cosmic_bridge.py` for Cosmic
Clarity, `rar_worker.py` for the aberration remover, `graxpert_bridge.py` for the files GraXpert
reads and writes, `starnet_converter.py` for StarNet. ONNX Runtime picks the GPU when the platform
offers one (DirectML on Windows, CUDA where it is installed) and falls back to the CPU.

On Intel Macs the pinned runtime is ONNX Runtime 1.23.2: it is the last release with an x86_64
wheel, and newer official releases have none. That version predates the model-loading fixes of
1.24.1 and 1.24.3, so the bridges apply a stricter rule there than elsewhere: they load only the
files of the AstroT store, whose SHA-256 the host checks every time it looks the model up (`Store::is_installed`
verifies the bundle before its folder is passed), and they receive the folder that
holds them as `--models-dir` (for Cosmic Clarity the directory the archive was extracted into,
`<store>/cosmic-clarity/models` unless `core.cosmic_models_dir` or `ASTROT_COSMIC_MODELS` names
another one; for the aberration remover the store itself). The rule follows the runtime, not the
system name: it applies wherever the installed `onnxruntime` is older than 1.24.3, so a build that
pins an older runtime elsewhere is protected the same way. Any other path, a symbolic link, or a
run without the folder is refused before the runtime sees the file: a model the user points at
from another directory is refused there instead of being loaded.

The Cosmic Clarity archive is unpacked into `<store>/cosmic-clarity/models` unless
`core.cosmic_models_dir` names another directory; `download_models` writes there and
`cosmic_clarity` reads there, and the installer empties only that directory before it writes the
new models.

## Licences

The networks are **not** part of AstroT and are **not** covered by its GPL-3.0-or-later licence.
Each bundle belongs to the project that publishes it, under the terms that project states; the
manifest records the licence of every bundle and `models list` prints it. GraXpert and the
aberration models are published under their own terms, which the user accepts by downloading them;
Cosmic Clarity is part of Seti Astro Suite Pro, GPL-3.0.

AstroT never downloads a model without being asked, never uploads anything, and works without any
model installed: the AI commands report that the bundle is missing and name the `models get` call
that installs it.
