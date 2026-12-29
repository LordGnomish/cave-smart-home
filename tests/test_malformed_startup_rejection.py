"""Synthetic slice: deeply nested malformed config and non-finite numeric
constants must be rejected at CLI and MCP startup with a deterministic,
redacted message — no traceback, no echoed config or path, no tools served.
All payloads are bounded synthetic bytes written to temp fixtures only.
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path

from security.run_program import run_program
from reconcile import MAX_NESTING, _check_nesting, load_config

ROOT = Path(__file__).resolve().parents[1]
CLI = [sys.executable, str(ROOT / "reconcile.py"), "--config"]
MCP = [sys.executable, str(ROOT / "mcp_reference.py"), "--config"]
FIXED_MESSAGE = "cave-smart-home: invalid or unreadable configuration\n"
NESTING_MESSAGE = "configuration exceeds nesting bound"
NONFINITE_MESSAGE = "invalid nonfinite JSON number"
SCHEMA_MESSAGE = "invalid fixture"
NEST_DEPTH = 100_000


def nested_arrays(n):
    return b"[" * n + b"]" * n


def nested_objects(n):
    return b'{"a":' * n + b"1" + b"}" * n


def nested_array_payload():
    return b'{"resources":' + nested_arrays(NEST_DEPTH) + b"}"


def nested_object_payload():
    return b'{"resources":' + nested_objects(NEST_DEPTH) + b"}"


def run(argv, path):
    return run_program(argv + [str(path)], input="", text=True,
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


class NestingScannerHelper(unittest.TestCase):
    """Direct _check_nesting tests: admission bound, not a syntax parser."""

    def test_exact_threshold_accepted_both_shapes(self):
        _check_nesting(nested_arrays(MAX_NESTING))
        _check_nesting(nested_objects(MAX_NESTING))

    def test_one_over_threshold_rejected_both_shapes(self):
        for payload in (nested_arrays(MAX_NESTING + 1), nested_objects(MAX_NESTING + 1)):
            with self.subTest(payload=payload[:12]):
                with self.assertRaises(ValueError) as ctx:
                    _check_nesting(payload)
                self.assertEqual(str(ctx.exception), NESTING_MESSAGE)

    def test_structural_chars_inside_strings_ignored(self):
        # Syntactically valid JSON; every brace/bracket lives inside strings,
        # alongside escaped quotes and escaped backslashes.
        tricky = {"k}[{\"": 'v}]\\"{"' * 20, "arr": ["}]{ ", "\\\\\"["]}
        payload = json.dumps(tricky).encode("utf-8")
        json.loads(payload)  # fixture really is valid JSON
        _check_nesting(payload)

    def test_unicode_and_escape_sequences_do_not_affect_scan(self):
        unicode_payload = json.dumps({"日本語": "☃ü🎃", "list": ["é"]}).encode("utf-8")
        json.loads(unicode_payload.decode("utf-8"))
        _check_nesting(unicode_payload)  # multibyte UTF-8 never matches ASCII structure
        _check_nesting(b'{"\\u007b\\u00e9": "x"}')  # \uXXXX escapes scanned in-string

    def test_malformed_syntax_is_left_to_json_loader(self):
        # Unbalanced but shallow: the scan admits it, json.loads must reject.
        with self.assertRaises(ValueError):
            json.loads(b"[}")
        _check_nesting(b"[}")  # no nesting violation; not a syntax parser

    def test_shipped_fixture_passes_scan(self):
        _check_nesting((ROOT / "examples" / "synthetic.json").read_bytes())


class NestingThresholdLoader(unittest.TestCase):
    """Threshold behavior at the loader: 64 reaches schema validation, 65 is
    rejected by the nesting bound — identically regardless of the interpreter
    recursion guard."""

    def write(self, tmp, payload):
        path = Path(tmp) / "config.json"
        path.write_bytes(payload)
        return path

    def test_at_threshold_reaches_schema_validation(self):
        # Syntactically valid JSON at exactly the bound: proves admission, and
        # that validation continues normally (schema rejection, not nesting).
        for payload in (nested_arrays(MAX_NESTING), nested_objects(MAX_NESTING)):
            with self.subTest(payload=payload[:12]), tempfile.TemporaryDirectory() as tmp:
                with self.assertRaises(ValueError) as ctx:
                    load_config(self.write(tmp, payload))
                self.assertEqual(str(ctx.exception), SCHEMA_MESSAGE)

    def test_one_over_threshold_rejected_with_fixed_message(self):
        for payload in (nested_arrays(MAX_NESTING + 1), nested_objects(MAX_NESTING + 1)):
            with self.subTest(payload=payload[:12]), tempfile.TemporaryDirectory() as tmp:
                with self.assertRaises(ValueError) as ctx:
                    load_config(self.write(tmp, payload))
                self.assertEqual(str(ctx.exception), NESTING_MESSAGE)

    def test_same_result_with_elevated_recursion_limit(self):
        # On interpreters whose decoder parses deep input without
        # RecursionError, the explicit bound must still reject first.
        old_limit = sys.getrecursionlimit()
        sys.setrecursionlimit(200_000)
        try:
            with self.assertRaises(ValueError) as ctx:
                _check_nesting(nested_arrays(MAX_NESTING + 1))
            self.assertEqual(str(ctx.exception), NESTING_MESSAGE)
            with tempfile.TemporaryDirectory() as tmp:
                with self.assertRaises(ValueError) as load_ctx:
                    load_config(self.write(tmp, nested_array_payload()))
                self.assertEqual(str(load_ctx.exception), NESTING_MESSAGE)
        finally:
            sys.setrecursionlimit(old_limit)


class NestingThresholdStartup(RejectionBase):
    def test_cli_and_mcp_reject_one_over_threshold_redacted(self):
        for payload in (nested_arrays(MAX_NESTING + 1), nested_objects(MAX_NESTING + 1)):
            with self.subTest(payload=payload[:12]), tempfile.TemporaryDirectory() as tmp:
                path = self.write(tmp, payload)
                self.assert_redacted_startup_failure(run(CLI, path), path)
                self.assert_redacted_startup_failure(run(MCP, path), path)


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
