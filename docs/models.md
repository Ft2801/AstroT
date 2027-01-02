# Model bundles

The AI functions of the suite (background removal, denoise, deconvolution, star removal,
sharpening, aberration removal) run networks that belong to other projects. AstroT does not
redistribute them: it fetches them from the project release endpoint or the pinned mirror named in
the manifest, checks them against the pinned size and SHA-256, and keeps them outside the
repository, in a store the user owns. The GraXpert files come from the third-party
`jromanghf/graxpert-models` Hugging Face mirror; the other files come from their project releases.

This page documents the store, the manifest, the commands and the licenses.

## The store

| Platform      | Default location                                                    |
| ------------- | ------------------------------------------------------------------- |
| All           | `$ASTROT_MODELS_DIR`, when the variable is set                      |
| Linux / macOS | `$XDG_DATA_HOME/AstroT/models`, else `~/.local/share/AstroT/models` |
| Windows       | `%LOCALAPPDATA%\AstroT\models`                                      |

The layout is one directory per bundle:

```text
<store>/graxpert/graxpert-denoise-3.0.2.onnx
<store>/graxpert/graxpert-denoise-3.0.2.onnx.part      a download that is not finished
<store>/rar/model_v2_5_0.onnx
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
models remove rar               delete a bundle and its unfinished downloads
models dir                      the directory the store is rooted at
```

`models get` is idempotent while the verified files are still in the store: an installed bundle is
not downloaded again. `download_rar` (invoked from Process -> AI Processing -> Aberration Remover)
uses the same store, where the Aberration Remover dialog picks the model up automatically.

## The bundles

| Bundle     | Files                                                                                    | Size    | Producer                                    |
| ---------- | ---------------------------------------------------------------------------------------- | ------- | ------------------------------------------- |
| `graxpert` | background 1.0.1, denoise 3.0.2, deconvolution object 1.0.1, deconvolution stellar 1.0.0 | 1.25 GB | GraXpert (Frank Sackenheim, Steffen Hirtle) |
| `rar`      | aberration remover 2.5.0                                                                 | 24.7 MB | Riccardo Alberghi                           |

The `rar` bundle is consumed by its AstroT command. The `graxpert` bundle
is a pinned download in the store, but the external `graxpert` integration does not read it:
GraXpert selects and manages its own models. `models get graxpert` does not configure GraXpert.

## Who runs the networks

The aberration remover runs in the Python bridge `scripts/rar_worker.py`, in the interpreter every
package of AstroT carries (`packaging/python/setup_python.py`, see BUILDING.md). GraXpert and StarNet++ run in their own
external executables; `graxpert_bridge.py` converts the image to and from the TIFF format GraXpert
reads and writes, and `starnet_converter.py` performs the equivalent conversion for StarNet++.
Neither conversion bridge runs a network.

ONNX Runtime selects the execution provider. `Auto` tries the platform order (CoreML, WebGPU, CUDA,
DirectML on macOS; DirectML, CUDA, WebGPU, CoreML on Windows; CUDA, WebGPU, DirectML, CoreML on
Linux) and falls back to the CPU. The packaged providers are DirectML on Windows x86_64, the WebGPU
plugin on Linux and the platform runtime elsewhere; CUDA or another provider requires a runtime
that supplies it. The `rar` command exposes `-provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU`.
WebGPU on Linux needs a Vulkan loader and a compatible physical GPU; a software adapter is used
only when `ORT_WEBGPU_EP_ALLOW_SOFTWARE_ADAPTER=1` is set explicitly. A provider being available or
initialized does not prove that every model node runs on a physical GPU.

On Intel Macs the pinned runtime is ONNX Runtime 1.23.2: it is the last release with an x86_64
wheel, and newer official releases have none. That version predates the model-loading fixes of
1.24.1 and 1.24.3, so the bridges apply a stricter rule there than elsewhere: they load only the
files of the model store, passed to the bridge as `--models-dir`. The `rar` bundle is verified
against its pinned size and SHA-256 before its folder is passed (`Store::is_installed`). The check is
deliberately platform-specific: it applies to the Intel macOS build, the only target pinned to a runtime older than 1.24.3. A different platform with an older
runtime is not covered by this restriction. On Intel macOS, any other path, a symbolic link, or a
run without the folder is refused before the runtime sees the file: a model the user points at
from another directory is refused there instead of being loaded.

## Cosmic Clarity

The Cosmic Clarity models are proprietary: AstroT does not distribute them and does not run them
with its own code. The unmodified Cosmic Clarity package ships in the Python runtime of the AI components
(`packaging/python/cosmic-requirements.txt`, installed without its optional GUI dependencies), and
the tool runs the package's own `cc` command line on a temporary float32 TIFF copy of the image.

The setup of Windows and the disk image of macOS do not hold that Python. AstroT offers to download
it the first time a tool needs it, and a no is never final: the question comes back with the next
tool, and the download stays in **Process > AI Processing > Download AI Components**, in the Settings
and in `ai_runtime get`. Without a connection, `ai_runtime get "-file=..."` takes it from the portable
package downloaded on another computer. An interrupted download goes on from where it stopped.

The first time the tool runs (or with `cosmic_setup`, the Install Now button of Settings > Cosmic
Clarity), `scripts/cosmic_setup.py` calls the package's own installer and downloader: they create
its AI runtime (PyTorch: DirectML or CUDA on Windows, CUDA or ROCm on Linux, MPS on Apple silicon,
CPU on Intel macOS) and download the models into the package's per-user folders
(`%LOCALAPPDATA%\SASpro\runtime\py312` on Windows, `~/Library/Application Support/SASpro/runtime/py312`
on macOS, `~/.local/share/SASpro/runtime/py312` on Linux), where a separate installation of the same
suite finds and shares them. pip and the downloads show their progress on the console. This needs
the network once; `cosmic_setup -repair` (the Repair button) reinstalls the runtime.

## Bridge locations and overrides

The bridge scripts are looked up in `ASTROT_SCRIPTS_DIR`, in the scripts directory of the
installation or checkout, and in the `scripts/` directory of the working directory. The Python
interpreter is `core.python_exe`, then `ASTROT_PYTHON`, then the packaged runtime, then the one
downloaded by `ai_runtime get`, then, on Linux, the default interpreter of the system. A configured interpreter that does not exist is an error, not a
fallback.

The AI commands also accept these overrides:

- `ASTROT_RAR_MODEL`: a model file for `rar` when the verified store bundle is not used;
- `ASTROT_RAR_WORKER`: the aberration-remover worker script;
- `ASTROT_ONNX_THREADS`: a positive integer limiting the ONNX Runtime CPU thread pool;
- `ORT_WEBGPU_EP_ALLOW_SOFTWARE_ADAPTER=1`: allow the WebGPU software adapter, which is not a
  physical GPU.

On Intel macOS the legacy-runtime rule above still applies to an explicitly selected model: it
must be a regular file of the trusted model store, passed with the store folder. A custom
`ASTROT_RAR_MODEL` or `-model=` outside that store is refused before the runtime loads it.

## Licenses

The networks are **not** part of AstroT and are **not** covered by its GPL-3.0-or-later license.
Each bundle belongs to the project that publishes it, under the terms that project states; the
manifest records the license of every bundle and the JSON output of `models list` includes it. The
GraXpert networks are published under CC BY-NC-SA 4.0, whose non-commercial condition is distinct
from the GPL-3.0 license of the GraXpert application; the files are fetched from the third-party
Hugging Face mirror named above. The aberration models are published under CC BY-NC-SA 4.0.
The Cosmic Clarity models are proprietary and are downloaded by the downloader of the Cosmic
Clarity package on the user's computer. The user accepts the applicable terms by downloading a bundle.

AstroT never downloads a model without being asked, never uploads anything, and works without any
model installed: an AI command that needs a model reports it missing instead of producing a
substitute. The bundles are installed with `models get`.
