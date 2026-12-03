# -----------------------------------------------------------------------------
# This file is part of AstroT, a Professional Astrophotography Processing Suite.
# Copyright (C) 2026 Fabio Tempera (Ft2801)
#
# AstroT is free software: you can redistribute it and/or modify it under the
# terms of the GNU General Public License as published by the Free Software
# Foundation, either version 3 of the License, or (at your option) any later
# version.
#
# AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
# WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
# A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License along with
# AstroT.  If not, see <https://www.gnu.org/licenses/>.
#
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------
"""Shared, fail-closed orchestration for native CI and release builds."""

from __future__ import annotations

import ctypes
import errno
import hashlib
import os
import platform
import re
import shlex
import shutil
import stat
import subprocess
import sys
import sysconfig
import tarfile
import tempfile
import traceback
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
TARGETS = {
    ("linux", "x86_64"): "x86_64-unknown-linux-gnu",
    ("linux", "aarch64"): "aarch64-unknown-linux-gnu",
    ("macos", "x86_64"): "x86_64-apple-darwin",
    ("macos", "aarch64"): "aarch64-apple-darwin",
    ("windows", "x86_64"): "x86_64-pc-windows-msvc",
    ("windows", "aarch64"): "aarch64-pc-windows-msvc",
}


def machine() -> tuple[str, str]:
    system = {"Linux": "linux", "Darwin": "macos", "Windows": "windows"}.get(platform.system(), platform.system().lower())
    arch = platform.machine().lower()
    # An emulated x64 Python on Windows ARM64 has a separate native-architecture variable.
    if system == "windows":
        arch = os.environ.get("PROCESSOR_ARCHITEW6432", os.environ.get("PROCESSOR_ARCHITECTURE", arch)).lower()
    arch = {"amd64": "x86_64", "x64": "x86_64", "arm64": "aarch64"}.get(arch, arch)
    return system, arch


def native_target() -> str:
    key = machine()
    if key not in TARGETS:
        raise ValueError(f"unsupported native host: {key}")
    return TARGETS[key]


def workspace_version(root: Path = ROOT) -> str:
    text = (root / "Cargo.toml").read_text(encoding="utf-8")
    table = re.search(r"(?ms)^\[workspace\.package\]\s*$(.*?)(?=^\[|\Z)", text)
    match = re.search(r'^\s*version\s*=\s*"([^"\n]+)"\s*$', table.group(1), re.MULTILINE) if table else None
    version = match.group(1) if match else ""
    # Installers require a stable numeric version; reject prereleases and invalid SemVer.
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", version):
        raise ValueError("[workspace.package] must contain a stable numeric X.Y.Z version")
    if any(int(part) > 65535 for part in version.split(".")):
        raise ValueError("Windows installer version components must not exceed 65535")
    return version


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def source_licenses() -> list[Path]:
    """Return the notices maintained in the source checkout."""
    files = sorted(path for path in (ROOT / "docs/licenses").rglob("*") if path.is_file())
    if not files:
        raise ValueError("the source checkout has no third-party licence files")
    return files


def verify_packaged_licenses(folder: Path) -> None:
    """Require each source notice, byte for byte, in an extracted package."""
    source = ROOT / "docs/licenses"
    for path in source_licenses():
        relative = path.relative_to(source)
        bundled = folder / relative
        if not bundled.is_file() or sha256(bundled) != sha256(path):
            raise ValueError(f"missing or altered packaged licence: {relative}")
    print(f"Verified packaged third-party licences: {folder}", flush=True)


def verify_portable_archive(archive: Path, target: str, tag: str, require_fftw: bool = True) -> None:
    """Check important package members without executing or extracting the archive."""
    windows = target.endswith("-pc-windows-msvc")
    if windows:
        with zipfile.ZipFile(archive) as packaged:
            names = set(packaged.namelist())
            # The names as stored: reading on Windows already turns a backslash into "/".
            if any("\\" in info.orig_filename for info in packaged.infolist()):
                raise ValueError("portable ZIP contains non-standard backslash paths")
        prefix = ""
        exe, python = "astrot.exe", "python.exe"
        fftw = ["libfftw3f-3.dll", "libfftw3f_threads-3.dll"] if target.startswith("aarch64-") else ["libfftw3f-3.dll", "libfftw3f_omp-3.dll", "libgomp-1.dll", "libwinpthread-1.dll"]
    else:
        with tarfile.open(archive, "r:gz") as packaged:
            names = set(packaged.getnames())
        prefix = f"AstroT-{tag}-{target}/"
        exe, python = "astrot", "bin/python3"
        fftw = ["libfftw3f.3.dylib", "libfftw3f_threads.3.dylib"] if target.endswith("-apple-darwin") else ["libfftw3f.so.3", "libfftw3f_threads.so.3"]
    cli = "astrot-cli.exe" if windows else "astrot-cli"
    required = [f"{prefix}bin/{exe}", f"{prefix}bin/{cli}", f"{prefix}share/astrot/python/{python}"]
    required += [f"{prefix}share/astrot/scripts/{name}.py" for name in ("astrot_onnx", "cosmic_bridge", "graxpert_bridge", "rar_worker", "starnet_converter")]
    # Every notice maintained in the source checkout must be present in a portable package.
    required += [prefix + path.relative_to(ROOT).as_posix() for path in source_licenses()]
    if require_fftw:
        required += [f"{prefix}bin/{name}" for name in fftw] + [f"{prefix}licenses/fftw/COPYING"]
    missing = [name for name in required if name not in names]
    if target == "aarch64-unknown-linux-gnu":
        site = re.escape(prefix + "share/astrot/python/lib/") + r"python3\.\d+/site-packages/sitecustomize\.py"
        if not any(re.fullmatch(site, name) for name in names):
            missing.append("Linux ARM64 OpenBLAS safeguard sitecustomize.py")
    scripts = f"{prefix}share/astrot/scripts/"
    database = f"{prefix}share/astrot/data/spcc-database/"
    if not any(name.startswith(scripts) and name.endswith(".tss") for name in names):
        missing.append(scripts + "*.tss")
    if not any(name.startswith(database) and name.endswith(".json") for name in names):
        missing.append(database + "*.json")
    if missing:
        raise ValueError("portable archive is missing required content: " + ", ".join(missing))
    print(f"Verified portable archive contents: {archive.name}", flush=True)


def extract_legacy_tar_member(packaged: tarfile.TarFile, member: tarfile.TarInfo, root: Path) -> None:
    """Extract a validated member without restoring ownership or special modes."""
    path = root.joinpath(*PurePosixPath(member.name).parts)
    path.parent.mkdir(parents=True, exist_ok=True)
    if member.isdir():
        if path.is_symlink():
            raise ValueError(f"directory is an existing symlink: {member.name}")
        path.mkdir(exist_ok=True)
        path.chmod(0o755)
    elif member.isfile():
        source = packaged.extractfile(member)
        if source is None:
            raise ValueError(f"cannot read archive member: {member.name}")
        with source, path.open("xb") as output:
            shutil.copyfileobj(source, output)
        path.chmod(0o755 if member.mode & 0o111 else 0o644)
    elif member.issym():
        path.symlink_to(member.linkname)
    elif member.islnk():
        target = (root / member.linkname).resolve()
        if not target.is_file():
            raise ValueError(f"hard link target not yet extracted: {member.name}")
        os.link(target, path)
    else:
        raise ValueError(f"unsupported archive member: {member.name}")


def extract_portable_archive(archive: Path, destination: Path) -> None:
    """Extract a build artifact to a fresh directory without escaping it."""
    root = destination.resolve()
    root.mkdir(parents=True, exist_ok=True)
    if any(root.iterdir()):
        raise ValueError("portable extraction directory must be empty")
    seen: set[str] = set()
    total = 0

    def member_path(name: str, size: int) -> Path:
        nonlocal total
        path = PurePosixPath(name)
        if not path.parts or path.is_absolute() or ".." in path.parts or "\\" in name or ":" in name:
            raise ValueError(f"unsafe archive path: {name}")
        normalized = path.as_posix().rstrip("/")
        key = normalized.casefold() if sys.platform in {"win32", "darwin"} else normalized
        if key in seen or len(seen) >= 100_000:
            raise ValueError(f"duplicate or too many archive members: {name}")
        seen.add(key)
        if size < 0 or size > 4 * 1024**3:
            raise ValueError(f"invalid archive member size: {name}")
        total += size
        if total > 8 * 1024**3:
            raise ValueError("portable archive is too large")
        result = (root / normalized).resolve()
        if not result.is_relative_to(root):
            raise ValueError(f"archive path escapes extraction directory: {name}")
        return result

    if archive.suffix.lower() == ".zip":
        with zipfile.ZipFile(archive) as packaged:
            for member in packaged.infolist():
                path = member_path(member.filename, member.file_size)
                if stat.S_ISLNK(member.external_attr >> 16):
                    raise ValueError(f"unsupported zip symlink: {member.filename}")
                if member.is_dir():
                    path.mkdir(parents=True, exist_ok=True)
                else:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with packaged.open(member) as source, path.open("xb") as output:
                        shutil.copyfileobj(source, output)
    else:
        with tarfile.open(archive, "r:gz") as packaged:
            packaged.errorlevel = 2
            for member in packaged:
                path = member_path(member.name, member.size)
                if not (member.isfile() or member.isdir() or member.issym() or member.islnk()):
                    raise ValueError(f"unsupported archive member: {member.name}")
                if member.issym() or member.islnk():
                    link = PurePosixPath(member.linkname)
                    if link.is_absolute() or "\\" in member.linkname or ":" in member.linkname:
                        raise ValueError(f"unsafe archive link: {member.name}")
                    target = (path.parent / member.linkname).resolve() if member.issym() else (root / member.linkname).resolve()
                    if not target.is_relative_to(root):
                        raise ValueError(f"archive link escapes extraction directory: {member.name}")
                if hasattr(tarfile, "data_filter"):
                    packaged.extract(member, root, filter="data")
                else:
                    extract_legacy_tar_member(packaged, member, root)


def smoke_bundled_runtime(python: Path, bridges: Path) -> None:
    """Exercise bundled libraries and bridge scripts without any AI downloads."""
    if not python.is_file() or not bridges.is_dir():
        raise ValueError(f"bundled runtime or bridges missing: {python}, {bridges}")
    if machine() == ("linux", "aarch64"):
        sites = list((python.parent.parent / "lib").glob("python3.*/site-packages/sitecustomize.py"))
        expected = ROOT / "packaging/python/linux_arm64_sitecustomize.py"
        if len(sites) != 1 or sites[0].is_symlink() or not sites[0].is_file() or sites[0].read_bytes() != expected.read_bytes():
            raise ValueError("missing or altered packaged Linux ARM64 OpenBLAS safeguard")
    env = os.environ.copy()
    env.setdefault("ORT_DISABLE_TELEMETRY", "1")
    env.pop("ASTROT_DATA_DIR", None)
    subprocess.run([str(python), "-I", "-B", str(ROOT / "packaging/python/smoke_bridges.py"), "--scripts", str(bridges)], cwd=ROOT, env=env, check=True)


def smoke_portable_archive(archive: Path, target: str, tag: str) -> None:
    """Extract and run the actual portable CLI, Python, and bridge scripts."""
    with tempfile.TemporaryDirectory(prefix="astrot-portable-smoke-") as tmp:
        dest = Path(tmp)
        extract_portable_archive(archive, dest)
        windows = target.endswith("-pc-windows-msvc")
        package = dest if windows else dest / f"AstroT-{tag}-{target}"
        verify_packaged_licenses(package / "docs/licenses")
        cli = package / "bin" / ("astrot-cli.exe" if windows else "astrot-cli")
        python_dir = package / "share/astrot/python"
        python = python_dir / "python.exe" if windows else python_dir / "bin/python3"
        bridges = package / "share/astrot/scripts"
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        subprocess.run([str(cli), "--version"], cwd=package, env=env, check=True)
        smoke_bundled_runtime(python, bridges)
    print(f"Portable archive executable smoke passed: {archive.name}", flush=True)


def data_directory() -> Path:
    override = os.environ.get("ASTROT_AUTOMATION_DATA_DIR")
    return Path(override).expanduser().resolve() if override else Path.home() / ".cache" / "astrot-automation" / "data"


class Report:
    """Each requested step has an explicit result; a failure or skip fails the final gate."""

    def __init__(self, title: str):
        self.title = title
        self.results: dict[str, tuple[str, str]] = {}
        # The output of each failed step, for the error file of `finish`.
        self.logs: dict[str, list[str]] = {}

    def record(self, name: str, status: str, detail: str = "") -> bool:
        if name in self.results or status not in {"PASS", "FAIL", "SKIP"}:
            raise ValueError(f"invalid or duplicate result: {name} {status}")
        self.results[name] = (status, detail)
        print(f"[{status}] {name}{': ' + detail if detail else ''}", flush=True)
        return status == "PASS"

    def ok(self, name: str) -> bool:
        return self.results.get(name, ("MISSING", ""))[0] == "PASS"

    def call(self, name: str, fn, requires: tuple[str, ...] = ()) -> bool:
        blocked = [item for item in requires if not self.ok(item)]
        if blocked:
            return self.record(name, "SKIP", "prerequisite(s): " + ", ".join(blocked))
        print(f"\n==> {name}", flush=True)
        try:
            value = fn()
            if value is False:
                return self.record(name, "FAIL", "returned false")
            return self.record(name, "PASS")
        except Exception as exc:
            # Keep independent work running even for an unexpected step exception. Do not catch
            # BaseException: an interrupt or termination should still stop the run promptly.
            if not isinstance(exc, (OSError, ValueError, RuntimeError, subprocess.SubprocessError)):
                traceback.print_exc()
            return self.record(name, "FAIL", f"{type(exc).__name__}: {exc}")

    def run(self, name: str, command: list[str], requires: tuple[str, ...] = (), env: dict[str, str] | None = None) -> bool:
        lines: list[str] = []

        def execute() -> None:
            argv = [str(x) for x in command]
            print("$ " + shlex.join(argv), flush=True)
            # The output goes on to the console as it comes and is kept for the error file.
            with subprocess.Popen(argv, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as child:
                assert child.stdout is not None
                for raw in child.stdout:
                    text = raw.decode("utf-8", errors="replace")
                    sys.stdout.write(text)
                    sys.stdout.flush()
                    lines.append(text.rstrip("\r\n"))
            if child.returncode:
                raise subprocess.CalledProcessError(child.returncode, argv)

        ok = self.call(name, execute, requires)
        if not ok and lines:
            self.logs[name] = lines
        return ok

    def finish(self) -> int:
        if not self.results:
            self.record("No checks executed", "FAIL")
        lines = [f"\n## {self.title}", "", "| Check | Result | Detail |", "| --- | --- | --- |"]
        for name, (status, detail) in self.results.items():
            lines.append(f"| {name.replace('|', '/')} | {status} | {detail.replace('|', '/')} |")
        text = "\n".join(lines) + "\n"
        print(text, flush=True)
        summary = os.environ.get("GITHUB_STEP_SUMMARY")
        if summary:
            try:
                with open(summary, "a", encoding="utf-8") as output:
                    output.write(text)
            except OSError as exc:
                print(f"warning: could not write GitHub summary: {exc}", file=sys.stderr)
        self.write_errors()
        return 0 if all(status == "PASS" for status, _ in self.results.values()) else 1

    def write_errors(self) -> None:
        """The errors of the run in one text file, in `ASTROT_CI_REPORT_DIR` (set by the CI and
        the release scripts): every check with its result, then the error lines of each failed
        step (or the end of its output when no line looks like an error)."""
        folder = os.environ.get("ASTROT_CI_REPORT_DIR")
        if not folder:
            return
        job = os.environ.get("ASTROT_CI_REPORT_NAME") or re.sub(r"[^A-Za-z0-9._-]+", "-", self.title).strip("-")
        out = [f"=== {job} ===", f"host: {platform.platform()} / {machine()}"]
        out += [f"[{status}] {name}{': ' + detail if detail else ''}" for name, (status, detail) in self.results.items()]
        for name, lines in self.logs.items():
            out += ["", f"--- {name}: errors ---"]
            out += error_excerpt(lines)
        try:
            path = Path(folder) / f"{job}.txt"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("\n".join(out) + "\n", encoding="utf-8")
            print(f"error report: {path}", flush=True)
        except OSError as exc:
            print(f"warning: could not write the error report: {exc}", file=sys.stderr)


ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
# The first line of a compiler, linter, formatter, test or Python error.
ERROR_START = re.compile(
    r"^(error(\[E\d+\])?:|warning: unused|\[warn\] |thread '.*' panicked|---- .* stdout ----|Traceback \(most recent call last\)"
    r"|FAILED|failures:|Diff in |error |fatal:|ERROR:|AssertionError|E\s{3})"
)


def error_excerpt(lines: list[str], limit: int = 4000) -> list[str]:
    """The error blocks of a step's output: each error line with the lines that follow it up to
    the next blank line (the location and the help of rustc), at most `limit` lines; the last 80
    lines when nothing looks like an error."""
    clean = [ANSI.sub("", line) for line in lines]
    out: list[str] = []
    i = 0
    while i < len(clean) and len(out) < limit:
        if ERROR_START.search(clean[i].lstrip()):
            j = i
            while j < len(clean) and (j == i or clean[j].strip()) and j - i < 60:
                out.append(clean[j])
                j += 1
            out.append("")
            i = j
        else:
            i += 1
    return out[:limit] if out else clean[-80:]


def host_details() -> None:
    print(f"Host: {platform.platform()} / native {machine()} / Python {sys.version.split()[0]}", flush=True)
    try:
        commit = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, capture_output=True, check=True).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        commit = os.environ.get("GITHUB_SHA", "not available (no Git checkout)")
    try:
        lock_hash = sha256(ROOT / "Cargo.lock")
    except OSError as exc:
        lock_hash = f"unavailable ({exc})"
    print(f"Commit: {commit}; Cargo.lock SHA-256: {lock_hash}", flush=True)
    try:
        dirty = subprocess.run(["git", "status", "--porcelain", "--untracked-files=normal"], cwd=ROOT, text=True, capture_output=True, check=True).stdout
        print("Working tree: " + ("modified (the pre-commit run checks these local changes)" if dirty else "clean"), flush=True)
    except (OSError, subprocess.SubprocessError):
        print("Working tree: not available (no Git checkout)", flush=True)
    for name in ("CARGO_BUILD_JOBS", "CARGO_INCREMENTAL", "CARGO_PROFILE_DEV_DEBUG", "CARGO_PROFILE_TEST_DEBUG", "LCMS2_STATIC", "RUSTFLAGS"):
        if name in os.environ:
            print(f"{name}={os.environ[name]}", flush=True)


def ci_defaults() -> None:
    for name, value in {"CARGO_BUILD_JOBS": "2", "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_TEST_DEBUG": "0", "LCMS2_STATIC": "1"}.items():
        os.environ.setdefault(name, value)
    if machine()[0] == "macos":
        os.environ.setdefault("MACOSX_DEPLOYMENT_TARGET", "14.0")


def prepend_cargo_bin() -> None:
    cargo_bin = str(Path.home() / ".cargo" / "bin")
    os.environ["PATH"] = cargo_bin + os.pathsep + os.environ.get("PATH", "")


def install_rustup() -> None:
    """Install from Rust's official HTTPS endpoint, checking its published SHA-256."""
    target = native_target()
    suffix = ".exe" if machine()[0] == "windows" else ""
    url = f"https://static.rust-lang.org/rustup/dist/{target}/rustup-init{suffix}"
    with urllib.request.urlopen(url + ".sha256", timeout=60) as response:
        expected = response.read().decode("ascii").split()[0].lower()
    if not re.fullmatch(r"[0-9a-f]{64}", expected):
        raise ValueError("invalid rustup checksum from the official endpoint")
    with tempfile.TemporaryDirectory(prefix="astrot-rustup-") as tmp:
        installer = Path(tmp) / ("rustup-init" + suffix)
        with urllib.request.urlopen(url, timeout=180) as response, installer.open("wb") as output:
            shutil.copyfileobj(response, output)
        if sha256(installer) != expected:
            raise ValueError("rustup installer checksum mismatch")
        installer.chmod(0o755)
        subprocess.run([str(installer), "-y", "--profile", "minimal", "--default-toolchain", "stable", "--no-modify-path"], check=True)
    prepend_cargo_bin()


def require_native_rust(target: str) -> None:
    result = subprocess.run(["rustc", "+stable", "-vV"], cwd=ROOT, text=True, capture_output=True, check=True)
    match = re.search(r"(?m)^host:\s*(\S+)\s*$", result.stdout)
    host = match.group(1) if match else "unknown"
    if host != target:
        raise ValueError(f"Rust compiler host is {host}; a native compiler for {target} is required")
    print(f"Rust compiler host: {host}", flush=True)


def toolchain(report: Report, github: bool, target: str, components: bool = True) -> None:
    prepend_cargo_bin()
    if github:
        report.run("Rust stable available", ["rustc", "+stable", "--version"])
        report.run("Cargo stable available", ["cargo", "+stable", "--version"])
        report.call("Rust compiler host", lambda: require_native_rust(target), ("Rust stable available",))
        return
    if shutil.which("rustup"):
        report.record("Rustup available", "PASS")
    else:
        report.call("Rustup available", install_rustup)
    report.run("Update Rust stable", ["rustup", "update", "stable"], ("Rustup available",))
    if components:
        report.run("Install rustfmt and Clippy", ["rustup", "component", "add", "--toolchain", "stable", "rustfmt", "clippy"], ("Rustup available",))
    report.run("Install native target", ["rustup", "target", "add", "--toolchain", "stable", target], ("Rustup available",))
    report.run("Rust stable available", ["rustc", "+stable", "--version"], ("Rustup available",))
    report.run("Cargo stable available", ["cargo", "+stable", "--version"], ("Rustup available",))
    report.call("Rust compiler host", lambda: require_native_rust(target), ("Rust stable available",))


def prepare_data(report: Report) -> Path:
    data = data_directory()
    os.environ["ASTROT_DATA_DIR"] = str(data)
    os.environ["ASTROT_PACKAGE_DATA_DIR"] = str(data)
    report.run("Verified data from data.lock", [sys.executable, "scripts/fetch_data.py", "--dest", str(data)])
    return data


def check_windows_crt_environment(target: str) -> None:
    """Do not silently replace the supplied hybrid VC-static/UCRT-dynamic Cargo flags."""
    if not target.endswith("-pc-windows-msvc"):
        return
    target_key = "CARGO_TARGET_" + target.upper().replace("-", "_") + "_RUSTFLAGS"
    overrides = [name for name in ("CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", target_key) if name in os.environ]
    if overrides:
        raise ValueError("these environment variables override the Windows CRT configuration in .cargo/config.toml: " + ", ".join(overrides))


def rosetta_translated() -> bool:
    """Query the current process directly, as a child sysctl could have a different architecture."""
    try:
        query = ctypes.CDLL(None, use_errno=True).sysctlbyname
    except (OSError, AttributeError) as exc:
        raise OSError("sysctlbyname is unavailable") from exc
    query.argtypes = [ctypes.c_char_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_size_t), ctypes.c_void_p, ctypes.c_size_t]
    query.restype = ctypes.c_int
    translated = ctypes.c_int(0)
    size = ctypes.c_size_t(ctypes.sizeof(translated))
    if query(b"sysctl.proc_translated", ctypes.byref(translated), ctypes.byref(size), None, 0) == -1:
        error = ctypes.get_errno()
        if error == errno.ENOENT:  # The key does not exist on Intel macOS.
            return False
        raise OSError(error, os.strerror(error))
    return translated.value == 1


def require_native_target(target: str) -> None:
    system, arch = machine()
    if system == "windows":
        # PROCESSOR_ARCHITEW6432 reports the physical machine even for an emulated Python.
        # Check the interpreter itself as well, since it drives the bundled-runtime build.
        python_arch = {"win-amd64": "x86_64", "win-arm64": "aarch64"}.get(sysconfig.get_platform().lower())
        if python_arch != arch:
            raise ValueError(f"a native {arch} Python interpreter is required; found {sysconfig.get_platform()}")
    elif system == "macos":
        try:
            translated = rosetta_translated()
        except OSError as exc:
            raise ValueError("could not determine whether Python is running under Rosetta") from exc
        if translated:
            raise ValueError("a native Python interpreter is required; Rosetta execution is not supported")
    actual = native_target()
    if target != actual:
        raise ValueError(f"{target} requires its native operating system and architecture; this machine is {actual}")
