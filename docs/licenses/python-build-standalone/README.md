# python-build-standalone licences

The runtime uses CPython 3.12.16 from python-build-standalone release `20261201`. The 20 licence
texts in `licenses/` and the six `PYTHON-*.json` metadata files were extracted from the matching
optimised **full** upstream archives below. The install-only archives used for the runtime omit
these full-archive metadata files. The licence texts are byte-identical across Linux and macOS;
the Windows copies have the same text with CRLF line endings. The files here are the unmodified
Linux copies, and the platform-specific JSON files retain the upstream bytes.

| Full archive target         | Build   | SHA-256                                                            |
| --------------------------- | ------- | ------------------------------------------------------------------ |
| `x86_64-unknown-linux-gnu`  | pgo+lto | `43ff94f45a5a4389e2ca457f39dfca384005cc212e502f854bee7e349c8eccd2` |
| `aarch64-unknown-linux-gnu` | pgo+lto | `2fef748289705ade57e1ed3fb7a6c5850703e8b172e4926a1f758b68ca78c44f` |
| `x86_64-apple-darwin`       | pgo+lto | `47d47906edff48d30974c606091711fcc5d50942546e8ba93b0766d7d8101f27` |
| `aarch64-apple-darwin`      | pgo+lto | `9ad8dd66508489722a79842cebe9b0997aaee812d4cad57775f7b8f7b9d461a6` |
| `x86_64-pc-windows-msvc`    | pgo     | `15398ece48353ca3f2486cbddc5d35c761a0cde4f9c33e425a517a31f0b483e9` |
| `aarch64-pc-windows-msvc`   | pgo     | `c646b5c6508d1a88322d48ee186b5bc285e88a64bbabacfa17da40f4433dfa0d` |

Upstream release: <https://github.com/astral-sh/python-build-standalone/releases/tag/20261201>.
Each `license_path` in the JSON is relative to this directory. The JSON also describes build
artifacts in the full archive; those build artifacts are not included here.
