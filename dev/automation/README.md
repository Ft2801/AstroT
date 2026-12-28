# AstroT CI and release

This folder holds the local CI and the six native build commands. The GitHub workflows use the
same Python scripts and the same Cargo commands. Read also the limits noted below: one computer
cannot verify the other operating systems.

## Before committing

From the repository root:

```bash
python3 dev/automation/ci.py
```

On Windows:

```powershell
python dev\automation\ci.py
```

The script checks for rustup and installs it if missing, updates the Rust `stable` channel,
installs rustfmt, Clippy and the native target, and always uses `cargo +stable`. The official
rustup installer is downloaded over HTTPS and verified against the checksum published by Rust.
The installation does not modify the shell PATH automatically: the script adds the Cargo folder
to the PATH of its own execution.

The checks include unit tests of the automation tools, Prettier, translations, rustfmt, the
`xtask` checks, Clippy with `-D warnings`, all workspace tests, a development build, a
`--release` build, a CLI start and the preparation of the native Python runtime. On Linux a test
portable archive is also built, extracted and run, with `dist` binaries, a Python runtime and a
bridge. The bridge smokes use a synthetic ONNX model on CPU; they do not verify real models or a
GPU. Independent checks continue even after an error; those without their prerequisites are
marked `SKIP`. The final result is negative if even one required check fails or is skipped. Cargo
cannot run tests that do not compile: `--no-fail-fast` continues among the compiled tests, it
does not remove this limit.

Git, Python 3.10 or later (an up-to-date 3.14 is recommended), Node.js and Prettier 3.10.3 are
required. GitHub uses Node 24 and an up-to-date Python 3.14 in the ordinary jobs; the Debian 11
container keeps its system Python 3.9. Install Prettier before the check:

```bash
npm install --global --ignore-scripts prettier@3.10.3
```

Native build tools, disk space and network access are also needed. For FFTW the number of
parallel compilations follows `CARGO_BUILD_JOBS` (two by default) or the positive integer
`ASTROT_FFTW_BUILD_JOBS`, if set. The first run can take a long time: it downloads the Rust
dependencies, the verified data, a Python runtime and its packages. The default data folder is
`~/.cache/astrot-automation/data`, separate from the source. It can be changed with
`ASTROT_AUTOMATION_DATA_DIR`. The scripts set `ASTROT_DATA_DIR` for the catalogue tests and do
not start those tests if the data verification fails.

The log reports the system, architecture, commit SHA if available, any local changes, the
`Cargo.lock` checksum and the main Cargo settings. The local verification runs on the actual
content of the directory, including changes not yet committed. Cargo variables, installed tools
and local SDKs can make the environment different from GitHub.

## The six release scripts

Each command requires the indicated system and architecture. It does not simulate builds of
other systems and refuses a different architecture even if the machine could use emulation; on
Windows a Python interpreter of the native architecture is also required, and on macOS starting
Python through Rosetta is not supported. The Rust compiler must have the host matching the
native target; a rustup installed for an emulated architecture must be reinstalled for the
actual one. The GitHub releases use the same `build_release.py` with the corresponding target.

| System and processor | Command                                            |
| -------------------- | -------------------------------------------------- |
| Windows x86_64       | `dev\automation\build-windows-x86_64.bat`          |
| Windows ARM64        | `dev\automation\build-windows-arm64.bat`           |
| Linux x86_64         | `bash dev/automation/build-linux-x86_64.sh`        |
| Linux ARM64          | `bash dev/automation/build-linux-aarch64.sh`       |
| macOS Intel          | `bash dev/automation/build-macos-intel.sh`         |
| macOS Apple Silicon  | `bash dev/automation/build-macos-apple-silicon.sh` |

Each script updates Rust stable and the native target, verifies the data of `data.lock`, runs
the tests, builds the binaries with the `dist` profile, checks their compatibility, prepares and
verifies the Python runtime and FFTW and builds the expected packages. After the FFTW
preparation the tests of the related crate are also run with the bundled library, including the
one normally ignored. The independent tests, builds and preparations are attempted even in the
presence of other errors. Packages depending on a failed prerequisite are marked skipped and
the final result is negative. Files of the same target and version produced by a previous run
are deleted before starting, so an old package is not mistaken for a new one.

The packages are in `dist/`, with a checksum per target. Windows produces the installer
and a portable zip; macOS the DMG and a portable zip; Linux an AppImage and a Debian package. On local computers the scripts do not silently
install the application: the test of the Windows installer and of the Debian installation runs
only on the temporary GitHub runners. The DMG is mounted, verified and run locally too; the
AppImage is started with `--version`, then extracted to verify the runtime and the bridge.

These smokes also compare the files of `docs/licenses` in the extracted or installed package
with those of the source. For the Windows installer and the Debian package the comparison
happens during the installation test on GitHub; it does not replace the verification of the
other licenses distributed with the dependencies.

### Platform prerequisites

- **Windows:** Visual Studio Build Tools with C++ and the Windows SDK; for ARM64 also the MSVC
  ARM64 tools and Clang. The .NET SDK is required (the build script installs the WiX Toolset 5
  itself), native Python and Pillow 13.0.0. GitHub uses Python 3.14. The tool checks the direct
  imports of the binaries and refuses environment variables that override the CRT flags in
  `.cargo/config.toml`. In this version no Authenticode signature is applied to the installers.
- **macOS:** target macOS 14 or later, on Intel and Apple Silicon. Xcode Command Line Tools,
  native Python, Pillow 13.0.0 and `create-dmg` (`brew install create-dmg`) are required. GitHub
  uses Python 3.14. The checks verify the architecture and the actual minimum version of the
  Mach-O files of the application, the Python runtime and the FFTW libraries; testing them on
  macOS 14 is still necessary. Without `CODESIGN_IDENTITY` the signature is ad hoc; without
  `NOTARIZE_PROFILE` the DMG is not notarized and Gatekeeper may show its block. Configure the
  Apple credentials separately for a public distribution.
- **Linux:** a C/C++ compiler, `pkg-config`, the Wayland and XKB development libraries, Python,
  Pillow, `dpkg-deb`, `file`, `binutils`, `patchelf`, `curl` and `appimagetool` for the native
  architecture. On Debian/Ubuntu: `sudo apt-get install build-essential pkg-config
libxkbcommon-dev libwayland-dev python3 python3-pip file dpkg-dev binutils patchelf curl`.
  `patchelf` removes the build paths from the FFTW libraries and sets the relative `$ORIGIN`
  path. Both the AppImage and Debian tools are required. The type 2 runtime embedded in the
  AppImage is a copy verified with SHA-256 kept in the repository. GitHub builds the releases in
  the Debian 11 container, with glibc 2.31, and uses a verified bootstrap Python for the
  packaging tools; on a newer distribution the glibc check can fail even if the program works on
  that computer. To reproduce the GitHub compatibility use Debian 11 or a Linux container of the
  same architecture.

On Windows and macOS the Python tools can be installed with the same versions and the same
hashes as the release:

```bash
python -m pip --isolated install --disable-pip-version-check --no-cache-dir --force-reinstall --no-deps --only-binary=:all: --require-hashes -r packaging/python/tools-requirements.txt
```

## Dependencies and data

The Cargo dependencies remain those of `Cargo.lock`: the commands use `--locked` and do not run
`cargo update`. Updating the compiler does not update the dependencies. The bridge runtime uses
CPython 3.12.16 from python-build-standalone, with an archive and SHA-256 pinned for each of the
six targets. The direct and transitive Python dependencies are pinned with hashes in
`packaging/python/requirements.txt`; the two packages compiled locally for Windows ARM64 use
sources and build tools pinned separately. The Cosmic Clarity package and the libraries it imports
are pinned with hashes in `packaging/python/cosmic-requirements.txt` and installed with `--no-deps`. The AI models remain external, as before.

On Linux ARM64 the bundled Python sets `OPENBLAS_CORETYPE=ARMV8` as a precaution if the variable
has not already been chosen by the user: an emulated test found wrong results in the ARMv9 SME
path of OpenBLAS. The choice can reduce performance; an explicit setting is respected, but it
could re-enable the not-yet-verified path. Numeric tests on native SVE/SME hardware are needed
before removing this precaution.

The four `.in` files and their `.txt` are maintained with `uv` 0.13.13. To regenerate the same
locks from the root, set the exclusion date used and run:

```bash
export UV_EXCLUDE_NEWER=2026-12-02T23:00:00Z
for name in requirements build-requirements tools-requirements; do
  uv pip compile --universal --python-version 3.12 --generate-hashes \
    -o "packaging/python/${name}.txt" "packaging/python/${name}.in"
done
# Cosmic Clarity: exact list without dependency resolution, with its own date.
UV_EXCLUDE_NEWER=2026-12-08T23:00:00Z uv pip compile --universal --python-version 3.12 --generate-hashes \
  --no-deps -o packaging/python/cosmic-requirements.txt packaging/python/cosmic-requirements.in
# Restore the original attributions in the lock: uv does not copy the headers of the .in files.
python3 - <<'PY'
from pathlib import Path
source = Path('packaging/python/requirements.in').read_text(encoding='utf-8')
header, separator, _ = source.partition('# The AI runtime ships')
if not separator or 'Copyright (C) 2026 Fabio Tempera (Ft2801)' not in header:
    raise SystemExit('Original header not found: not rewriting the lock')
lock = Path('packaging/python/requirements.txt')
lock.write_text(header + lock.read_text(encoding='utf-8'), encoding='utf-8')
PY
```

For an intentional update choose a new date and re-check the wheels and the tests on the
platforms. There is no automatic dependency update: every bump is a commit reviewed by a person,
with the locks regenerated and the suite rerun.

The catalogues are downloaded and compared with the checksums already in `data.lock`; the
lockfile is not modified. The `pgc_bright` catalogue is
converted to CRLF only if that representation matches the checksum already registered. Data that
is unavailable or does not match fails the gate, it is not ignored. Idle HTTP connections and
Git fetches have a default timeout of 180 seconds; for slow networks
`ASTROT_DATA_TIMEOUT_SECONDS` can be set between 1 and 3600. The HTTP limit concerns the
operations on the socket, not the total duration of an active download.

## Network failures

A server that is busy or a connection that drops does not fail a run. The downloads of the scripts
and the installers of the workflows go through `scripts/netretry.py`, which tries up to five times
over about four minutes (ten minutes in all for one process); a missing file or a refused request
fails at once. Cargo, rustup, pip and curl use their own repeated attempts, set in the workflows
and in the scripts. A job that hangs is stopped after three hours.

## The caches of the workflows

Each job keeps the Cargo registry, the verified data and the compiled dependencies. The key holds the
version of the compiler, the lock files and the Cargo configuration, so a new stable Rust starts a new
cache instead of building everything again at every push. Before a cache is saved,
`cargo xtask tidy --cache` removes the crates of the repository, which a new checkout always builds
again, and the dependencies no longer used: GitHub keeps 10 GB of caches in all and deletes the oldest
ones beyond that.

## Single version

The project version lives in one place, `[workspace.package]` of the root `Cargo.toml`: the
crates inherit it, the binaries embed it with `env!("CARGO_PKG_VERSION")`, `make_assets.py`
prints it in the installers and the automation reads it with `workspace_version()`. To move it to
a new version, with all the documents that cite it (example commands and package names):

```bash
python3 dev/scripts/set_version.py 1.1.0            # writes the version everywhere
python3 dev/scripts/set_version.py 1.1.0 --dry-run  # shows the changes only
python3 dev/scripts/set_version.py --check          # fails if a document is left behind
```

The versions that are not the suite's (the AI network models in `docs/models.md` and
`ATTRIBUTION.md`, the test fixtures, the library versions) are not touched.

## The single CI summary

Each job writes `ci-report/<job>.txt` with the result of each of its checks and the error lines
of the failed ones (`Report.write_errors` in `common.py`). The CI final gate and the release one
call `dev/automation/summary.py`, which joins those files into **one document**: a section for
each stage of the pipeline and, inside, a subsection for each operating system, with the real
detail of each failed check, not a generic table. The single file is `AstroT-CI-summary.txt` (or
`AstroT-release-summary.txt`): it contains the summary and, at the end, the full output of each
job. It ends up in one artifact of the run (the intermediate `ci-report-checks-*` and
`ci-report-build-*` artifacts are removed; the `ci-report-release-*` ones feed the release
summary), as well as in the step summary on GitHub.

## GitHub: from main to release

1. Every push to `main` starts the CI (`on: push`, branch `main`). Pull requests and other
   branches do not start it, and it has no manual trigger.
2. The CI verifies Linux, Windows and macOS, builds six native targets and runs the whole test
   suite on each of them. The independent jobs and variants are not cancelled at the first error;
   the final gate requires the success of all.
3. The release is a reusable workflow called by the CI at the start of the run, on `main` only:
   its build jobs package the six targets while the checks run, and run no tests of their own.
   All the release checkouts use exactly the SHA the CI verifies.
4. The six builds and their checks continue independently. Only after the CI final gate and the
   gate of all the platforms does the `publish` job of the CI download and verify the 12 packages
   and the checksums. A stable GitHub
   release `vX.Y.Z` is published with the 12 packages and `SHA256SUMS.txt`. Its text is the
   `## vX.Y.Z` section of `CHANGELOG.md` and nothing else; without that section, or with an empty
   one, the publication stops before touching the release.
5. If the same version already exists, the old release is
   deleted, a new draft is created, the tag is moved to the verified commit, the assets are
   uploaded and the release is published only after they are verified. A release of the same
   version left on a rewritten history (an amended release commit) is replaced as well, so it never
   has to be removed by hand. The uploads use the draft ID and its verified GitHub endpoint,
   without depending on the search by tag. The operation is not atomic: during the replacement
   the release is unavailable. The download of the packages is tried up to three times and the
   whole publication up to three times, a minute apart, because the services of GitHub fail now
   and then at this step; after the last failure the draft can remain incomplete: check the log and
   rerun the workflow. An unrecognizable draft or more drafts for the same version block the
   publication and require a
   manual check. The packages and the summaries of a run are kept for 30 days, the reports of the
   single jobs for 14.

The publications are serialized. GitHub allows up to 100 queued jobs and does not guarantee the
order of the executions; if a newer version has already been published, an older build cannot
overwrite it. A force-push that removes the verified commit from `main` also blocks the
publication. In those cases the related publication job fails explicitly instead of publishing
an outdated version.

The replacement requires **non-immutable** releases and the GitHub `contents: write` permission
in the publication job only. A release already made immutable by GitHub cannot be replaced nor
its tag reused, even if it is deleted. Check the repository settings and any rulesets on the
tags. The default branch must be `main`, with both workflows present, and Actions and the
necessary runners must be enabled. The runners for private repositories consume minutes and can
generate costs.

The current updater compares version numbers: replacing a `1.0.0` with another `1.0.0` is **not**
detected as an update. It uses the GitHub API without credentials, so it can read public releases
but not private ones. This behavior is not changed by the scripts. For public distribution,
increasing versions and immutable releases are recommended.

Each CI and release job writes the errors of its checks to a text file (the result of each check,
then the error lines of each failed step, without colors). The final gate joins them into one
artifact with `dev/automation/summary.py`: `AstroT-CI-summary.txt` for the CI and
`AstroT-release-summary.txt` for the release, a section for each stage and a subsection for each
operating system, with the full detail of the jobs at the end. Locally `ci.py` and
`build_release.py` write the same per-job reports in `target/ci-report/`.

Rust always follows the latest stable, both on GitHub and locally: `ci.py` and `build_release.py`
run `rustup update stable`, and `cargo xtask` does it on its own once a day
(`ASTROT_NO_RUST_UPDATE=1` skips it). A local toolchain older than the runners' does not see the
new Clippy lints. No manifest declares a minimum version of Rust. Prettier must also be
installed at the pinned version (`npm install --global prettier@3.10.3`), otherwise its local
check does not start.

The versions of the runners, the SDKs and Rust stable can change between a local execution and
one on GitHub. Only GitHub can really verify the six remote environments: a green local CI does
not by itself guarantee a green GitHub release.
