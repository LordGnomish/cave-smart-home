"""Synthetic slice: deeply nested malformed config and non-finite numeric
constants must be rejected at CLI and MCP startup with a deterministic,
redacted message — no traceback, no echoed config or path, no tools served.
All payloads are bounded synthetic bytes written to temp fixtures only.
"""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from reconcile import load_config

ROOT = Path(__file__).resolve().parents[1]
CLI = [sys.executable, str(ROOT / "reconcile.py"), "--config"]
MCP = [sys.executable, str(ROOT / "mcp_reference.py"), "--config"]
FIXED_MESSAGE = "cave-smart-home: invalid or unreadable configuration\n"
NESTING_MESSAGE = "configuration exceeds nesting bound"
NONFINITE_MESSAGE = "invalid nonfinite JSON number"
NEST_DEPTH = 100_000


def nested_array_payload():
    return b'{"resources":' + b"[" * NEST_DEPTH + b"]" * NEST_DEPTH + b"}"


def nested_object_payload():
    return b'{"resources":' + b'{"a":' * NEST_DEPTH + b"1" + b"}" * NEST_DEPTH + b"}"


def run(argv, path):
    return subprocess.run(argv + [str(path)], input="", text=True,
                          capture_output=True, timeout=60)


class RejectionBase(unittest.TestCase):
    payloads = ()

    def assert_redacted_startup_failure(self, proc, path):
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stdout, "")
        self.assertEqual(proc.stderr, FIXED_MESSAGE)
        self.assertNotIn("Traceback", proc.stderr)
        self.assertNotIn(str(path), proc.stderr)

    def write(self, tmp, payload):
        path = Path(tmp) / "config.json"
        path.write_bytes(payload)
        return path


class DeeplyNestedConfig(RejectionBase):
    payloads = (nested_array_payload, nested_object_payload)

    def test_cli_rejects_deeply_nested_config_redacted(self):
        for make_payload in self.payloads:
            with self.subTest(shape=make_payload.__name__), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, make_payload())
                self.assert_redacted_startup_failure(run(CLI, path), path)

    def test_mcp_rejects_deeply_nested_config_redacted(self):
        for make_payload in self.payloads:
            with self.subTest(shape=make_payload.__name__), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, make_payload())
                self.assert_redacted_startup_failure(run(MCP, path), path)

    def test_cli_rejection_is_deterministic_across_runs(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self.write(tmp, nested_array_payload())
            first, second = run(CLI, path), run(CLI, path)
        self.assertEqual((first.returncode, first.stdout, first.stderr),
                         (second.returncode, second.stdout, second.stderr))

    def test_load_config_rejects_nesting_with_fixed_message(self):
        for make_payload in self.payloads:
            with self.subTest(shape=make_payload.__name__), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, make_payload())
                with self.assertRaises(ValueError) as ctx:
                    load_config(path)
                self.assertEqual(str(ctx.exception), NESTING_MESSAGE)


class NonFiniteConstants(RejectionBase):
    # One constant per JSON role: top-level version, time field, inside resources.
    payloads = (
        b'{"schema_version":NaN,"generation":0,"now_s":0,"resources":[]}',
        b'{"schema_version":1,"generation":Infinity,"now_s":0,"resources":[]}',
        b'{"schema_version":1,"generation":0,"now_s":-Infinity,"resources":[]}',
        b'{"schema_version":1,"generation":0,"now_s":0,"resources":[NaN]}',
    )

    def test_cli_rejects_nonfinite_constants_redacted(self):
        for payload in self.payloads:
            with self.subTest(payload=payload), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, payload)
                proc = run(CLI, path)
                self.assert_redacted_startup_failure(proc, path)
                self.assertNotIn("NaN", proc.stderr)
                self.assertNotIn("Infinity", proc.stderr)

    def test_mcp_rejects_nonfinite_constants_redacted(self):
        for payload in self.payloads:
            with self.subTest(payload=payload), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, payload)
                proc = run(MCP, path)
                self.assert_redacted_startup_failure(proc, path)
                self.assertNotIn("NaN", proc.stderr)
                self.assertNotIn("Infinity", proc.stderr)

    def test_load_config_rejects_nonfinite_with_fixed_message(self):
        for payload in self.payloads:
            with self.subTest(payload=payload), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, payload)
                with self.assertRaises(ValueError) as ctx:
                    load_config(path)
                self.assertEqual(str(ctx.exception), NONFINITE_MESSAGE)


if __name__ == "__main__":
    unittest.main()
