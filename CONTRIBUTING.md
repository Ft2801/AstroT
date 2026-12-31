# Contributing to AstroT

Thank you for your interest in improving AstroT. This document explains the ground rules that
keep the project professional, legally clean and verifiable. It is short on purpose: every rule
here is enforced or documented elsewhere in the repository.

## Table of Contents

- [Ground rules](#ground-rules)
- [The verification gate](#the-verification-gate)
- [The fixtures of the tile-compressed reader](#the-fixtures-of-the-tile-compressed-reader)
- [Copyright headers](#copyright-headers)
- [Adding a command](#adding-a-command)
- [Style](#style)
- [Legal hygiene](#legal-hygiene)
- [Pull requests](#pull-requests)

## Ground rules

1. **Only 100% implementations.** No stubs, no placeholders, no fake successes. An option the
   engine does not support must be refused explicitly, never silently ignored.
2. **Every function is a command.** Any new capability is a `CommandSpec` in the engine registry,
   reachable from the GUI, the CLI and scripts alike, and given a menu entry that follows the
   layout of the interface.
3. **100% tests.** New behaviour ships with unit tests; changes never reduce the test count or
   weaken an assertion to make a failure pass. If a test is wrong, fix the test and say why.
4. **One home per function.** A tool exists once: one name, one window, one kernel. A second
   spelling of the same operation is an alias of the first, never a second implementation.

## The verification gate

Before submitting, run and pass:

```bash
cargo xtask ci        # fmt, style, layers, assets, headers, translations, clippy, tests, build
cargo xtask pretty    # prettier --check (CI-pinned prettier@3.10.3)
```

`cargo xtask ci` runs, in order: `cargo fmt` check, the text style gate, the crate layering check,
the attribution check (`xtask assets`), the licence block of every source file (`xtask headers`),
the translations of every interface string (`dev/scripts/check_l10n.py`), `clippy` with
`-D warnings`, the full test suite, and the build of the binaries. The Python steps use
`$ASTROT_PY`, else `python` on Windows and `python3` elsewhere.

`cargo xtask pretty` fails when a Markdown, YAML, HTML, CSS or JavaScript file is not formatted.
Install the CI-pinned formatter with `npm install --global --ignore-scripts prettier@3.10.3` (CI uses
Node 24), and apply it with `prettier --write`; Rust formatting is applied by `cargo fmt --all`.

CI runs the same checks through `dev/automation/ci.py`: the `checks` matrix runs on Linux, Windows
and macOS; six native `build` jobs compile the release targets and run the whole test suite on
the three the checks do not cover; and the final gate requires every job. A red local gate is a red CI.

## The fixtures of the tile-compressed reader

`crates/astrot-fits/tests/data` holds the FITS files the reader is checked against, some of them
written by Astropy (an independent implementation) and committed with the values Astropy decodes.
`dev/scripts/gen_sd2_fixture.py` regenerates the `SUBTRACTIVE_DITHER_2` reference and
`dev/scripts/gen_tilecomp_fixtures.py` regenerates the per-codec ones with their manifest; both
need Astropy and are deterministic (the seeds are pinned). `dev/scripts/check_fits_external.py`
repeats the comparison through `astrot-cli` for the cases the committed fixtures do not cover and
also checks the write direction with Astropy as the reader:

```bash
python3 dev/scripts/check_fits_external.py --cli target/debug/astrot-cli
```

## Copyright headers

Every file of the repository opens with the same licence block, followed by the attribution of the
projects whose code the file really carries, or the line "This file is an original work of AstroT." A rule
closes the block and an empty line follows it: `cargo xtask headers` checks the shape. A new file is
written with the same block as the files of its directory, and the block is identical in every
language of the repository.

A copyright notice states a fact: if a new file ports code of another project, its attribution
block names the project.

## Adding a command

1. `CommandSpec` in `crates/astrot-engine/src/commands/<area>.rs`: canonical name, aliases, usage,
   summary, parser and executor; the parameter table in `commands/params.rs` when the tool has a
   window.
2. Menu entry in `crates/astrot-ui/src/menus.rs`, and the window in the module of its family.
3. Unit tests for the fixtures, the ranges, the invalid parameters, the 1x1 frame and the NaN
   input; a test that the command refuses what it cannot do instead of pretending.
4. `cargo xtask ci`, then a look at the interface with `astrot-cli snapshot` for a window change.

## Style

- Rust 2024, `rustfmt.toml` enforced; workspace lints deny `unwrap`, `expect`, `panic`, `unsafe`,
  `todo` and `unimplemented` in production code.
- Text files (code, docs, dialogs, reports) contain **no emoji and no en/em dashes**; the style
  gate blocks them. Use plain ASCII punctuation.
- Documentation and public-facing text are written in English unless a file deliberately targets
  another language.

## Legal hygiene

- Any new bundled asset, dataset or source of another project gets a row in
  [ATTRIBUTION.md](ATTRIBUTION.md) with author, source, licence and pin; `xtask assets` fails the
  gate otherwise.
- Code of another project keeps its licence in the file header, and the header names the holder.
- New third-party crates must be permissive (MIT/Apache-2.0-class) or get an explicit licensing
  discussion first; add them to [LICENSE-THIRD-PARTY.md](LICENSE-THIRD-PARTY.md).

## Pull requests

- The CI starts on a push to `main` only, not on a pull request: run the gate on your computer.
- One topic per pull request, with the evidence: gate output, tests added, and a before/after
  screenshot for interface changes (the snapshot tool in `astrot-cli` renders dialogs headlessly).
- Say what the change does to a saved file, to a script and to the command line, not only to the
  window.
