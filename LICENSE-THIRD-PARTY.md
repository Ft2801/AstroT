# Third-Party Licenses and Notices

AstroT is written in Rust and uses the crates listed below, as well as sources listed in
[ATTRIBUTION.md](ATTRIBUTION.md). Release packages include additional components described in the
later sections, including components with their own redistribution terms. This inventory summarises
licence identifiers; it does not replace the licence texts supplied by their respective authors.
The licence groups below are regenerated from the pinned `Cargo.lock` with:

```bash
cargo +stable metadata --locked --format-version 1 | python3 -c \
  "import json,sys,collections; d=json.load(sys.stdin); \
   g=collections.defaultdict(list); \
   [g[p.get('license') or 'UNKNOWN'].append(p['name']) for p in d['packages']]; \
   [print(f'- **{k}** ({len(v)}): ' + ', '.join(sorted(v))) for k,v in sorted(g.items())]"
```

The command prints one entry per locked package, so names with several locked versions appear
repeatedly; the rendered inventory suffixes those names with their versions for readability.

The sources AstroT carries from TStar, Siril, Seti Astro Suite Pro, RapidRAW and VeraLux Suite are
licensed under GPL-3.0 / AGPL-3.0. They are listed in [ATTRIBUTION.md](ATTRIBUTION.md) with the
libraries the code is ported from in part, and the header of each file names the ones it carries;
they are not repeated here. Crate licence expressions below are those declared by their publishers.

---

## Table of Contents

1. [Direct dependencies](#1-direct-dependencies)
2. [License inventory](#2-license-inventory)
3. [AI model bundles (downloaded on request, never distributed)](#3-ai-model-bundles-downloaded-on-request-never-distributed)
4. [Bundled fonts and ICC profiles](#4-bundled-fonts-and-icc-profiles)
5. [System libraries used at runtime](#5-system-libraries-used-at-runtime)
6. [Python runtime of the AI bridges](#6-python-runtime-of-the-ai-bridges)
7. [FFTW library (installers and archives)](#7-fftw-library-installers-and-archives)
8. [AppImage type 2 runtime](#8-appimage-type-2-runtime)
9. [C libraries compiled into the programs](#9-c-libraries-compiled-into-the-programs)

---

## 1. Direct dependencies

Every third-party crate used to build or run the workspace and named directly by a workspace
manifest, with its locked version and its declared SPDX expression. Development-only dependencies
are omitted here and appear in the full inventory. `Used by` names the workspace crates that
declare the dependency; the complete transitive graph is in the next section.

| Crate | Locked version | License | Used by |
| --- | --- | --- | --- |
| archmage | 0.9.15 | MIT OR Apache-2.0 | astrot-io |
| archmage-macros | 0.9.15 | MIT OR Apache-2.0 | astrot-io |
| base64 | 0.22.1 | MIT OR Apache-2.0 | astrot-app, astrot-engine, astrot-ui, astrot-xisf |
| block2 | 0.6.2 | MIT | astrot-app |
| boa_engine | 0.22.0 | Unlicense OR MIT | astrot-ui |
| cc | 1.8.0 | MIT OR Apache-2.0 | astrot-lcmsff |
| chrono | 0.4.46 | MIT OR Apache-2.0 | astrot-core, astrot-engine, astrot-io, astrot-ui |
| eframe | 0.37.0 | MIT OR Apache-2.0 | astrot-app |
| egui | 0.37.0 | MIT OR Apache-2.0 | astrot-ui |
| flate2 | 1.1.10 | MIT OR Apache-2.0 | astrot-fits, astrot-io, astrot-xisf |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | astrot-app |
| gif | 0.13.3 | MIT OR Apache-2.0 | astrot-io |
| hayro | 0.8.0 | Apache-2.0 OR MIT | astrot-ui |
| hcompress | 0.4.1 | MIT | astrot-fits |
| image | 0.25.10 | MIT OR Apache-2.0 | astrot-io |
| jxl-encoder | 0.1.4 | AGPL-3.0-only OR LicenseRef-Imazen-Commercial | astrot-io |
| jxl-oxide | 0.12.6 | MIT OR Apache-2.0 | astrot-io |
| lcms2 | 6.3.0 | MIT | astrot-color |
| lcms2-sys | 4.2.0 | MIT | astrot-lcmsff |
| libc | 0.2.190 | MIT OR Apache-2.0 | astrot-cli |
| libloading | 0.8.9 | ISC | astrot-fftw |
| libm | 0.2.16 | MIT | astrot-cv, astrot-engine, astrot-ops, astrot-stretch |
| lz4_flex | 0.11.7 | MIT | astrot-xisf |
| magetypes | 0.9.15 | MIT OR Apache-2.0 | astrot-io |
| multiversion | 0.9.2 | MIT OR Apache-2.0 | astrot-cv, astrot-par, astrot-register |
| objc2 | 0.6.5 | MIT | astrot-app |
| objc2-app-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT | astrot-app |
| objc2-foundation | 0.3.2 | MIT | astrot-app |
| png | 0.17.16 | MIT OR Apache-2.0 | astrot-io, astrot-ui |
| quick-xml | 0.37.5 | MIT | astrot-xisf |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib | astrot-app |
| rawler | 0.8.0 | LGPL-2.1 | astrot-io |
| rawloader | 0.37.2 | LGPL-2.1 | astrot-io |
| rayon | 1.12.0 | MIT OR Apache-2.0 | astrot-background, astrot-calib, astrot-color, astrot-core, astrot-cv, astrot-demosaic, astrot-engine, astrot-filters, astrot-fits, astrot-io, astrot-ops, astrot-par, astrot-register, astrot-seq, astrot-stack, astrot-stats, astrot-stretch, astrot-ui |
| regex | 1.13.2 | MIT OR Apache-2.0 | astrot-engine |
| resvg | 0.49.0 | Apache-2.0 OR MIT | astrot-ui |
| rfd | 0.17.2 | MIT | astrot-app, astrot-ui |
| rustix | 1.1.5 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | astrot-core |
| ruzstd | 0.8.3 | MIT | astrot-xisf |
| safe_arch | 0.9.3 | Zlib OR Apache-2.0 OR MIT | astrot-demosaic |
| serde | 1.0.230 | MIT OR Apache-2.0 | astrot-color, astrot-core, astrot-engine, astrot-ops, astrot-stats, astrot-stretch, astrot-ui |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | astrot-app, astrot-cli, astrot-engine, astrot-net, astrot-ui, xtask |
| sys-locale | 0.3.2 | MIT OR Apache-2.0 | astrot-ui |
| sysinfo | 0.36.1 | MIT | astrot-core |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | astrot-core |
| tiff | 0.11.3 | MIT | astrot-io |
| ureq | 2.12.1 | MIT OR Apache-2.0 | astrot-net |
| webp | 0.3.1 | MIT OR Apache-2.0 | astrot-io |
| winit | 0.30.13 | Apache-2.0 | astrot-app |
| winresource | 0.1.34 | MIT | astrot-app, astrot-cli |
| zune-jpeg | 0.5.15 | MIT OR Apache-2.0 OR Zlib | astrot-io |

`jxl-encoder` is offered by its author under AGPL-3.0-only (with an alternative commercial
license); it is used here under AGPL-3.0-only, which is compatible with AstroT's GPL-3.0
distribution per section 13 of both licenses (full text:
[AGPL-3.0](docs/licenses/ported/AGPL-3.0.txt)).

## 2. License inventory

Every package in the pinned dependency graph, including the workspace crates, grouped by its
declared SPDX expression as reported by `cargo metadata --locked` (names alphabetical; 635 locked
packages total; a name that occurs at more than one locked version is suffixed with `@version`;
build-specific packages for targets other than the host may or may not be linked into a given
binary):

- **(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0** (1): epaint_default_fonts
- **(MIT OR Apache-2.0) AND Unicode-3.0** (2): unicode-ident, unicode-properties
- **0BSD OR MIT OR Apache-2.0** (1): adler2
- **AGPL-3.0-only OR LicenseRef-Imazen-Commercial** (2): jxl-encoder, jxl-encoder-simd
- **Apache-2.0** (15): ab_glyph, ab_glyph_rasterizer, accesskit_winit, calendrical_calculations, codespan-reporting, gethostname, gl_generator, glutin, glutin_egl_sys, glutin_glx_sys, glutin_wgl_sys, khronos_api, owned_ttf_parser, unicode-general-category, winit
- **Apache-2.0 AND ISC** (1): ring
- **Apache-2.0 AND MIT** (1): dpi
- **Apache-2.0 OR BSL-1.0** (1): ryu-js
- **Apache-2.0 OR GPL-2.0-only** (1): self_cell
- **Apache-2.0 OR ISC OR MIT** (1): rustls
- **Apache-2.0 OR MIT** (69): addr2line, async-channel, async-executor, async-io, async-lock, async-process, async-signal, async-task, atomic-waker, atspi, atspi-common, atspi-proxies, autocfg, bit-set, bit-vec, blocking, color, concurrent-queue, equivalent, event-listener, event-listener-strategy, fastrand, fearless_simd@0.4.1, fearless_simd@0.7.0, fearless_simd@1.2.0, futures-lite, glifo@0.3.0, glifo@0.4.0, hayro, hayro-ccitt, hayro-cmap, hayro-interpret, hayro-jbig2, hayro-jpeg2000, hayro-postscript, hayro-syntax, idna_adapter, indexmap, kurbo, linebender_resource_handle, md5, no_std_io2, nohash-hasher, ntapi, object, parking, peniko, pin-project, pin-project-internal, pin-project-lite, polling, portable-atomic, portable-atomic-util, resvg, rustc-hash@2.1.5, simd_cesu8, simplecss, svgtypes, usvg, utf16_iter, utf8_iter, utf_types, uuid, vello_common@0.2.0, vello_common@0.3.0, vello_cpu@0.2.0, vello_cpu@0.3.0, write16, zeroize
- **Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT** (5): linux-raw-sys@0.12.1, linux-raw-sys@0.4.15, rustix@0.38.44, rustix@1.1.5, wasi
- **Apache-2.0/MIT** (2): pollster, rustc-hash@1.1.0
- **BSD-2-Clause** (1): arrayref
- **BSD-2-Clause OR Apache-2.0 OR MIT** (2): zerocopy, zerocopy-derive
- **BSD-3-Clause** (8): alloc-no-stdlib, alloc-stdlib, butteraugli, subtle, tiny-skia-path@0.11.4, tiny-skia-path@0.12.0, tiny-skia@0.11.4, tiny-skia@0.12.0
- **BSD-3-Clause OR Apache-2.0** (4): moxcms, pic-scale, pxfm@0.1.30, pxfm@0.2.4
- **BSD-3-Clause OR MIT OR Apache-2.0** (2): num_enum, num_enum_derive
- **BSD-3-Clause/MIT** (1): brotli-decompressor
- **BSL-1.0** (2): clipboard-win, error-code
- **CC0-1.0 OR Apache-2.0** (1): imgref
- **CC0-1.0 OR MIT-0 OR Apache-2.0** (1): dunce
- **CDLA-Permissive-2.0** (2): webpki-roots@0.26.11, webpki-roots@1.0.12
- **GPL-3.0-only** (1): astrot-stretch
- **GPL-3.0-or-later** (26): astrot-app, astrot-background, astrot-calib, astrot-cli, astrot-color, astrot-core, astrot-cv, astrot-demosaic, astrot-engine, astrot-expr, astrot-fftw, astrot-filters, astrot-fits, astrot-gsl, astrot-io, astrot-lcmsff, astrot-net, astrot-ops, astrot-par, astrot-register, astrot-seq, astrot-stack, astrot-stats, astrot-ui, astrot-xisf, xtask
- **ISC** (3): libloading, rustls-webpki, untrusted
- **LGPL-2.1** (2): rawler, rawloader
- **MIT** (122): aligned-vec, block2@0.5.1, block2@0.6.2, calloop-wayland-source@0.3.0, calloop-wayland-source@0.4.2, calloop@0.13.0, calloop@0.14.5, cfg_aliases, color_quant, core_maths, cow-utils, crunchy, dashmap, dispatch, dlib, endi, equator, equator-macro, fax, float-cmp, glutin-winit, harfrust, hcompress, imagesize, lcms2, lcms2-sys, libflate, libflate_lz77, libm, libredox, libwebp-sys, lz4_flex, memoffset, nom, objc-sys, objc2-app-kit@0.2.2, objc2-cloud-kit, objc2-contacts, objc2-core-data, objc2-core-image, objc2-core-location, objc2-encode, objc2-foundation@0.2.2, objc2-foundation@0.3.2, objc2-link-presentation, objc2-metal, objc2-quartz-core, objc2-symbols, objc2-ui-kit@0.2.2, objc2-uniform-type-identifiers, objc2-user-notifications, objc2@0.5.3, objc2@0.6.5, orbclient, os_pipe, phf@0.13.1, phf@0.14.0, phf_generator@0.13.1, phf_generator@0.14.0, phf_macros@0.13.1, phf_macros@0.14.0, phf_shared@0.13.1, phf_shared@0.14.0, pico-args, quick-xml@0.37.5, quick-xml@0.41.0, redox_syscall@0.4.1, redox_syscall@0.5.18, redox_syscall@0.9.5, rfd, rgb, ruzstd, sctk-adwaita, simd-adler32, slab, smithay-client-toolkit@0.19.2, smithay-client-toolkit@0.20.0, smithay-clipboard, strict-num, strum, strum_macros, synstructure, sysinfo, tap, tiff, tokio, tracing, tracing-attributes, tracing-core, tree_magic_mini, twox-hash, uds_windows, wayland-backend, wayland-client, wayland-csd-frame, wayland-cursor, wayland-protocols, wayland-protocols-experimental, wayland-protocols-misc, wayland-protocols-plasma, wayland-protocols-wlr, wayland-scanner, wayland-sys, winnow@0.7.15, winnow@1.0.5, winresource, x11-dl, xcursor, xkbcommon-dl, xml-rs, xsum, zbus, zbus-lockstep, zbus-lockstep-macros, zbus_macros, zbus_names, zbus_xml, zcheapstr, zmij, zvariant, zvariant_derive, zvariant_utils
- **MIT / Apache-2.0** (1): cgl
- **MIT OR Apache-2.0** (276): accesskit, accesskit_atspi_common, accesskit_consumer, accesskit_ios, accesskit_macos, accesskit_unix, accesskit_windows, ahash, allocator-api2, android-activity, android_system_properties, arboard, archmage, archmage-macros, arrayvec, as-raw-xcb-connection, async-broadcast, async-recursion, async-trait, backtrace, base64, bitflags@2.13.2, bumpalo, cc, cfg-if, chacha20, chrono, core-foundation, core-foundation-sys, core-graphics, core-graphics-types, cpufeatures, crc32fast, crossbeam-deque, crossbeam-epoch, crossbeam-utils, dary_heap, data-url, deranged, displaydoc, document-features, dynify, dynify-macros, ecolor, eframe, egui, egui-wgpu, egui-winit, egui_glow, either, emath, enough, enumflags2, enumflags2_derive, enumn, epaint, errno, euclid, fast-float2, fdeflate, find-msvc-tools, fixedbitset, flate2, float16, font-types, form_urlencoded, futures-concurrency, futures-core, futures-io, futures-macro, futures-task, futures-util, getrandom@0.2.17, getrandom@0.4.4, gif, gimli, glob, half, hashbrown@0.14.5, hashbrown@0.15.5, hashbrown@0.16.1, hashbrown@0.17.2, heck, hermit-abi, hex, iana-time-zone, iana-time-zone-haiku, idna, image, intrusive-collections, itertools@0.14.0, itertools@0.15.0, itoa, jni, jni-macros, jni-sys-macros, jni-sys@0.3.1, jni-sys@0.4.1, jobserver, js-sys, jxl-bitstream, jxl-coding, jxl-color, jxl-frame, jxl-grid, jxl-image, jxl-jbr, jxl-modular, jxl-oxide, jxl-oxide-common, jxl-render, jxl-threadpool, jxl-vardct, lazy_static, libc, litrs, lock_api, log, magetypes, memmap2, multiversion-macros@0.8.1, multiversion-macros@0.9.2, multiversion@0.8.1, multiversion@0.9.2, naga, naga-types, ndk, ndk-context, ndk-sys, num, num-bigint@0.4.8, num-bigint@0.5.1, num-complex, num-conv, num-integer, num-iter, num-rational, num-traits, num_threads, once_cell, oneshot, ordered-stream, parking_lot, parking_lot_core, pastey, percent-encoding, petgraph, piper, pkg-config, png@0.17.16, png@0.18.1, polycool, powerfmt, proc-macro-crate, proc-macro2, profiling, quote, rand, rand_core, rayon, rayon-core, read-fonts@0.41.0, read-fonts@0.43.3, regex, regex-automata, regex-syntax, regress, renderdoc-sys, rle-decode-fast, roxmltree, rustc_version, rustls-pki-types, rustversion, safe_unaligned_simd, scopeguard, semver, serde, serde_core, serde_derive, serde_json, serde_repr, serde_spanned@0.6.9, serde_spanned@1.1.3, shlex, signal-hook-registry, simdutf8, siphasher, skrifa@0.44.0, skrifa@0.46.2, smallvec, smol_str, stable_deref_trait, static_assertions, syn@2.0.119, syn@3.0.9, sys-locale, target-features, tempfile, temporal_rs, thin-vec, thiserror-impl@1.0.69, thiserror-impl@2.0.21, thiserror@1.0.69, thiserror@2.0.21, time, time-core, time-macros, timezone_provider, toml@0.8.23, toml@1.2.3+spec-1.1.0, toml_datetime@0.6.11, toml_datetime@1.1.3+spec-1.1.0, toml_edit@0.22.27, toml_edit@0.25.22+spec-1.1.0, toml_parser, toml_write, toml_writer, ttf-parser, unicode-segmentation, unicode-width, ureq, url, wasm-bindgen, wasm-bindgen-futures, wasm-bindgen-macro, wasm-bindgen-macro-support, wasm-bindgen-shared, web-sys, web-time, webp, weezl, wgpu, wgpu-core, wgpu-core-deps-windows-linux-android, wgpu-hal, wgpu-naga-bridge, wgpu-types, whereat, windows-collections@0.2.0, windows-collections@0.3.2, windows-core@0.61.2, windows-core@0.62.2, windows-future@0.2.1, windows-future@0.3.2, windows-implement, windows-interface, windows-link@0.1.3, windows-link@0.100.0, windows-link@0.101.0, windows-link@0.2.1, windows-numerics@0.2.0, windows-numerics@0.3.1, windows-result@0.3.4, windows-result@0.4.1, windows-strings@0.4.2, windows-strings@0.5.1, windows-sys@0.101.0, windows-sys@0.52.0, windows-sys@0.59.0, windows-sys@0.61.2, windows-targets, windows-threading@0.1.0, windows-threading@0.2.1, windows@0.61.3, windows@0.62.2, windows_aarch64_gnullvm, windows_aarch64_msvc, windows_i686_gnu, windows_i686_gnullvm, windows_i686_msvc, windows_x86_64_gnu, windows_x86_64_gnullvm, windows_x86_64_msvc, wl-clipboard-rs, x11rb, x11rb-protocol
- **MIT OR Apache-2.0 OR LGPL-2.1-or-later** (1): r-efi
- **MIT OR Apache-2.0 OR Zlib** (6): cursor-icon, glow, raw-window-handle, xkeysym, zune-core, zune-jpeg
- **MIT OR Zlib OR Apache-2.0** (2): miniz_oxide@0.8.9, miniz_oxide@0.9.1
- **MIT/Apache-2.0** (18): bitflags@1.3.2, bitstream-io, downcast-rs, foreign-types, foreign-types-macros, foreign-types-shared, guillotiere, plain, quick-error, rustc-demangle, scoped-tls, send_wrapper, toml@0.5.11, type-map, version_check, winapi, winapi-i686-pc-windows-gnu, winapi-x86_64-pc-windows-gnu
- **Unicode-3.0** (23): icu_calendar, icu_calendar_data, icu_collections, icu_locale_core, icu_locale_fallback, icu_locale_fallback_data, icu_normalizer, icu_normalizer_data, icu_properties, icu_properties_data, icu_provider, ixdtf, litemap, potential_utf, tinystr, writeable, yoke, yoke-derive, zerofrom, zerofrom-derive, zerotrie, zerovec, zerovec-derive
- **Unlicense OR MIT** (13): aho-corasick, boa_ast, boa_engine, boa_gc, boa_interner, boa_macros, boa_parser, boa_string, byteorder, byteorder-lite, memchr, small_btree, tag_ptr
- **Zlib** (5): adler32, foldhash@0.1.5, foldhash@0.2.0, slotmap, zlib-rs
- **Zlib OR Apache-2.0 OR MIT** (10): bytemuck, bytemuck_derive, dispatch2, objc2-app-kit@0.3.2, objc2-core-foundation, objc2-core-graphics, objc2-io-kit, objc2-io-surface, objc2-ui-kit@0.3.2, safe_arch

## 3. AI model bundles (downloaded on request, never distributed)

AstroT distributes **no** neural network. The AI commands download a bundle only when the user asks
for it (`models get <bundle>`), verify its size and its SHA-256 against the pinned manifest
([docs/models.md](docs/models.md)) and store it under the model directory of the platform. The
bundles stay the property of the projects that publish them and are governed by their own terms,
not by the licence of AstroT:

<!-- prettier-ignore -->
| Bundle | Producer | Files | Terms |
| --- | --- | --- | --- |
| `graxpert` | GraXpert, Frank Sackenheim and Steffen Hirtle (<https://github.com/Steffenhir/GraXpert>), files from the `jromanghf/graxpert-models` Hugging Face mirror | background 1.0.1, denoise 3.0.2, deconvolution object 1.0.1, deconvolution stellar 1.0.0 | CC BY-NC-SA 4.0 for the networks, GPL-3.0 for the application |
| `rar` | Riccardo Alberghi (<https://github.com/riccardoalberghi/abberation_models>) | aberration remover 2.5.0 | CC BY-NC-SA 4.0 |

GraXpert's networks are licensed CC BY-NC-SA 4.0, which includes a non-commercial condition;
those terms are distinct from the GPL-3.0 licence of the GraXpert application. The mirror is a
third-party distribution endpoint, not a service operated by AstroT. The application works without
any model installed: an AI command that needs one reports it missing instead of producing a
substitute. The bundles are installed with `models get`. Nothing is uploaded, and no download
happens at start-up.

The Cosmic Clarity models are proprietary and are not distributed by AstroT. The unmodified Seti
Astro Suite Pro package (GPL-3.0, section 6) ships in the Python runtime; on first use its own
installer and downloader install its AI runtime and download the models on the user's computer,
under the terms of their publisher.

## 4. Bundled fonts and ICC profiles

**Space Grotesk** (`assets/fonts/SpaceGrotesk-Regular.ttf`, the UI typeface of AstroT, and
`assets/fonts/SpaceGrotesk-Variable.ttf`, the texts of the splash screen),
Copyright 2020 The Space Grotesk Project Authors (<https://github.com/floriankarsten/space-grotesk>),
redistributed unmodified under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).

The `epaint_default_fonts` crate (part of egui) bundles the typefaces it ships under the combined
declaration `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`: the respective font families are
Copyright of their authors and are redistributed unmodified under the SIL Open Font License 1.1
and the Ubuntu Font License 1.0, both of which permit bundling with software.

The seven Elle Stone V4 ICC profiles in `crates/astrot-color/data/icc/` are redistributed byte for
byte under the Creative Commons Attribution-ShareAlike 3.0 Unported License (CC BY-SA 3.0),
Copyright 2015 Elle Stone. `DisplayP3.icc`, in the same folder, comes unmodified from Seti Astro
Suite Pro (GPL-3.0). The file list, tone responses and source are in
`crates/astrot-color/data/icc/README.md` and [ATTRIBUTION.md](ATTRIBUTION.md).

## 5. System libraries used at runtime

On Linux the desktop application loads the system OpenGL/EGL, X11/XKB and Wayland client libraries
at runtime (they are not linked into the binary licence-wise beyond their standard system role);
on macOS it uses the system OpenGL and Cocoa frameworks. These platform libraries remain the
property of their vendors and are not redistributed inside AstroT packages.

---

## 6. Python runtime of the AI bridges

The installers carry a Python interpreter with the packages the AI bridges of `scripts/` import
(`packaging/python/setup_python.py`, pinned in `packaging/python/requirements.txt` and
`packaging/python/cosmic-requirements.txt`). It runs as a
separate process, started by AstroT with a script and files to exchange: it is a program
aggregated with AstroT, not linked into it.

| Component                                               | Version                                        | Licence                                            |
| ------------------------------------------------------- | ---------------------------------------------- | -------------------------------------------------- |
| CPython (python-build-standalone, all platforms)        | 3.12.16                                        | Python and historical terms; bundled libraries     |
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
| ONNX Runtime WebGPU plugin (Linux)                      | 0.6.0                                          | MIT                                                |
| DirectML.dll (inside ONNX Runtime DirectML)             | as shipped                                     | Microsoft DirectML redistributable                 |
| Visual C++ runtime DLLs (Windows, app-local)            | as supplied by the build machine               | Microsoft Visual C++ redistributable               |
| protobuf                                                | 7.36.2                                         | BSD-3-Clause                                       |
| flatbuffers                                             | 25.12.19                                       | Apache-2.0                                         |
| sympy, mpmath                                           | 1.14.0, 1.3.0                                  | BSD-3-Clause                                       |
| coloredlogs, humanfriendly                              | 15.0.1, 10.0                                   | MIT                                                |
| PyYAML                                                  | 6.0.4                                          | MIT                                                |
| packaging                                               | 26.4                                           | Apache-2.0 OR BSD-2-Clause                         |
| pip                                                     | 26.3                                           | MIT                                                |
| setiastrosuitepro (Seti Astro Suite Pro, unmodified)    | 2.2.2                                          | GPL-3.0                                            |
| PyQt6, PyQt6-sip (Linux 6.7.1, else 6.11.0)             | 6.7.1 / 6.11.0, 13.13.1                        | GPL-3.0-only, BSD-2-Clause                         |
| PyQt6-Qt6 (Qt 6 libraries; Linux 6.7.3, else 6.11.0)    | 6.7.3 / 6.11.0                                 | LGPL-3.0-only                                      |
| Pillow                                                  | 13.0.0                                         | MIT-CMU                                            |
| lz4, zstandard                                          | 4.4.5, 0.26.0                                  | BSD-3-Clause                                       |
| ExifRead                                                | 3.5.1                                          | BSD-3-Clause                                       |
| requests, urllib3, idna, charset-normalizer             | 2.34.2, 2.8.0, 3.21, 3.5.3                     | Apache-2.0, MIT, BSD-3-Clause, MIT                 |
| certifi                                                 | 2026.11.20                                     | MPL-2.0                                            |

Most packages keep their licence and notice files in their `*.dist-info` or package directories
inside the runtime. SEP's published wheel does not include the full licence texts: the files from
its verified source distribution are included in `docs/licenses/sep/`. The FlatBuffers licence
is included in `docs/licenses/flatbuffers/`. In the Windows installer these paths are under
`docs/docs/licenses/`, relative to the installation directory. CPython's licence is in
`lib/python3.12/LICENSE.txt` on Unix-like platforms, with platform-specific paths on Windows. The
full standalone archives' licence texts and platform-specific metadata are supplied in
`docs/licenses/python-build-standalone/`. The wheel notices describe additional components bundled
by their respective publishers. The licence and notices from Microsoft's DirectML 1.15.4
redistributable NuGet package are included as a reference in `docs/licenses/directml/`.

---

## 7. FFTW library (installers and archives)

Every package carries the FFTW library AstroT loads at run time for the Fourier transforms of
its Siril-compatible tools (`crates/astrot-fftw`); without it AstroT uses its own transforms.

- Windows x86_64 (installer, next to `astrot.exe`): `libfftw3f-3.dll` of the MSYS2
  UCRT64 repository, unmodified, fetched and checked by `packaging/windows/fetch_fftw.py` (pinned
  version and SHA-256); it is the very build Siril ships.
- Windows ARM64: `libfftw3f-3.dll` of the MSYS2 CLANGARM64 repository
  (`mingw-w64-clang-aarch64-fftw` 3.3.11-2), unmodified, fetched the same way.
- Linux (AppImage, Debian package: `usr/lib/astrot`) and macOS (`Contents/Frameworks`):
  `libfftw3f` built from the official FFTW 3.3.11 source (SHA-256 pinned) by
  `packaging/scripts/build_fftw.sh`, unmodified, configured for single precision and
  the SIMD kernels of the architecture.

The licence texts are installed with the documentation (`docs/licenses` on Windows, `licenses/` in
the installer, `share/doc/astrot/licenses` on Linux, `Contents/Resources/docs/licenses` on
macOS).

<!-- prettier-ignore -->
| File | Package | Licence |
| ---- | ------- | ------- |
| `libfftw3f-3.dll` | FFTW 3.3.11 (`mingw-w64-ucrt-x86_64-fftw` 3.3.11-1), Copyright (c) 2003, 2007-14 Matteo Frigo and the Massachusetts Institute of Technology | GPL-2.0-or-later |
| `libfftw3f-3.dll` (ARM64) | FFTW 3.3.11 (`mingw-w64-clang-aarch64-fftw` 3.3.11-2), same copyright | GPL-2.0-or-later |
| `libfftw3f.so.3`, `libfftw3f.3.dylib` | FFTW 3.3.11 built from <https://www.fftw.org/fftw-3.3.11.tar.gz>, same copyright | GPL-2.0-or-later |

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

---

## 9. C libraries compiled into the programs

Three C libraries are built from source and linked into `astrot` and `astrot-cli`:

| Library | Built by | Licence | Text |
| --- | --- | --- | --- |
| Little CMS 2 | `lcms2-sys` | MIT, Copyright (c) 2023 Marti Maria Saguer | `docs/licenses/lcms2` |
| Little CMS fast float plug-in | `crates/astrot-lcmsff` | GPL-3.0-or-later, Copyright (c) 1998-2023 Marti Maria Saguer | `LICENSE` |
| libwebp | `libwebp-sys` | BSD-3-Clause with a patent grant, Copyright (c) 2010 Google Inc. | `docs/licenses/libwebp` |

The packages also carry the licence texts of every Rust crate linked into the programs, in
`RUST-CRATES.txt` beside the other licences: `packaging/scripts/crate_licenses.py` collects them from
the locked sources when the package is made.
