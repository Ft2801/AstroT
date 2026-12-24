#!/usr/bin/env python3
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
"""Prepare Cosmic Clarity without any window: the AI runtime and the models.

Both steps are performed by the installer and the downloader of the bundled
Cosmic Clarity package itself, in its own per-user folders; this script only
calls them and streams their output (pip bars included) to the console.

    python cosmic_setup.py            install what is missing
    python cosmic_setup.py --repair   reinstall the AI runtime, then add missing models
    python cosmic_setup.py --plan     print what is to be downloaded on this system, as JSON
    python cosmic_setup.py --status   print the state and exit (0 ready, 2 not ready)
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import types
from pathlib import Path

CORE_MODELS = (
    "deep_sharp_stellar_AI4",
    "deep_nonstellar_sharp_conditional_psf_AI4",
    "deep_denoise_mono_AI4",
    "deep_denoise_color_AI4",
)
MARKER = "torch_installed.json"
# What the four archives of the models weigh, in MB.
MODELS_MB = 2810
# What the AI runtime weighs with its libraries, in MB, for each build of PyTorch the installer
# of the package picks. The files of the CUDA builds carry the libraries of the card on Windows
# and take them from separate packages on Linux.
RUNTIME_MB = {
    "Windows": {
        "cu130": 1960, "cu129": 2800, "cu128": 2800, "cu126": 2640, "cu124": 2580, "cu121": 2500, "cu118": 2750,
        "xpu": 1560, "directml": 250, "cpu": 160,
    },
    "Linux": {
        "cu130": 1990, "cu129": 2820, "cu128": 2820, "cu126": 3540, "cu124": 2960, "cu121": 2960, "cu118": 2960,
        "xpu": 2680, "rocm": 6270, "cpu": 240,
    },
    "Darwin": {"mps": 130, "cpu": 200},
}
# pip draws its progress bars only on a terminal; these make it draw them on a pipe too.
BAR_ENV = {
    "TTY_COMPATIBLE": "1",
    "TTY_INTERACTIVE": "1",
    "NO_COLOR": "1",
    "COLUMNS": "60",
    "PYTHONUNBUFFERED": "1",
    "PYTHONIOENCODING": "utf-8",
}


def say(text: str, end: str = "\n") -> None:
    sys.stdout.write(text + end)
    sys.stdout.flush()


def streaming_subprocess() -> types.ModuleType:
    """`subprocess` whose `run` of a pip install shows the output as it comes instead of
    collecting it silently; every other call is unchanged."""
    shim = types.ModuleType("subprocess")
    shim.__dict__.update(subprocess.__dict__)

    def run(cmd, *args, **kwargs):
        argv = [str(a) for a in cmd] if isinstance(cmd, (list, tuple)) else [str(cmd)]
        if not ("pip" in argv and "install" in argv and kwargs.get("stdout") == subprocess.PIPE):
            return subprocess.run(cmd, *args, **kwargs)
        env = dict(kwargs.get("env") or os.environ)
        env.update(BAR_ENV)
        text = bool(kwargs.get("text") or kwargs.get("universal_newlines") or kwargs.get("encoding"))
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env, cwd=kwargs.get("cwd"))
        captured = bytearray()
        out = sys.stdout.buffer
        while True:
            chunk = proc.stdout.read1(4096) if hasattr(proc.stdout, "read1") else proc.stdout.read(4096)
            if not chunk:
                break
            captured += chunk
            out.write(chunk)
            out.flush()
        code = proc.wait()
        data = captured.decode("utf-8", "replace") if text else bytes(captured)
        result = subprocess.CompletedProcess(cmd, code, stdout=data, stderr=None)
        if kwargs.get("check") and code:
            raise subprocess.CalledProcessError(code, cmd, output=data)
        return result

    shim.run = run
    return shim


def models_ready(folder: Path) -> bool:
    return all((folder / f"{m}.pth").is_file() or (folder / f"{m}.onnx").is_file() for m in CORE_MODELS)


def runtime_dir() -> Path:
    from setiastro.saspro import runtime_torch

    return Path(runtime_torch._user_runtime_dir(status_cb=lambda *_: None))


def models_dir() -> Path:
    from setiastro.saspro import model_manager

    return Path(model_manager.models_root())


def pick_backend() -> str:
    """The build of PyTorch the installer of the package picks on this system."""
    from setiastro.saspro import accel_installer, runtime_torch

    system = platform.system()
    if system == "Darwin":
        return "mps" if platform.machine().lower() in ("arm64", "aarch64") else "cpu"
    if accel_installer._has_nvidia():
        version = runtime_torch._detect_cuda_version(status_cb=lambda *_: None)
        return (runtime_torch._cuda_ver_to_cu_tag(version) if version else None) or "cpu"
    if accel_installer._has_intel_arc():
        return "xpu"
    if system == "Windows":
        return "directml"
    return "rocm" if accel_installer._has_amd_rocm()[0] else "cpu"


def download_plan(repair: bool) -> dict:
    """What is still to be downloaded: the build of the runtime and the MB of the two parts."""
    runtime_ready = (runtime_dir() / MARKER).is_file() and not repair
    backend = "" if runtime_ready else pick_backend()
    sizes = RUNTIME_MB.get(platform.system(), {})
    return {
        "backend": backend,
        "runtime_mb": 0 if runtime_ready else sizes.get(backend, 0),
        "models_mb": 0 if models_ready(models_dir()) else MODELS_MB,
    }


def size_text(mb: int) -> str:
    return f"{mb / 1000:.1f} GB" if mb >= 1000 else f"{mb} MB"


def install_runtime(repair: bool) -> bool:
    from setiastro.saspro import accel_installer, runtime_torch

    rt = runtime_dir()
    if repair:
        say(f"Removing the AI runtime in {rt / 'venv'}")
        shutil.rmtree(rt / "venv", ignore_errors=True)
        (rt / MARKER).unlink(missing_ok=True)
    if (rt / MARKER).is_file():
        say(f"AI runtime: {rt}")
        return True
    plan = download_plan(repair)
    weight = f", about {size_text(plan['runtime_mb'])}" if plan["runtime_mb"] else ""
    say(f"Installing the AI runtime (PyTorch, {plan['backend']}{weight}); this happens once.")
    shim = streaming_subprocess()
    runtime_torch.subprocess = shim
    accel_installer.subprocess = shim
    result = accel_installer.ensure_torch_installed(prefer_gpu=True, log_cb=say)
    ok = (rt / MARKER).is_file()
    if not ok:
        message = result[1] if isinstance(result, tuple) and len(result) > 1 else str(result)
        say(f"ERROR: the AI runtime was not installed: {message}")
    return ok


def remove_archives() -> None:
    """The downloader leaves its archives, several GB, in the temporary folder."""
    for archive in Path(tempfile.gettempdir()).glob("saspro_models_*.zip"):
        try:
            archive.unlink()
        except OSError as err:
            say(f"The archive {archive} could not be removed: {err}")


def download_models() -> bool:
    folder = models_dir()
    if models_ready(folder):
        say(f"Models: {folder}")
        return True
    say(f"Downloading the Cosmic Clarity models (about {size_text(MODELS_MB)}); this happens once.")
    from setiastro.saspro.model_workers import make_models_download_worker

    worker = make_models_download_worker()
    outcome: dict = {}

    def progress(text: str) -> None:
        # the percentage of a download rewrites its own line
        say(text, end="\r" if text.startswith("Downloading") and "%" in text else "\n")

    worker.progress.connect(progress)
    worker.finished.connect(lambda ok, message: outcome.update(ok=bool(ok), message=str(message)))
    try:
        worker.run()
    finally:
        remove_archives()
    say("")
    if not outcome.get("ok") or not models_ready(folder):
        say(f"ERROR: the models were not installed: {outcome.get('message') or 'incomplete download'}")
        return False
    say(f"Models: {folder}")
    return True


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repair", action="store_true", help="reinstall the AI runtime")
    parser.add_argument("--status", action="store_true", help="print the state and exit")
    parser.add_argument("--plan", action="store_true", help="print what is to be downloaded and exit")
    args = parser.parse_args()
    if args.plan:
        say(json.dumps(download_plan(args.repair)))
        return 0
    if args.status:
        rt, models = runtime_dir(), models_dir()
        state = {
            "runtime": str(rt),
            "runtime_ready": (rt / MARKER).is_file(),
            "models": str(models),
            "models_ready": models_ready(models),
        }
        say(json.dumps(state))
        return 0 if state["runtime_ready"] and state["models_ready"] else 2
    if not install_runtime(args.repair):
        return 1
    if not download_models():
        return 1
    say("Cosmic Clarity is ready.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
