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
"""Provider policy and retry tests; no ONNX runtime or graphics hardware needed."""

from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts"))
import astrot_onnx as policy


class FakeOptions:
    def __init__(self):
        self.enable_mem_pattern = True
        self.execution_mode = "parallel"
        self.plugin_devices = None
        self.plugin_options = None

    def add_provider_for_devices(self, devices, options):
        self.plugin_devices = devices
        self.plugin_options = options


class FakeSession:
    def __init__(self, owner, providers):
        self.owner = owner
        self.providers = providers
        self.disabled = False
        self.runs = 0

    def get_providers(self):
        return self.providers

    def disable_fallback(self):
        self.disabled = True

    def get_inputs(self):
        return [SimpleNamespace(name="input", shape=[1, 1, 8, 8])]

    def run(self, *_args, **_kwargs):
        self.runs += 1
        gpu = self.providers[0] != policy.CPU
        if gpu and self.owner.gpu_run_fails_at == self.runs:
            raise RuntimeError("device lost")
        if not gpu and self.owner.cpu_run_fails:
            raise ValueError("bad input shape")
        return ["gpu" if gpu else "cpu"]


class FakeOrt:
    ExecutionMode = SimpleNamespace(ORT_SEQUENTIAL="sequential")
    OrtHardwareDeviceType = SimpleNamespace(GPU="gpu", CPU="cpu")

    def __init__(self, available=(policy.CPU,)):
        self.available = list(available)
        self.created = []
        self.registered = []
        self.devices = []
        self.gpu_init_fails = False
        self.cpu_init_fails = False
        self.silent_cpu_init = False
        self.gpu_run_fails_at = None
        self.cpu_run_fails = False
        self.enumeration_fails = False

    def SessionOptions(self):
        return FakeOptions()

    def get_available_providers(self):
        if self.enumeration_fails:
            raise RuntimeError("enumeration failed")
        return self.available

    def register_execution_provider_library(self, name, path):
        self.registered.append((name, path))

    def get_ep_devices(self):
        return self.devices

    def InferenceSession(self, model, sess_options, providers=None):
        if sess_options.plugin_devices:
            name = "WebGpuExecutionProvider"
        else:
            first = providers[0]
            name = first[0] if isinstance(first, tuple) else first
        gpu = name != policy.CPU
        if gpu and self.gpu_init_fails:
            raise RuntimeError("GPU initialization failed")
        if not gpu and self.cpu_init_fails:
            raise ValueError("invalid model")
        active = [policy.CPU] if gpu and self.silent_cpu_init else ([name, policy.CPU] if gpu else [policy.CPU])
        session = FakeSession(self, active)
        self.created.append((model, sess_options, providers, session))
        return session


class GpuPolicyTests(unittest.TestCase):
    def setUp(self):
        policy._registered_plugins.clear()
        self.logs = []

    def fake_plugin(self):
        return SimpleNamespace(
            get_library_path=lambda: "/opt/astrot/webgpu.so", get_ep_name=lambda: "WebGpuExecutionProvider"
        )

    def device(self, kind="gpu"):
        return SimpleNamespace(ep_name="WebGpuExecutionProvider", device=SimpleNamespace(type=kind))

    def test_cpu_explicit_never_requests_gpu(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        with patch.object(policy, "_plugin", side_effect=AssertionError("must not load plugin")):
            result = policy.run_with_cpu_fallback(
                ort, "CPU", lambda mgr: mgr.create_session("m").run(None, {})[0], self.logs.append
            )
        self.assertEqual(result, "cpu")
        self.assertEqual(len(ort.created), 1)
        self.assertEqual(ort.created[0][2], [policy.CPU])
        self.assertTrue(ort.created[0][3].disabled)

    def test_directml_options_and_gpu_preference_on_windows(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        with patch.object(policy.sys, "platform", "win32"):
            session = policy.SessionManager(ort, "Auto", self.logs.append).create_session("m")
        self.assertEqual(session.run(None, {})[0], "gpu")
        _, options, providers, native = ort.created[0]
        self.assertEqual(providers, ["DmlExecutionProvider", policy.CPU])
        self.assertFalse(options.enable_mem_pattern)
        self.assertEqual(options.execution_mode, "sequential")
        self.assertTrue(native.disabled)
        self.assertTrue(any("unsupported nodes" in s for s in self.logs))

    def test_coreml_requests_cpu_and_gpu(self):
        ort = FakeOrt([policy.CPU, "CoreMLExecutionProvider"])
        with patch.object(policy.sys, "platform", "darwin"):
            policy.SessionManager(ort, "Auto", self.logs.append).create_session("m")
        self.assertEqual(ort.created[0][2][0], ("CoreMLExecutionProvider", {"MLComputeUnits": "CPUAndGPU"}))

    def test_linux_webgpu_is_registered_as_plugin_device_not_provider_string(self):
        ort = FakeOrt()
        ort.devices = [self.device()]
        with (
            patch.object(policy.sys, "platform", "linux"),
            patch.object(policy, "_plugin", return_value=self.fake_plugin()),
        ):
            manager = policy.SessionManager(ort, "Auto", self.logs.append)
            a = manager.create_session("a")
            b = manager.create_session("b")
        self.assertEqual(a.run(None, {})[0], "gpu")
        self.assertEqual(b.run(None, {})[0], "gpu")
        self.assertEqual(len(ort.registered), 1)
        self.assertIsNone(ort.created[0][2])
        self.assertEqual(ort.created[0][1].plugin_devices, ort.devices)
        self.assertEqual(ort.created[0][1].plugin_options["powerPreference"], "high-performance")

    def test_no_physical_webgpu_device_falls_back_with_warning(self):
        ort = FakeOrt()
        ort.devices = [self.device("cpu")]
        with (
            patch.object(policy.sys, "platform", "linux"),
            patch.object(policy, "_plugin", return_value=self.fake_plugin()),
            patch.dict(os.environ, {"ORT_WEBGPU_EP_ALLOW_SOFTWARE_ADAPTER": "0"}),
        ):
            result = policy.run_with_cpu_fallback(
                ort, "Auto", lambda mgr: mgr.create_session("m").run(None, {})[0], self.logs.append
            )
        self.assertEqual(result, "cpu")
        self.assertTrue(any("WARNING" in line and "restarting" in line for line in self.logs))
        self.assertEqual(ort.created[-1][2], [policy.CPU])

    def test_missing_provider_and_enumeration_failure_are_reported(self):
        for fail in (False, True):
            with self.subTest(enumeration_fails=fail):
                logs = []
                ort = FakeOrt()
                ort.enumeration_fails = fail
                with patch.object(policy, "_plugin", side_effect=ImportError("missing")):
                    result = policy.run_with_cpu_fallback(
                        ort, "Auto", lambda mgr: mgr.create_session("m").run(None, {})[0], logs.append
                    )
                self.assertEqual(result, "cpu")
                self.assertTrue(any("WARNING" in line and "CPU" in line for line in logs))

    def test_creation_error_retries_cpu_and_keeps_both_errors(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        ort.gpu_init_fails = True
        result = policy.run_with_cpu_fallback(
            ort, "DirectML", lambda mgr: mgr.create_session("m").run(None, {})[0], self.logs.append
        )
        self.assertEqual(result, "cpu")
        self.assertTrue(any("GPU initialization failed" in line and "CPU" in line for line in self.logs))
        ort.cpu_init_fails = True
        with self.assertRaisesRegex(RuntimeError, "GPU initialization failed.*CPU retry also failed.*invalid model"):
            policy.run_with_cpu_fallback(ort, "DirectML", lambda mgr: mgr.create_session("m"), self.logs.append)

    def test_silent_ort_fallback_is_detected_and_operation_restarted(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        ort.silent_cpu_init = True
        calls = []

        def work(manager):
            calls.append(manager.provider)
            return manager.create_session("m").run(None, {})[0]

        self.assertEqual(policy.run_with_cpu_fallback(ort, "DirectML", work, self.logs.append), "cpu")
        self.assertEqual(calls, ["DirectML", "CPU"])
        self.assertTrue(any("did not initialize" in s and "CPU" in s for s in self.logs))

    def test_inference_error_restarts_whole_operation_not_only_last_tile(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        ort.gpu_run_fails_at = 2
        attempts = []

        def work(manager):
            session = manager.create_session("m")
            attempts.append(manager.provider)
            return [session.run(None, {})[0] for _ in range(3)]

        result = policy.run_with_cpu_fallback(ort, "DirectML", work, self.logs.append)
        self.assertEqual(result, ["cpu", "cpu", "cpu"])
        self.assertEqual(attempts, ["DirectML", "CPU"])
        self.assertTrue(any("device lost" in s and "restarting" in s for s in self.logs))

    def test_inference_cpu_failure_is_not_hidden(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        ort.gpu_run_fails_at = 1
        ort.cpu_run_fails = True
        with self.assertRaisesRegex(RuntimeError, "device lost.*CPU retry also failed.*bad input shape"):
            policy.run_with_cpu_fallback(
                ort, "DirectML", lambda mgr: mgr.create_session("m").run(None, {}), self.logs.append
            )
        self.assertEqual(len(ort.created), 2)

    def test_cpu_error_does_not_request_gpu_or_retry_again(self):
        ort = FakeOrt([policy.CPU, "DmlExecutionProvider"])
        ort.cpu_run_fails = True
        with self.assertRaisesRegex(ValueError, "bad input shape"):
            policy.run_with_cpu_fallback(
                ort, "CPU", lambda mgr: mgr.create_session("m").run(None, {}), self.logs.append
            )
        self.assertEqual(len(ort.created), 1)

    def test_invalid_provider_is_never_silently_treated_as_cpu(self):
        with self.assertRaisesRegex(ValueError, "provider must be"):
            policy.SessionManager(FakeOrt(), "not-a-provider", self.logs.append)
        self.assertEqual(policy.canonical_provider("gPu"), "Auto")
        self.assertEqual(policy.canonical_provider("directml"), "DirectML")


if __name__ == "__main__":
    unittest.main()
