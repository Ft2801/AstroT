# python-build-standalone licences

The runtime uses CPython 3.13.18 from python-build-standalone release `20261201`. The 20 licence
texts in `licenses/` and the six `PYTHON-*.json` metadata files were extracted from the matching
optimised **full** upstream archives below. The install-only archives used for the runtime omit
these full-archive metadata files. The licence texts are byte-identical across Linux and macOS;
the Windows copies have the same text with CRLF line endings. The files here are the unmodified
Linux copies, and the platform-specific JSON files retain the upstream bytes.

| Full archive target         | Build   | SHA-256                                                            |
| --------------------------- | ------- | ------------------------------------------------------------------ |
| `x86_64-unknown-linux-gnu`  | pgo+lto | `8c200ab9c362f1644fbe385b64dff5f77afb73626c3e549071dd7e9d4d956c75` |
| `aarch64-unknown-linux-gnu` | pgo+lto | `5985b636f75bb1901faaba2bf31642df79590bdd1054c6eaaccdaa4a64dec0b5` |
| `x86_64-apple-darwin`       | pgo+lto | `eceae0dfd3afa9850bf90d31cf4b889a1d70222b83a57ec39f12fcd21014a993` |
| `aarch64-apple-darwin`      | pgo+lto | `f0c9f1fd14eb4d934d5c7630a9003eabdcc6002ccaa82347709725ac0d7d10ed` |
| `x86_64-pc-windows-msvc`    | pgo     | `87ff3df2a1b7311f1fe831dc7f705c8102dd01377a44c9de9b30d9d3aa4f5969` |
| `aarch64-pc-windows-msvc`   | pgo     | `a45734529cc6b7ff4f178fa9cc439b2d6c10500ee4a3c43bfc99a99910ca10fd` |

Upstream release: <https://github.com/astral-sh/python-build-standalone/releases/tag/20261201>.
Each `license_path` in the JSON is relative to this directory. The JSON also describes build
artifacts in the full archive; those build artifacts are not included here.
