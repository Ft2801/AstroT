# AppImage type 2 runtime snapshot

These two executable-format files are packaging inputs, not AstroT application binaries. They are
unmodified copies of the official AppImage type 2 runtime from the upstream `continuous` release
built at commit `fedfad51acc2860b2916a1eef32ba4a500ff31ef` on 19 October 2026. The release is a
moving tag, so this repository preserves the exact bytes for repeatable builds. Source and build
scripts: <https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef>.

| File              | SHA-256                                                            |
| ----------------- | ------------------------------------------------------------------ |
| `runtime-x86_64`  | `617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46` |
| `runtime-aarch64` | `9a72a744d221576c9347ec074243acc5c3c7568896b12714e0e82e9f0bf47900` |

`package_linux.sh` checks the hash and passes the matching file to appimagetool with
`--runtime-file`. The accompanying `.sig` files and `signing-pubkey.asc` are the upstream release
signatures and public key; the key fingerprint is `570C 77AC EA40 C0F1 B758 902C BF96 CCA5 6490
F695`. The runtime and linked-library notices are in `docs/licenses/appimage-runtime/` and
`LICENSE-THIRD-PARTY.md`.
