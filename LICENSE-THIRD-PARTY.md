# Third-Party Licenses and Notices

AstroT is written in Rust and uses the crates listed below, as well as sources listed in
[ATTRIBUTION.md](ATTRIBUTION.md). Release packages include additional components described in the
later sections, including components with their own redistribution terms. This inventory summarises
licence identifiers; it does not replace the licence texts supplied by their respective authors.
The Rust inventory below is regenerated from the pinned `Cargo.lock` with:

```bash
cargo +stable metadata --locked --format-version 1 | python3 -c \
  "import json,sys,collections; d=json.load(sys.stdin); \
   g=collections.defaultdict(set); \
   [g[p.get('license') or 'UNKNOWN'].add(p['name']) for p in d['packages']]; \
   [print(k, '->', len(v)) for k,v in sorted(g.items())]"
```

The sources AstroT carries from TStar, Siril, Seti Astro Suite Pro, RapidRAW and VeraLux Suite are licensed under
GPL-3.0 / AGPL-3.0 and are documented, per file, in [ATTRIBUTION.md](ATTRIBUTION.md); they are not
repeated here. Crate licence expressions below are those declared by their publishers.

---

## Table of Contents

1. [Direct dependencies](#1-direct-dependencies)
2. [License inventory](#2-license-inventory)
3. [AI model bundles (downloaded on request, never distributed)](#3-ai-model-bundles-downloaded-on-request-never-distributed)
4. [Bundled fonts](#4-bundled-fonts)
5. [System libraries used at runtime](#5-system-libraries-used-at-runtime)
6. [Python runtime of the AI bridges](#6-python-runtime-of-the-ai-bridges)
7. [FFTW libraries (installers and archives)](#7-fftw-libraries-installers-and-archives)
8. [AppImage type 2 runtime](#8-appimage-type-2-runtime)

---

## 1. Direct dependencies

Crates named directly in the workspace manifests, with the role they play in AstroT:

| Crate                                        | Version      | License                                       | Role                              |
| -------------------------------------------- | ------------ | --------------------------------------------- | --------------------------------- |
| egui / eframe / epaint                       | 0.37         | MIT OR Apache-2.0                             | GUI toolkit and rasteriser        |
| serde / serde_json                           | 1.x          | MIT OR Apache-2.0                             | JSON commands, state and protocol |
| image, png, tiff, webp, zune-jpeg, jxl-oxide | current lock | MIT OR Apache-2.0                             | Image I/O codecs                  |
| rawloader                                    | 0.37         | LGPL-2.1                                      | Camera RAW file decoding          |
| quick-xml                                    | 0.x          | MIT                                           | FITS/XISF XML                     |
| flate2, zlib-rs                              | 1.x          | MIT OR Apache-2.0 / Zlib                      | DEFLATE compression               |
| lz4_flex                                     | 0.x          | MIT                                           | XISF LZ4 compression              |
| ruzstd                                       | 0.x          | MIT                                           | XISF Zstd decompression           |
| rayon                                        | 1.x          | MIT OR Apache-2.0                             | Data parallelism                  |
| ureq, rustls, webpki-roots                   | 2.x/0.x      | MIT OR Apache-2.0 / ISC                       | HTTPS catalogue queries           |
| lcms2                                        | 6.x          | MIT                                           | ICC colour profiles               |
| jxl-encoder                                  | 0.x          | AGPL-3.0-only OR LicenseRef-Imazen-Commercial | JPEG XL writing                   |
| regex                                        | 1.x          | MIT OR Apache-2.0                             | Script parsing                    |
| thiserror                                    | 2.x          | MIT OR Apache-2.0                             | Error types                       |
| base64                                       | 0.22         | MIT OR Apache-2.0                             | Control protocol payloads         |
| libm                                         | 0.2          | MIT                                           | Exact portable float maths        |

`jxl-encoder` is offered by its author under AGPL-3.0-only (with an alternative commercial
license); it is used here under AGPL-3.0-only, which is compatible with AstroT's GPL-3.0
distribution per section 13 of both licenses.

## 2. License inventory

Every remaining crate in the pinned dependency graph, grouped by its declared SPDX expression
(names alphabetical; 363 crates total at the time of writing, build-specific crates for targets
other than the host may or may not be linked into a given binary):

- **MIT OR Apache-2.0** (176): accesskit, ahash, android-activity, arboard, archmage, archmage-macros, arrayvec, as-raw-xcb-connection, base64, bitflags, bumpalo, cc, cfg-if, core-foundation, core-foundation-sys, core-graphics, core-graphics-types, crc32fast, crossbeam-deque, crossbeam-epoch, crossbeam-utils, displaydoc, document-features, downcast-rs, ecolor, eframe, egui, egui-wgpu, egui-winit, egui_glow, either, emath, enough, enumn, epaint, errno, euclid, fdeflate, find-msvc-tools, fixedbitset, flate2, font-types, foreign-types, foreign-types-macros, foreign-types-shared, form_urlencoded, futures-core, futures-task, futures-util, getrandom, glob, guillotiere, half, hashbrown, hermit-abi, idna, image, itertools, itoa, jni, jni-macros, jni-sys, jni-sys-macros, jobserver, js-sys, jxl-bitstream, jxl-coding, jxl-color, jxl-frame, jxl-grid, jxl-image, jxl-jbr, jxl-modular, jxl-oxide, jxl-oxide-common, jxl-render, jxl-threadpool, jxl-vardct, lazy_static, libc, litrs, lock_api, log, magetypes, memmap2, naga, naga-types, ndk, ndk-context, ndk-sys, num-traits, once_cell, parking_lot, parking_lot_core, percent-encoding, petgraph, pkg-config, plain, png, polycool, proc-macro-crate, proc-macro2, profiling, quick-error, quote, rayon, rayon-core, read-fonts, regex, regex-automata, regex-syntax, renderdoc-sys, rustc_version, rustls-pki-types, rustversion, safe_unaligned_simd, scoped-tls, scopeguard, semver, send_wrapper, serde, serde_core, serde_derive, serde_json, shlex, simdutf8, skrifa, smallvec, smol_str, stable_deref_trait, static_assertions, syn, thiserror, thiserror-impl, toml, toml_datetime, toml_edit, toml_parser, type-map, unicode-properties, unicode-segmentation, unicode-width, ureq, url, version_check, wasm-bindgen, wasm-bindgen-futures, wasm-bindgen-macro, wasm-bindgen-macro-support, wasm-bindgen-shared, web-sys, web-time, webp, weezl, wgpu, wgpu-core, wgpu-core-deps-windows-linux-android, wgpu-hal, wgpu-naga-bridge, wgpu-types, whereat, winarm-cpufeatures, windows-link, windows-sys, windows-targets, windows_aarch64_gnullvm, windows_aarch64_msvc, windows_i686_gnu, windows_i686_gnullvm, windows_i686_msvc, windows_x86_64_gnu, windows_x86_64_gnullvm, windows_x86_64_msvc, wl-clipboard-rs, x11rb, x11rb-protocol
- **MIT** (71): android-properties, block2, bytes, calloop, calloop-wayland-source, cfg_aliases, combine, crunchy, dispatch, dlib, fax, glutin-winit, harfrust, lcms2, lcms2-sys, libm, libredox, libwebp-sys, lz4_flex, nom, objc-sys, objc2, objc2-app-kit, objc2-cloud-kit, objc2-contacts, objc2-core-data, objc2-core-image, objc2-core-location, objc2-encode, objc2-foundation, objc2-link-presentation, objc2-metal, objc2-quartz-core, objc2-symbols, objc2-ui-kit, objc2-uniform-type-identifiers, objc2-user-notifications, orbclient, os_pipe, quick-xml, redox_syscall, rgb, ruzstd, simd-adler32, slab, smithay-client-toolkit, smithay-clipboard, synstructure, tiff, tokio, tracing, tracing-core, tree_magic_mini, twox-hash, wayland-backend, wayland-client, wayland-csd-frame, wayland-cursor, wayland-protocols, wayland-protocols-experimental, wayland-protocols-misc, wayland-protocols-plasma, wayland-protocols-wlr, wayland-scanner, wayland-sys, winnow, x11-dl, xcursor, xkbcommon-dl, xml-rs, zmij
- **Apache-2.0 OR MIT** (28): atomic-waker, autocfg, bit-set, bit-vec, color, concurrent-queue, equivalent, fearless_simd, glifo, idna_adapter, indexmap, kurbo, linebender_resource_handle, nohash-hasher, peniko, pin-project, pin-project-internal, pin-project-lite, polling, portable-atomic, portable-atomic-util, rustc-hash, simd_cesu8, utf8_iter, uuid, vello_common, vello_cpu, zeroize
- **Unicode-3.0** (18): icu_collections, icu_locale_core, icu_normalizer, icu_normalizer_data, icu_properties, icu_properties_data, icu_provider, litemap, potential_utf, tinystr, writeable, yoke, yoke-derive, zerofrom, zerofrom-derive, zerotrie, zerovec, zerovec-derive
- **Apache-2.0** (10): codespan-reporting, gethostname, gl_generator, glutin, glutin_egl_sys, glutin_glx_sys, glutin_wgl_sys, khronos_api, unicode-general-category, winit
- **Zlib OR Apache-2.0 OR MIT** (9): bytemuck, bytemuck_derive, dispatch2, objc2-app-kit, objc2-core-foundation, objc2-core-graphics, objc2-io-surface, objc2-ui-kit, safe_arch
- **Unlicense OR MIT** (7): aho-corasick, byteorder, byteorder-lite, memchr, same-file, walkdir, winapi-util
- **MIT OR Apache-2.0 OR Zlib** (6): cursor-icon, glow, raw-window-handle, xkeysym, zune-core, zune-jpeg
- **Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT** (5): linux-raw-sys, rustix, wasi, wasip2, wit-bindgen
- **BSD-3-Clause** (4): alloc-no-stdlib, alloc-stdlib, butteraugli, subtle
- **Zlib** (3): foldhash, slotmap, zlib-rs
- **ISC** (3): libloading, rustls-webpki, untrusted
- **BSL-1.0** (2): clipboard-win, error-code
- **AGPL-3.0-only OR LicenseRef-Imazen-Commercial** (2): jxl-encoder, jxl-encoder-simd
- **Apache-2.0 WITH LLVM-exception or BSD/MIT variants** (each 1-2 crates): moxcms, pxfm (BSD-3-Clause OR Apache-2.0); num_enum, num_enum_derive (BSD-3-Clause OR MIT OR Apache-2.0); zerocopy, zerocopy-derive (BSD-2-Clause OR Apache-2.0 OR MIT); brotli-decompressor (BSD-3-Clause OR MIT); miniz_oxide (MIT OR Zlib OR Apache-2.0); adler2 (0BSD OR MIT OR Apache-2.0); cgl (MIT OR Apache-2.0); dpi (Apache-2.0 AND MIT); dunce (CC0-1.0 OR MIT-0 OR Apache-2.0); imgref (CC0-1.0 OR Apache-2.0); ring (Apache-2.0 AND ISC); rustls (Apache-2.0 OR ISC OR MIT); self_cell (Apache-2.0 OR GPL-2.0-only, used under Apache-2.0); unicode-ident ((MIT OR Apache-2.0) AND Unicode-3.0)

## 3. AI model bundles (downloaded on request, never distributed)

AstroT distributes **no** neural network. The AI commands download a bundle only when the user asks
for it (`models get <bundle>`), verify its size and its SHA-256 against the pinned manifest
([docs/models.md](docs/models.md)) and store it under the model directory of the platform. The
bundles stay the property of the projects that publish them and are governed by their own terms,
not by the licence of AstroT:

<!-- prettier-ignore -->
| Bundle | Producer | Files | Terms |
| --- | --- | --- | --- |
| `graxpert` | GraXpert, Frank Sackenheim and Steffen Hirtle (<https://github.com/Steffenhir/GraXpert>) | background 1.0.1, denoise 3.0.2, deconvolution object 1.0.1, deconvolution stellar 1.0.0 | the terms of the GraXpert project (CC BY-NC-SA 4.0 for the published networks) |
| `rar` | Riccardo Alberghi (<https://github.com/riccardoalberghi/aberration_models>) | aberration remover 2.5.0 | the terms of the aberration models project, as published |
| `cosmic-clarity` | Seti Astro Suite Pro, Franklin Marek (<https://github.com/setiastro/setiastrosuitepro>) | sharpening, denoise, star removal, super-resolution (AI4) | GPL-3.0 |

The application works without any model installed: an AI command reports the missing bundle and
names the call that installs it. Nothing is uploaded, and no download happens at start-up.

## 4. Bundled fonts

**Space Grotesk Regular** (`assets/fonts/SpaceGrotesk-Regular.ttf`): the UI typeface of AstroT,
Copyright 2020 The Space Grotesk Project Authors (<https://github.com/floriankarsten/space-grotesk>),
redistributed unmodified under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).

The `epaint_default_fonts` crate (part of egui) bundles the typefaces it ships under the combined
declaration `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`: the respective font families are
Copyright of their authors and are redistributed unmodified under the SIL Open Font License 1.1
and the Ubuntu Font License 1.0, both of which permit bundling with software.

## 5. System libraries used at runtime

On Linux the desktop application loads the system OpenGL/EGL, X11/XKB and Wayland client libraries
at runtime (they are not linked into the binary licence-wise beyond their standard system role);
on macOS it uses the system OpenGL and Cocoa frameworks. These platform libraries remain the
property of their vendors and are not redistributed inside AstroT packages.

---

## 6. Python runtime of the AI bridges

The installers carry a Python interpreter with the packages the AI bridges of `scripts/` import
(`packaging/python/setup_python.py`, pinned in `packaging/python/requirements.txt`). It runs as a
separate process, started by AstroT with a script and files to exchange: it is a program
aggregated with AstroT, not linked into it.

| Component                                               | Version                                        | Licence                                            |
| ------------------------------------------------------- | ---------------------------------------------- | -------------------------------------------------- |
| CPython (python-build-standalone, all platforms)        | 3.13.18                                        | Python and historical terms; bundled libraries     |
| numpy                                                   | 2.5.5                                          | BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0 |
| tifffile                                                | 2026.11.26                                     | BSD-3-Clause                                       |
| imagecodecs                                             | 2026.11.11                                     | BSD-3-Clause (and the codecs it wraps)             |
| astropy, astropy-iers-data                              | 8.0.3, 0.2026.11.30.0.36.9                     | BSD-3-Clause                                       |
| pyerfa                                                  | 2.0.1.5                                        | BSD-3-Clause                                       |
| sep                                                     | 1.4.1                                          | LGPL-3.0-or-later                                  |
| opencv-python-headless                                  | 5.0.0.93 (macOS), 5.1.0.95 (Windows and Linux) | Apache-2.0 (and the libraries it wraps)            |
| ONNX Runtime DirectML (Windows x86_64)                  | 1.24.4                                         | MIT                                                |
| ONNX Runtime CPU (macOS Intel)                          | 1.23.2                                         | MIT                                                |
| ONNX Runtime CPU (Linux, macOS ARM64 and Windows ARM64) | 1.32.0                                         | MIT                                                |
| DirectML.dll (inside ONNX Runtime DirectML)             | as shipped                                     | Microsoft DirectML redistributable                 |
| Visual C++ runtime DLLs (Windows, app-local)            | as supplied by the build machine               | Microsoft Visual C++ redistributable               |
| protobuf                                                | 7.36.2                                         | BSD-3-Clause                                       |
| flatbuffers                                             | 25.12.19                                       | Apache-2.0                                         |
| sympy, mpmath                                           | 1.14.0, 1.3.0                                  | BSD-3-Clause                                       |
| coloredlogs, humanfriendly                              | 15.0.1, 10.0                                   | MIT                                                |
| PyYAML                                                  | 6.0.4                                          | MIT                                                |
| packaging                                               | 26.4                                           | Apache-2.0 OR BSD-2-Clause                         |
| pip                                                     | 26.3                                           | MIT                                                |

Most packages keep their licence and notice files in their `*.dist-info` or package directories
inside the runtime. SEP's published wheel does not include the full licence texts: the files from
its verified source distribution are included in `docs/licenses/sep/`. The FlatBuffers licence
is included in `docs/licenses/flatbuffers/`. In the Windows installer these paths are under
`docs/docs/licenses/`, relative to the installation directory. CPython's licence is in
`lib/python3.13/LICENSE.txt` on Unix-like platforms, with platform-specific paths on Windows. The
full standalone archives' licence texts and platform-specific metadata are supplied in
`docs/licenses/python-build-standalone/`. The wheel notices describe additional components bundled
by their respective publishers. The licence and notices from Microsoft's DirectML 1.15.4
redistributable NuGet package are included as a reference in `docs/licenses/directml/`.

---

## 7. FFTW libraries (installers and archives)

Every package carries the FFTW libraries AstroT loads at run time for the Fourier transforms of
its Siril-compatible tools (`crates/astrot-fftw`); without them AstroT uses its own transforms.

- Windows x86_64 (installer and portable archive, next to `astrot.exe`): the binaries of the MSYS2
  UCRT64 repository, unmodified, fetched and checked by `packaging/windows/fetch_fftw.py` (pinned
  versions and SHA-256); the FFTW files are the very build Siril 1.4.4 ships.
- Windows ARM64: `libfftw3f-3.dll` and `libfftw3f_threads-3.dll` of the MSYS2 CLANGARM64 repository
  (`mingw-w64-clang-aarch64-fftw` 3.3.11-2), unmodified, fetched the same way.
- Linux (AppImage, Debian package: `usr/lib/astrot`) and macOS (`Contents/Frameworks`):
  `libfftw3f` and `libfftw3f_threads` built from the official FFTW 3.3.11 source (SHA-256 pinned) by
  `packaging/scripts/build_fftw.sh`, unmodified, configured for single precision, POSIX threads and
  the SIMD kernels of the architecture.

The licence texts are installed with the documentation (`docs/licenses` on Windows, `licenses/` in
the portable archive, `share/doc/astrot/licenses` on Linux, `Contents/Resources/docs/licenses` on
macOS).

<!-- prettier-ignore -->
| File | Package | Licence |
| ---- | ------- | ------- |
| `libfftw3f-3.dll`, `libfftw3f_omp-3.dll` | FFTW 3.3.11 (`mingw-w64-ucrt-x86_64-fftw` 3.3.11-1), Copyright (c) 2003, 2007-14 Matteo Frigo and the Massachusetts Institute of Technology | GPL-2.0-or-later |
| `libfftw3f-3.dll`, `libfftw3f_threads-3.dll` (ARM64) | FFTW 3.3.11 (`mingw-w64-clang-aarch64-fftw` 3.3.11-2), same copyright | GPL-2.0-or-later |
| `libfftw3f.so.3`, `libfftw3f_threads.so.3`, `libfftw3f.3.dylib`, `libfftw3f_threads.3.dylib` | FFTW 3.3.11 built from <https://www.fftw.org/fftw-3.3.11.tar.gz>, same copyright | GPL-2.0-or-later |
| `libgomp-1.dll` | GNU OpenMP runtime of GCC 16.1.0 (`mingw-w64-ucrt-x86_64-gcc-libs` 16.1.0-5) | GPL-3.0-or-later WITH GCC-exception-3.1 |
| `libwinpthread-1.dll` | mingw-w64 winpthreads (`mingw-w64-ucrt-x86_64-libwinpthread` 14.0.0.r598) | MIT AND BSD-3-Clause |

The corresponding sources are those of the MSYS2 packages above (<https://packages.msys2.org>,
source packages and PKGBUILDs) and of FFTW 3.3.11 (<https://www.fftw.org>,
<https://github.com/FFTW/fftw3/releases/tag/fftw-3.3.11>).

---

## 8. AppImage type 2 runtime

The Linux AppImage begins with the AppImage type 2 runtime, a separate program under the MIT
licence. Its executable statically links libfuse (LGPL-2.1), squashfuse (BSD-2-Clause), musl (MIT),
zstd (BSD-3-Clause), zlib (Zlib) and mimalloc (MIT). Copies of their licence texts are in
`docs/licenses/appimage-runtime/`. The Python runtime and Debian package do not use this
AppImage-specific launcher.

The runtime's source, build scripts and libfuse patch are at
<https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef>.
The build scripts identify libfuse 3.15.0 and squashfuse 0.5.2 and link to their source releases.
The exact upstream runtime binaries, their signatures, key and hashes are recorded in
`packaging/linux/appimage-runtime/README.md` in the source checkout.
