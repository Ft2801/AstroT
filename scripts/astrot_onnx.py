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
"""ONNX accelerator selection and an explicit, whole-operation CPU retry.

A provider being present is not proof that its nodes execute on a physical GPU.
A driver or native-library crash cannot be caught in Python; AstroT's host also
retries the bridge in a fresh CPU-only process if the accelerator process exits.

Intel macOS keeps ONNX Runtime 1.23.2: Microsoft publishes no newer x86_64
wheel, and 1.24.3 fixed heap overruns and external-data path checks for crafted
models.  The runtime on that platform therefore loads only the models of the
model store, whose SHA-256 the host verifies before starting the bridge
(`require_pinned_model`), and it is never given a model from another folder;
without a trusted folder the bridge refuses to run instead of guessing.
"""
from __future__ import annotations

import gc
import importlib
import os
import platform
import sys
import threading

CPU = "CPUExecutionProvider"
NAMES = {
    "auto": "Auto",
    "gpu": "Auto",
    "cpu": "CPU",
    "cuda": "CUDA",
    "directml": "DirectML",
    "coreml": "CoreML",
    "webgpu": "WebGPU",
}
PROVIDERS = {
    "CUDA": "CUDAExecutionProvider",
    "DirectML": "DmlExecutionProvider",
    "CoreML": "CoreMLExecutionProvider",
    "WebGPU": "WebGpuExecutionProvider",
}
_PLUGIN_NAME = "astrot_webgpu"
_plugin_lock = threading.Lock()
_registered_plugins = set()


#: The ONNX Runtime whose Intel macOS build carries the model-loading fixes of
#: 1.24.1/1.24.3. Older runtimes are trusted only with the models of the store.
HARDENED_RUNTIME = (1, 24, 3)


def _version_tuple(text: str) -> tuple[int, ...]:
    parts = []
    for piece in str(text).split(".")[:3]:
        digits = "".join(c for c in piece if c.isdigit())
        if not digits:
            break
        parts.append(int(digits))
    return tuple(parts)


def legacy_intel_runtime(ort_version: str | None = None) -> bool:
    """Whether this interpreter runs the Intel macOS build older than 1.24.3.

    The check is platform-based, not name-based: an unknown or missing version on
    Intel macOS is treated as legacy, because the only pinned wheel there is 1.23.2.
    """
    if sys.platform != "darwin" or platform.machine() != "x86_64":
        return False
    if ort_version is None:
        try:
            import onnxruntime as ort  # noqa: PLC0415 - the caller imports lazily too

            ort_version = ort.__version__
        except Exception:
            return True
    return _version_tuple(ort_version) < HARDENED_RUNTIME


def require_pinned_model(path, trusted_folder) -> None:
    """Refuse a model that is not a plain file inside the trusted model folder.

    ONNX Runtime 1.23.2 (Intel macOS) does not validate the external-data paths
    of a model, so on that platform a model is loaded only when it is a regular
    file of the model store and the store path itself is not a symbolic link out
    of it.  The SHA-256 of every pinned file is checked by the host before the
    bridge starts.
    """
    if not legacy_intel_runtime():
        return
    if not trusted_folder:
        raise RuntimeError(
            "This Intel macOS build of ONNX Runtime (1.23.2) loads only the models of the "
            "AstroT model store; none was given."
        )
    root = os.path.realpath(os.fspath(trusted_folder))
    real = os.path.realpath(os.fspath(path))
    if os.path.commonpath([root, real]) != root:
        raise RuntimeError(
            f"The model {path!s} is outside the AstroT model store; this ONNX Runtime build "
            "is not allowed to load it."
        )
    if not os.path.isfile(real) or os.path.islink(os.fspath(path)):
        raise RuntimeError(f"The model {path!s} is not a regular file of the model store.")


def all_models(folder) -> list[str]:
    """The `.onnx` files of a model folder (recursively), in a stable order."""
    out: list[str] = []
    for base, _dirs, files in os.walk(os.fspath(folder)):
        out.extend(os.path.join(base, name) for name in files if name.lower().endswith(".onnx"))
    return sorted(out)


def canonical_provider(value: str) -> str:
    """Reject misspellings instead of silently treating them as CPU."""
    try:
        return NAMES[value.strip().casefold()]
    except (AttributeError, KeyError) as exc:
        raise ValueError("provider must be Auto, CPU, CUDA, DirectML, CoreML or WebGPU") from exc


def session_options(ort, providers):
    """DirectML requires sequential execution and memory patterns disabled."""
    options = ort.SessionOptions()
    # Leave the normal ORT default unchanged unless the user explicitly limits
    # the native CPU thread pool (useful for constrained machines and CI).
    threads = os.environ.get("ASTROT_ONNX_THREADS", "").strip()
    if threads:
        count = int(threads)
        if count < 1:
            raise ValueError("ASTROT_ONNX_THREADS must be a positive integer")
        options.intra_op_num_threads = count
        options.inter_op_num_threads = 1
    if "DmlExecutionProvider" in providers:
        options.enable_mem_pattern = False
        options.execution_mode = ort.ExecutionMode.ORT_SEQUENTIAL
    return options


def _log(message: str) -> None:
    print(message, flush=True)


def _plugin():
    return importlib.import_module("onnxruntime_ep_webgpu")


class AcceleratorError(RuntimeError):
    """Retry the entire operation on CPU; the original exception is retained."""


class ManagedSession:
    def __init__(self, session, provider: str):
        self._session = session
        self.provider = provider

    def __getattr__(self, name):
        return getattr(self._session, name)

    def run(self, *args, **kwargs):
        try:
            return self._session.run(*args, **kwargs)
        except Exception as exc:
            if self.provider == "CPU":
                raise
            raise AcceleratorError(f"{self.provider} inference failed: {type(exc).__name__}: {exc}") from exc


class SessionManager:
    def __init__(self, ort, requested: str = "Auto", log=_log):
        self.ort = ort
        self.log = log
        self.requested = canonical_provider(requested)
        self.provider = self._select()

    def _select(self) -> str:
        if self.requested == "CPU":
            self.log("INFO: CPU explicitly selected for ONNX inference.")
            return "CPU"
        try:
            available = set(self.ort.get_available_providers())
        except Exception as exc:
            self.log(f"WARNING: Unable to enumerate GPU providers ({exc}); using CPU.")
            return "CPU"
        self.log(f"INFO: Available ONNX providers: {', '.join(sorted(available)) or '(none)'}")
        if self.requested != "Auto":
            candidates = [self.requested]
        elif sys.platform == "darwin":
            candidates = ["CoreML", "WebGPU", "CUDA", "DirectML"]
        elif sys.platform == "win32":
            candidates = ["DirectML", "CUDA", "WebGPU", "CoreML"]
        else:
            candidates = ["CUDA", "WebGPU", "DirectML", "CoreML"]
        for name in candidates:
            if name == "WebGPU":
                try:
                    _plugin()
                    return name
                except Exception as exc:
                    self.log(f"INFO: WebGPU plugin unavailable: {type(exc).__name__}: {exc}")
                    continue
            if PROVIDERS[name] in available:
                return name
        self.log(f"WARNING: GPU provider {self.requested} is unavailable; using CPU.")
        return "CPU"

    def _webgpu_options(self):
        ort = self.ort
        module = _plugin()
        path = os.path.abspath(module.get_library_path())
        # Registration is process-global and should happen once even when a
        # Cosmic Clarity operation opens several models or another manager exists.
        key = (id(ort), path)
        with _plugin_lock:
            if key not in _registered_plugins:
                ort.register_execution_provider_library(_PLUGIN_NAME, path)
                _registered_plugins.add(key)
        devices = [d for d in ort.get_ep_devices() if d.ep_name == module.get_ep_name()]
        if not devices:
            raise RuntimeError("WebGPU reported no compatible device (check the Vulkan loader and GPU driver)")
        # ORT's device and Dawn's adapter selection are separate. Prefer an ORT
        # GPU device; an explicitly enabled software device is useful for tests
        # but is not hardware acceleration. Do not claim that the selected EP
        # proves that the model is actually executed by a physical GPU.
        gpu_type = getattr(getattr(ort, "OrtHardwareDeviceType", None), "GPU", None)
        physical = [d for d in devices if gpu_type is not None and getattr(d.device, "type", None) == gpu_type]
        if physical:
            device = physical[0]
        elif os.environ.get("ORT_WEBGPU_EP_ALLOW_SOFTWARE_ADAPTER") == "1":
            self.log("WARNING: WebGPU software adapter explicitly enabled; this is not a physical GPU.")
            device = devices[0]
        else:
            raise RuntimeError("WebGPU found no physical GPU device")
        options = session_options(ort, [])
        options.add_provider_for_devices([device], {"powerPreference": "high-performance"})
        return options

    def create_session(self, model):
        ort = self.ort
        provider = self.provider
        if provider == "CPU":
            session = ort.InferenceSession(model, sess_options=session_options(ort, [CPU]), providers=[CPU])
            session.disable_fallback()
            if CPU not in session.get_providers():
                raise RuntimeError("CPUExecutionProvider did not initialize")
            return ManagedSession(session, "CPU")
        expected = PROVIDERS[provider]
        try:
            if provider == "WebGPU":
                # Plugin providers are attached through SessionOptions, not a
                # providers=[...] string (which can silently leave only CPU).
                session = ort.InferenceSession(model, sess_options=self._webgpu_options())
            else:
                selected = (expected, {"MLComputeUnits": "CPUAndGPU"}) if provider == "CoreML" else expected
                options = session_options(ort, [expected, CPU])
                session = ort.InferenceSession(model, sess_options=options, providers=[selected, CPU])
            session.disable_fallback()
            active = session.get_providers()
            if expected not in active:
                raise RuntimeError(f"{expected} did not initialize; active providers: {active}")
            self.log(f"INFO: ONNX provider {provider} initialized; unsupported nodes may still run on CPU.")
            return ManagedSession(session, provider)
        except AcceleratorError:
            raise
        except Exception as exc:
            raise AcceleratorError(f"{provider} session initialization failed: {type(exc).__name__}: {exc}") from exc


def run_with_cpu_fallback(ort, requested, work, log=_log):
    """Try GPU first, then redo the *whole* operation on CPU after an error.

    The callable must not publish partial results. If CPU also fails, preserve
    both errors. KeyboardInterrupt/SystemExit are deliberately not swallowed.
    """
    manager = SessionManager(ort, requested, log=log)
    try:
        return work(manager)
    except AcceleratorError as gpu_error:
        detail = str(gpu_error)
        log(f"WARNING: {detail}; restarting the entire ONNX operation on CPU.")
        # Tracebacks retain the failed operation's sessions and large tile buffers.
        # Release them before allocating the CPU session, while keeping the error
        # text for a possible failure of the retry.
        gpu_error.__traceback__ = None
        gpu_error.__cause__ = None
        gpu_error.__context__ = None
        gc.collect()
        cpu = SessionManager(ort, "CPU", log=log)
        try:
            return work(cpu)
        except Exception as cpu_error:
            raise RuntimeError(
                f"GPU attempt failed: {detail}; CPU retry also failed: "
                f"{type(cpu_error).__name__}: {cpu_error}"
            ) from cpu_error
